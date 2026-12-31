//! Hydrate from memory in the same reducer step as navigation. Background jobs refresh the
//! cache and visible page when responses arrive. Keep disk and network work in
//! `super::jobs`.

use super::*;

/// Hydrate the subject, progress, status and derived detail fields from memory.
pub(super) fn subject(state: &mut App, subject_id: i64) {
    let cached = state.service.read(|s| s.cached_subject(subject_id));
    if let Some(subject) = cached.subject {
        state.detail = crate::state::DetailState::from_subject(&subject);
        state.episode.subject = Some(subject);
    }
    // Collection status can be cached independently of the subject.
    state.episode.collection_status = cached.status;
    super::seed_book_counters(state, subject_id);
    state.episode.progress = cached.progress;
    state.episode.subject_id = subject_id;
    // Use a known redirect target for shared links even before the network reply.
    state.episode.canonical_id = state.service.read(|s| s.resolve_subject_id(subject_id));
    // The subject/progress above are the tile model's inputs.
    super::episode_tiles_refresh(state);
}

/// Paint the progress page from the cached watching list (`assemble_cached`:
/// the cache-first cards carry the same dataset air-time inference as the
/// refresh, so the cold-start first frame already has its clock; a missing
/// dataset or the air-time switch off leaves the date-only airdate). A
/// guest's cache is empty and the page keeps its loading hint.
///
/// Only a first paint (no cards yet) reads the cache. The refresh job's
/// cards already carry the dataset's air-time inference, and `Pull::Progress`
/// is marked once it lands — a later arrival does not refresh, so replacing
/// the cards here would drop the inferred clock for good.
pub(super) fn progress(state: &mut App) {
    if !state.progress.items.is_empty() {
        return;
    }
    let order_by_air_time = state.settings.order_by_air_time;
    let cards = state
        .service
        .read(|s| s.cached_progress_cards(order_by_air_time));
    if !cards.is_empty() {
        state.progress.items = cards;
        // The cached list restamps what the server holds (the unchanged
        // update guard of `Action::UpdateBook`).
        for item in &state.progress.items {
            state
                .book_saved
                .insert(item.subject_id, (item.chap_status, item.vol_status));
        }
    }
}

/// Change the collection immediately on category selection. Validate the stored type as
/// well as the key, and clear the list on a miss so another category cannot remain visible.
pub(super) fn collection(state: &mut App, kind: SubjectType) {
    let cached = state.service.read(|s| s.cached_collections(kind));
    state.collection.groups = match cached {
        Some(mut data) => bangumi_view_logic::collection::display_groups(&mut data.groups),
        None => Vec::new(),
    };
}

/// Paint the calendar page from the cached schedule, ordered like the load
/// job orders it (`reorder_by_today`).
pub(super) fn calendar(state: &mut App) {
    let mut groups = state.service.read(|s| s.cached_calendar());
    if groups.is_empty() {
        return;
    }
    let today_iso = format::format_js_date(bangumi_app::service::now_seconds());
    let today = format::weekday_of_iso(&today_iso);
    reorder_by_today(&mut groups, today);
    // The cached schedule carries no collection marks: the load fills them
    // from the batch endpoint (and its status cache) after the fetch was
    // cached, so a re-arrival would paint every card bare and the marks
    // vanish on returning to the page. Refill them from the
    // same status cache here — the memory-only read of `Job::LoadSearch`'s
    // mark fill (`jobs.rs`), so nothing touches disk or the network.
    if state.is_login() {
        bangumi_view_logic::calendar::fill_status(&mut groups, |id| {
            state
                .service
                .read(|s| {
                    s.cache
                        .lock()
                        .unwrap()
                        .cached_status(id, bangumi_app::service::now_seconds())
                })
                .and_then(|entry| entry.status.status_type())
        });
    }
    state.calendar.set_groups(groups);
}
