//! Keep the visible pages and cache-first navigation in step with confirmed writes.

use super::*;
use bangumi_app::protocol::{AccountChange, Change};

pub(super) fn external_change(state: &mut App, event: AccountChange) -> Vec<Effect> {
    if !state.service.read(|s| s.accept_change(event)) {
        return vec![];
    }
    let id = event.subject_id;
    match event.change {
        Change::Collection { kind, status, .. } => collection(state, id, status, kind),
        Change::Episode { id: ep, status } => {
            remember_edit(state, id);
            jobs::sync_episode_panel(state, ep, status);
            if let Some(item) = state.progress.items.iter_mut().find(|i| i.subject_id == id)
                && let Some(tile) = item.eps.iter_mut().flatten().find(|e| e.id == ep)
            {
                tile.ep_status = status;
                item.last_touch = bangumi_app::service::now_seconds();
                sort_watch_progress(&mut state.progress.items, state.settings.order_by_air_time);
            }
            if state.episode.subject_id == id {
                state.episode.progress = state.service.read(|s| s.cached_subject(id).progress);
                episode_tiles_refresh(state);
            }
            vec![Effect::Notify]
        }
    }
}

fn remember_edit(state: &mut App, id: i64) {
    if state.progress.loading && !state.progress.edits_during_load.contains(&id) {
        state.progress.edits_during_load.push(id);
    }
}

pub(super) fn collection(
    state: &mut App,
    id: i64,
    status: CollectionStatusType,
    kind: SubjectType,
) -> Vec<Effect> {
    remember_edit(state, id);
    let cached = state.service.read(|s| s.cached_subject(id));
    let kind = cached
        .subject
        .as_ref()
        .map_or(kind, |s| s.base.subject_type());
    let active_kind = SubjectType::ALL[state.collection.kind_index.min(4)];
    if kind == active_kind {
        hydrate::collection(state, kind);
    }
    for group in &mut state.calendar.groups {
        for item in group.items.iter_mut().filter(|i| i.base.id == id) {
            item.status = Some(status);
        }
    }
    for page in &mut state.search.pages {
        for item in page.items.iter_mut().filter(|i| i.base.id == id) {
            item.status = Some(status);
        }
    }
    if state.episode.subject_id == id {
        state.episode.collection_status = cached.status;
        seed_book_counters(state, id);
    }
    let mut effects = vec![Effect::Notify];
    let tracked = status == CollectionStatusType::Do
        && matches!(
            kind,
            SubjectType::Anime | SubjectType::Book | SubjectType::Real
        );
    if !tracked {
        state.progress.items.retain(|i| i.subject_id != id);
    } else if kind == SubjectType::Book
        && !state.book_pushing.contains(&id)
        && let Some(card) = state.progress.items.iter_mut().find(|i| i.subject_id == id)
        && let Some(entry) = state.service.read(|s| s.cached_subject(id).status)
    {
        card.chap_status = entry.ep_status;
        card.vol_status = entry.vol_status;
        state
            .book_saved
            .insert(id, (entry.ep_status, entry.vol_status));
    } else if !state.progress.items.iter().any(|i| i.subject_id == id) {
        preview(state, id);
        effects.push(Effect::Run(Job::SyncCard(id)));
    }
    if cached.subject.is_none()
        && !tracked
        && kind == active_kind
        && state.pulled.pulled(first_open::Pull::Collection(kind))
    {
        effects.push(Effect::Run(Job::SyncCard(id)));
    }
    effects
}

// The preview is memory-only. The worker fills missing episode data and precise times.
fn preview(state: &mut App, id: i64) {
    let card = state.service.read(|s| {
        let cache = s.cache.lock().unwrap();
        let row = cache.watching.iter().find(|w| w.subject_id == id)?;
        let mut card = WatchProgress::from_watching(row);
        card.process_episodes(cache.subjects.get(&id), None);
        card.process_progress(cache.progress.get(&id));
        Some(card)
    });
    replace(state, id, card);
}

fn replace(state: &mut App, id: i64, card: Option<WatchProgress>) {
    state.progress.items.retain(|i| i.subject_id != id);
    if let Some(card) = card {
        state
            .book_saved
            .insert(id, (card.chap_status, card.vol_status));
        state.progress.items.push(card);
        sort_watch_progress(&mut state.progress.items, state.settings.order_by_air_time);
    }
}

pub(super) fn replay_changes(state: &mut App) {
    for id in std::mem::take(&mut state.progress.edits_during_load) {
        state.service.read(|s| s.reconcile_collection(id));
        preview(state, id);
    }
}

pub(super) fn land_card(state: &mut App, id: i64, card: Option<WatchProgress>) -> Vec<Effect> {
    if !state.is_login() {
        return vec![];
    }
    let cached = state.service.read(|s| s.cached_subject(id));
    if let Some(subject) = &cached.subject
        && subject.base.subject_type() == SubjectType::ALL[state.collection.kind_index.min(4)]
    {
        hydrate::collection(state, subject.base.subject_type());
    }
    // A later change can remove a card before the worker finishes.
    if let Some(mut card) = card
        && cached.status.and_then(|e| e.status.status_type()) == Some(CollectionStatusType::Do)
        && !state.book_pushing.contains(&id)
    {
        card.process_progress(Some(&cached.progress));
        replace(state, id, Some(card));
    }
    vec![Effect::Notify]
}
