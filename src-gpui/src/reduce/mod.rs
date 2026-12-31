//! The reducer: pure state transitions of the UI, plus the synchronous job
//! bodies that run on background threads. No GPUI types here.

use crate::actions::{Action, Effect, Job, JobResult};
use crate::state::{
    App, CollectionEdit, FontChoice, GuideImage, MenuItem, ModalKind, NotifyType, OpenSelect,
    PopupMenu, menu_entries,
};
use bangumi_app::data_repo::{DataRepo, UpdateOutcome};
use bangumi_core::models::*;
use bangumi_view_logic::calendar::{CalendarOrder, reorder_by_today};
use bangumi_view_logic::domain;
use bangumi_view_logic::episode::{all_unmarked_main, batch_seen_selection, group_episodes};
use bangumi_view_logic::first_open;
use bangumi_view_logic::fonts::{self, FontRole};
use bangumi_view_logic::format;
use bangumi_view_logic::nav_history::NavEntry;
use bangumi_view_logic::number_box;
use bangumi_view_logic::page::Page;
use bangumi_view_logic::prefs::{
    COVER_SHAPE_PORTRAIT, COVER_SHAPE_SQUARE, DATA_INTERVAL_MAX, DATA_INTERVAL_MIN, FONT_SIZE_MAX,
    FONT_SIZE_MIN, UI_SCALE_MAX, UI_SCALE_MIN,
};
use bangumi_view_logic::search::SearchCategory;
use bangumi_view_logic::sites_dialog;
use bangumi_view_logic::startup;
use bangumi_view_logic::watch::{ProgressFilter, WatchProgress, sort_watch_progress};

// ---------------------------------------------------------------------------
// Reducing user actions
// ---------------------------------------------------------------------------

mod jobs;

use jobs::subject_name_kind;
pub use jobs::{apply_result, run_job};

mod hydrate;
mod sync;

pub fn reduce(state: &mut App, action: Action) -> Vec<Effect> {
    if let Action::EditCollectionOpen(id)
    | Action::OpenCollectionMenu(_, _, id)
    | Action::QuickCollectionStatus(id, _) = &action
        && state.subject_blocked(*id)
    {
        let message = if state.unavailable_subjects.contains(id) {
            bangumi_core::tr!("pages.episode.unavailable")
        } else {
            bangumi_core::tr!("pages.episode.failed")
        };
        return vec![Effect::Toast(message, NotifyType::Warn)];
    }
    match action {
        Action::ExternalChange(change) => sync::external_change(state, change),
        Action::Navigate(page) => navigate(state, page),
        Action::Back => {
            // Exclude the login guide from back navigation.
            if state.page == Page::Login {
                return vec![];
            }
            // Restore the subject and scroll slot of this history entry.
            if let Some(prev) = state.nav.pop() {
                goto(state, prev, true)
            } else {
                vec![]
            }
        }
        Action::Forward => {
            // Same as Back: the guide exits through its own buttons only.
            if state.page == Page::Login {
                return vec![];
            }
            // The instances stepped back over, walked forward again (the
            // mouse forward button), with the same restore.
            if let Some(next) = state.nav.advance() {
                goto(state, next, true)
            } else {
                vec![]
            }
        }
        Action::Refresh => refresh(state),
        Action::OpenSearch => navigate(state, Page::Search),
        Action::OpenSettings => navigate(state, Page::Settings),
        Action::OpenSubject(id) => {
            state.episode = Default::default();
            state.episode.subject_id = id;
            // The subject load rides on the page switch (`goto`'s episode arm).
            navigate(state, Page::Episode)
        }
        Action::OpenDetail => navigate(state, Page::Detail),
        Action::GuestAccess => {
            // Start a fresh guest session on the saved public page, falling back to the
            // calendar if the destination requires authentication.
            let origin = state.login_guide_origin.take();
            match startup::guest_exit(origin.map(|entry| entry.page)) {
                Some(page) => {
                    let subject = origin.map_or(0, |entry| entry.subject);
                    state.nav.clear_on(page, subject);
                    // A cache-only restore (like Back): the page left behind
                    // the guide stands as it was.
                    goto(state, state.nav.current(), true)
                }
                None => {
                    state.nav.clear(Page::Calendar);
                    state.page = Page::Calendar;
                    vec![Effect::Run(Job::LoadCalendar), Effect::Notify]
                }
            }
        }

        // -- session ---------------------------------------------------------
        Action::StartLogin => {
            if !state.service.read(|s| s.transport().oauth_available()) {
                return vec![Effect::Toast(
                    bangumi_core::tr!("actions.login.unconfigured"),
                    NotifyType::Warn,
                )];
            }
            // The browser goes to the authorization page and that page calls
            // back at `bangumi-rs://authorize` (this app's
            // registered redirect); the dialog carries the wait and a retry.
            // Demo stays offline — the waiting surface is exactly what its
            // screenshot shows.
            let now = bangumi_app::service::now_seconds();
            let nonce = bangumi_app::protocol::new_state_nonce();
            let url = state.login.begin(nonce.clone(), now);
            state.set_modal(ModalKind::Login);
            if state.service.read(|s| s.is_demo()) {
                vec![Effect::Notify]
            } else {
                // Windows starts the scheme handler as a fresh process: park
                // the attempt's CSRF nonce so that process can still check
                // the callback's `state` against the attempt that asked for
                // it (instead of skipping the check with an empty memory).
                state.service.read(|s| {
                    bangumi_app::protocol::remember_pending_login(s.store().dir(), &nonce, now)
                });
                vec![Effect::OpenUrl(url), Effect::Notify]
            }
        }
        Action::LoginRedirect(url) => {
            if state.is_login() {
                // Require logout before switching accounts. Never exchange a callback code
                // in an active session.
                if matches!(
                    bangumi_view_logic::login::parse_redirect(&url),
                    bangumi_view_logic::login::Redirect::Code { .. }
                ) {
                    state.login.finish();
                    state.set_modal(ModalKind::None);
                    vec![Effect::Toast(
                        bangumi_core::tr!("actions.login.already"),
                        NotifyType::Warn,
                    )]
                } else {
                    vec![]
                }
            } else {
                // A redirect delivered to a fresh process (Windows launches
                // the scheme handler): restore the CSRF nonce parked by the
                // process that opened the browser, or the check cannot run.
                if state.login.pending_state().is_none() {
                    let now = bangumi_app::service::now_seconds();
                    let pending = state
                        .service
                        .read(|s| bangumi_app::protocol::pending_login(s.store().dir()));
                    if let Some(pending) = pending {
                        state.login.resume(pending.state, now);
                    }
                }
                let outcome = state.login.on_redirect(&url);
                // The parked attempt is spent once its code is on the way. A
                // refused redirect leaves it parked: the genuine callback
                // may still arrive, and the state check holds it to the
                // attempt that actually asked for it.
                if matches!(
                    outcome,
                    bangumi_view_logic::login::RedirectOutcome::Exchange(_)
                ) {
                    state
                        .service
                        .read(|s| bangumi_app::protocol::forget_pending_login(s.store().dir()));
                }
                match outcome {
                    bangumi_view_logic::login::RedirectOutcome::Exchange(code) => {
                        state.loading = true;
                        vec![Effect::Run(Job::LoginCode(code)), Effect::Notify]
                    }
                    bangumi_view_logic::login::RedirectOutcome::Refused(_) => {
                        // The dialog shows what happened and offers a retry;
                        // a refusal outside an attempt is nothing to surface.
                        if state.login.is_active() {
                            state.set_modal(ModalKind::Login);
                        }
                        vec![Effect::Notify]
                    }
                    bangumi_view_logic::login::RedirectOutcome::NotForUs => vec![],
                }
            }
        }
        Action::LoginCancel => {
            state.login.cancel();
            state.set_modal(ModalKind::None);
            state
                .service
                .read(|s| bangumi_app::protocol::forget_pending_login(s.store().dir()));
            vec![Effect::Notify]
        }
        Action::OpenLoginGuide => show_login_guide(state),
        Action::LogoutConfirm => {
            state.set_modal(ModalKind::LogoutConfirm);
            vec![Effect::Notify]
        }
        Action::Logout => {
            // A queued confirmation can outlive the panel that requested it.
            if !matches!(state.modal, ModalKind::LogoutConfirm) {
                return vec![];
            }
            state.set_modal(ModalKind::None);
            state.loading = true;
            vec![Effect::Run(Job::Logout), Effect::Notify]
        }
        Action::CloseModal => {
            state.set_modal(ModalKind::None);
            state.menu = None;
            vec![Effect::Notify]
        }

        // -- progress page ----------------------------------------------------
        Action::MarkNextEp(subject_id) => {
            let Some(item) = state
                .progress
                .items
                .iter()
                .find(|i| i.subject_id == subject_id)
            else {
                return vec![];
            };
            // Reject duplicate marks even if an input was queued before the spinner
            // appeared.
            if item.is_updating {
                return vec![];
            }
            let Some(next) = item.next_ep() else {
                return vec![];
            };
            let ep_id = next.id;
            if let Some(item) = state
                .progress
                .items
                .iter_mut()
                .find(|i| i.subject_id == subject_id)
            {
                item.is_updating = true;
            }
            vec![
                Effect::Run(Job::SetEpStatus(ep_id, EpStatusType::Watched)),
                Effect::Notify,
            ]
        }
        Action::MarkNextChap(subject_id, value) => {
            if let Some(item) = state
                .progress
                .items
                .iter_mut()
                .find(|i| i.subject_id == subject_id)
            {
                item.chap_status = value.max(0);
            }
            // The same local counter on the book chapter page (its edit
            // rows read `App::book_counters`): a write keeps every surface
            // of the subject's counter in step instead of letting the two
            // stores drift apart.
            if state.episode.subject_id == subject_id {
                state.episode.book_chap = value.max(0);
            }
            vec![Effect::Notify]
        }
        Action::MarkNextVol(subject_id, value) => {
            if let Some(item) = state
                .progress
                .items
                .iter_mut()
                .find(|i| i.subject_id == subject_id)
            {
                item.vol_status = value.max(0);
            }
            if state.episode.subject_id == subject_id {
                state.episode.book_vol = value.max(0);
            }
            vec![Effect::Notify]
        }
        Action::UpdateBook(subject_id) => {
            // The counters the pressing surface shows (the one read rule of
            // `App::book_counters`).
            let Some((chap, vol)) = state.book_counters(subject_id) else {
                return vec![];
            };
            // Marking progress is a signed-in action, like the episode
            // panel's marks (`Action::SetEpStatus`): a guest's press meets
            // the login prompt instead of a failed request.
            if !state.is_login() {
                return vec![Effect::Toast(
                    bangumi_core::tr!("actions.needLogin"),
                    NotifyType::Warn,
                )];
            }
            // The API rejects a push that repeats the saved counters, so an
            // update that changes nothing is answered here with its own
            // notice instead of a doomed request.
            if state.book_saved.get(&subject_id) == Some(&(chap, vol)) {
                return vec![Effect::Toast(
                    bangumi_core::tr!("actions.mark.progressUnchanged"),
                    NotifyType::Message,
                )];
            }
            // Serialize updates per subject. Coalesce pending increments into a final write
            // of the latest counters.
            if state.book_pushing.contains(&subject_id) {
                state.book_push_queued.insert(subject_id);
                return vec![Effect::Notify];
            }
            state.book_pushing.insert(subject_id);
            if let Some(item) = state
                .progress
                .items
                .iter_mut()
                .find(|i| i.subject_id == subject_id)
            {
                item.is_updating = true;
            }
            vec![
                Effect::Run(Job::UpdateBook(subject_id, chap, vol)),
                Effect::Notify,
            ]
        }
        Action::OpenAirSite(url) => vec![Effect::OpenUrl(url)],
        #[cfg(debug_assertions)]
        Action::OpenNetworkDebug => vec![Effect::OpenNetworkDebug],
        Action::CalendarOrder(order) => {
            state.calendar.set_order(order);
            vec![Effect::Notify]
        }
        Action::ProgressFilter(filter) => {
            // A local filter over the already-loaded cards: no job, no cache,
            // no preference. Card drafts stay in their (subject, counter)
            // map — hiding a card never clears anything on it.
            state.progress.filter = filter;
            vec![Effect::Notify]
        }

        // -- collection page ----------------------------------------------------
        Action::CollectionType(index) => {
            state.collection.kind_index = index;
            state.prefs.collection_type = index;
            let kind = SubjectType::ALL[index.min(4)];
            // Hydrate the selected category before requesting fresh data. Clear the
            // previous list on a cache miss.
            hydrate::collection(state, kind);
            // The switch is a load of its own: the busy flag
            // keeps the refresh button from racing it, and the result's own
            // landing check (`JobResult::Collections`) keeps a slower result
            // of the previous type from overwriting the new set.
            state.collection.loading = true;
            vec![Effect::Run(Job::LoadCollections(kind)), Effect::Notify]
        }

        // -- collection status -------------------------------------------------
        Action::EditCollectionOpen(subject_id) => {
            // Route all guest collection edits to the full-window login guide.
            if !state.is_login() {
                return show_login_guide(state);
            }
            let (name, kind) = subject_name_kind(state, subject_id);
            let detail_pending = state.episode.subject_id != subject_id || !state.detail_ready();
            // Leave status unselected for a new entry. Restore the current rating, comment
            // and privacy flag before saving. Batch results and companion notifications
            // omit private fields.
            let loaded_entry = state.service.read(|s| {
                s.cache
                    .lock()
                    .unwrap()
                    .fresh_status(subject_id, bangumi_app::service::now_seconds())
            });
            let (status, has_status, rating, comment, privacy, loaded) = match &loaded_entry {
                Some(entry) => (
                    entry
                        .status
                        .status_type()
                        .unwrap_or(CollectionStatusType::Wish),
                    entry.status.status_type().is_some(),
                    entry.rating,
                    entry.comment.clone(),
                    entry.private != 0,
                    true,
                ),
                None => (
                    CollectionStatusType::Wish,
                    false,
                    0,
                    String::new(),
                    false,
                    false,
                ),
            };
            state.set_modal(ModalKind::CollectionEdit(CollectionEdit {
                subject_id,
                subject_name: name,
                detail_pending,
                kind,
                status,
                has_status,
                rating,
                comment,
                privacy,
                saving: false,
                loaded,
            }));
            if loaded && !detail_pending {
                vec![Effect::Notify]
            } else {
                // Reuse in-flight page requests for both the entry and the subject name.
                // Confirm waits for the entry.
                let mut effects = vec![Effect::Notify];
                let detail_in_flight =
                    state.episode.loading && state.episode.subject_id == subject_id;
                let status_in_flight =
                    state.episode.status_loading && state.episode.subject_id == subject_id;
                if detail_pending && !detail_in_flight {
                    effects.push(Effect::Run(Job::LoadSubject(subject_id)));
                }
                if !loaded && !status_in_flight {
                    effects.push(Effect::Run(Job::LoadSubjectStatus(subject_id)));
                }
                effects
            }
        }
        Action::QuickCollectionStatus(subject_id, status) => {
            // The same gate behind the cards' right-click menu (its menu is
            // gated at `OpenCollectionMenu`; this arm keeps a stale menu's
            // entry from slipping past).
            if !state.is_login() {
                return show_login_guide(state);
            }
            let (name, kind) = subject_name_kind(state, subject_id);
            let status_label = domain::label(domain::collection_status_key(status, kind));
            vec![
                Effect::Run(Job::UpdateCollection(
                    subject_id,
                    status,
                    String::new(),
                    0,
                    false,
                )),
                Effect::Toast(
                    bangumi_core::tr!(
                        "actions.mark.inProgress",
                        name = name,
                        status = status_label
                    ),
                    NotifyType::Message,
                ),
            ]
        }
        Action::EditStatus(status) => {
            if let ModalKind::CollectionEdit(edit) = &mut state.modal {
                edit.status = status;
                edit.has_status = true;
            }
            vec![Effect::Notify]
        }
        Action::EditRating(rating) => {
            if let ModalKind::CollectionEdit(edit) = &mut state.modal {
                edit.rating = rating.clamp(0, 10);
            }
            vec![Effect::Notify]
        }
        Action::EditComment(comment) => {
            if let ModalKind::CollectionEdit(edit) = &mut state.modal {
                edit.comment = comment;
            }
            vec![]
        }
        Action::EditPrivacy(privacy) => {
            if let ModalKind::CollectionEdit(edit) = &mut state.modal {
                edit.privacy = privacy;
            }
            vec![Effect::Notify]
        }
        Action::EditSubmit => {
            let ModalKind::CollectionEdit(edit) = &mut state.modal else {
                return vec![];
            };
            // The save waits for the current entry (it carries the values a
            // save would otherwise wipe) and one save is enough while the
            // request is in flight.
            if edit.saving
                || !edit.loaded
                || edit.detail_pending
                || state.unavailable_subjects.contains(&edit.subject_id)
            {
                return vec![];
            }
            if !edit.has_status {
                state.notify(
                    bangumi_core::tr!("actions.mark.selectStatus"),
                    NotifyType::Warn,
                );
                return vec![Effect::Notify];
            }
            edit.saving = true;
            let job = Job::UpdateCollection(
                edit.subject_id,
                edit.status,
                edit.comment.clone(),
                edit.rating,
                edit.privacy,
            );
            let mut effects = vec![Effect::Run(job), Effect::Notify];
            // Optionally mark every episode watched when the subject is marked complete.
            if edit.status == CollectionStatusType::Collect && state.settings.eps_batch {
                let subject_id = edit.subject_id;
                if state.episode.subject_id == subject_id
                    && let Some(subject) = &state.episode.subject
                {
                    let eps = collect_episode_for_sort(subject, &state.episode.progress);
                    let ids = all_unmarked_main(&eps);
                    if let Some(&anchor) = ids.last() {
                        effects.insert(0, Effect::Run(Job::SetEpStatusBatch(anchor, ids)));
                    }
                }
            }
            effects
        }

        // -- episode page ------------------------------------------------------
        Action::SetEpStatus(ep_id, status) => {
            if !state.is_login() {
                return vec![Effect::Toast(
                    bangumi_core::tr!("actions.needLogin"),
                    NotifyType::Warn,
                )];
            }
            // The flyout stays open: it shows a spinner while the save is in
            // flight and updates its segmented bar when the job lands.
            if let ModalKind::EpisodePop(pop) = &mut state.modal {
                pop.loading = true;
            }
            state.episode.updating = true;
            vec![Effect::Run(Job::SetEpStatus(ep_id, status)), Effect::Notify]
        }
        Action::BatchSeen(ep_id) => {
            if !state.is_login() {
                return vec![Effect::Toast(
                    bangumi_core::tr!("actions.needLogin"),
                    NotifyType::Warn,
                )];
            }
            let Some(subject) = state.episode.subject.clone() else {
                return vec![];
            };
            let eps = collect_episode_for_sort(&subject, &state.episode.progress);
            let ids = batch_seen_selection(&eps, ep_id);
            if ids.is_empty() {
                return vec![Effect::Toast(
                    bangumi_core::tr!("actions.mark.noEpisodes"),
                    NotifyType::Warn,
                )];
            }
            if let ModalKind::EpisodePop(pop) = &mut state.modal {
                pop.loading = true;
            }
            let anchor = ep_id;
            state.episode.updating = true;
            vec![
                Effect::Run(Job::SetEpStatusBatch(anchor, ids)),
                Effect::Notify,
            ]
        }
        Action::ShareLink => {
            let id = share_subject_id(state);
            vec![
                Effect::Copy(format!("https://bgm.tv/subject/{id}")),
                Effect::Toast(bangumi_core::tr!("actions.copy.link"), NotifyType::Message),
            ]
        }
        Action::CopySubjectId => {
            let id = share_subject_id(state);
            vec![
                Effect::Copy(id.to_string()),
                Effect::Toast(
                    bangumi_core::tr!("actions.copy.subjectId"),
                    NotifyType::Message,
                ),
            ]
        }
        Action::OpenSubjectWeb => {
            let id = share_subject_id(state);
            vec![Effect::OpenUrl(format!("https://bgm.tv/subject/{id}"))]
        }
        Action::ShareOther => {
            // Ask the platform to share the subject link and report whether a panel opened.
            let id = share_subject_id(state);
            vec![Effect::Share(format!("https://bgm.tv/subject/{id}"))]
        }

        // -- search page -------------------------------------------------------
        Action::SearchText(text) => {
            state.search.text = text;
            // Only keyword edits trigger suggestions.
            state.search.open_suggestions();
            vec![]
        }
        Action::SearchSubmit => {
            // A committed query collapses the drop-down right away (original
            // `QuerySubmitted` / `SuggestionChosen`) — not when the results
            // land (and never if they don't).
            state.search.close_suggestions();
            let text = state.search.text.clone();
            if let Some(id) = bangumi_view_logic::search::SearchState::parse_subject_id(&text) {
                return reduce(state, Action::OpenSubject(id));
            }
            if text.trim().is_empty() {
                return vec![];
            }
            // The same query is already loading (refresh re-entrancy guard): the
            // repeat press rides it instead of racing — and re-appending
            // into — the results of a second job.
            if state.search.page().loading && state.search.page().last_query == text {
                return vec![Effect::Notify];
            }
            state.search.reset_page();
            vec![
                Effect::Run(Job::LoadSearch(text, state.search.category, 0)),
                Effect::Notify,
            ]
        }
        Action::SearchCategory(category) => {
            state.search.category = category;
            let mut effects = vec![Effect::Notify];
            if state.search.needs_search() {
                let text = state.search.text.clone();
                state.search.reset_page();
                effects.insert(0, Effect::Run(Job::LoadSearch(text, category, 0)));
            }
            effects
        }
        Action::SearchLoadMore => {
            if state.search.page().loading || state.search.page().finished {
                return vec![];
            }
            // Continue paging the submitted query even if the user has since edited the
            // search box.
            let text = state.search.page().last_query.clone();
            if text.trim().is_empty() {
                return vec![];
            }
            let offset = state.search.next_offset();
            let category = state.search.category;
            let page = state.search.page_mut();
            page.loading = true;
            // This dispatch is the retry a failed page parked for.
            page.failed = false;
            vec![
                Effect::Run(Job::LoadSearch(text, category, offset)),
                Effect::Notify,
            ]
        }

        // -- settings ----------------------------------------------------------
        Action::ProxyMode(mode) => {
            state.settings.proxy_mode = mode.to_string();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::ProxyUrl(url) => {
            state.settings.proxy_url = url;
            state.service.read(|s| s.save_settings(&state.settings));
            vec![]
        }
        Action::ThemeMode(mode) => {
            state.settings.theme_mode = mode.to_string();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::SetFontSize(size) => {
            // The box already parsed and clamped the typed text; sanitize
            // turns anything out of range (a hand-edited file) back to the
            // default (Argus `appearance::Setting::load`). The same value
            // commits nothing (Argus `commit_appearance`).
            if state.settings.font_size == size {
                return vec![];
            }
            state.settings.font_size = size;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::FontSizeSpin(up) => {
            // One step of the box's text (Argus `Setting::spin`): at the end
            // it moves toward the value stays and nothing is saved.
            let Some(next) = number_box::spin(
                &state.settings.font_size.to_string(),
                up,
                FONT_SIZE_MIN..=FONT_SIZE_MAX,
            ) else {
                return vec![];
            };
            state.settings.font_size = next;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::SetLanguage(language) => {
            // The language applies at once (Argus `commands/settings.rs
            // set_language`): the View's apply path re-resolves the locale
            // and invalidates the text measurements on the next dispatch.
            if state.settings.language == language {
                return vec![];
            }
            state.settings.language = language;
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::SetUiScale(scale) => {
            // The box already parsed and clamped the typed text (Argus
            // `commit_appearance`); sanitize turns anything out of range (a
            // hand-edited file) back to the default (`Setting::load`).
            if state.settings.ui_scale == scale {
                return vec![];
            }
            state.settings.ui_scale = scale;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::UiScaleSpin(up) => {
            // One step of the box's text (Argus `Setting::spin`), as the
            // font size's does.
            let Some(next) = number_box::spin(
                &state.settings.ui_scale.to_string(),
                up,
                UI_SCALE_MIN..=UI_SCALE_MAX,
            ) else {
                return vec![];
            };
            state.settings.ui_scale = next;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::ChooseFont(role) => {
            let saved = match role {
                FontRole::Interface => &state.settings.font_family,
                FontRole::Mono => &state.settings.mono_font_family,
            };
            state.set_modal(ModalKind::Fonts(FontChoice {
                role,
                picked: fonts::saved(saved),
                query: String::new(),
            }));
            vec![Effect::Notify]
        }
        Action::FontPick(name) => {
            if let ModalKind::Fonts(choice) = &mut state.modal {
                choice.picked = name;
            }
            vec![Effect::Notify]
        }
        Action::FontQuery(query) => {
            if let ModalKind::Fonts(choice) = &mut state.modal {
                choice.query = query;
            }
            vec![Effect::Notify]
        }
        Action::FontApply => {
            // The family picked saves under its role (Argus
            // `apply_font_pick`); the same choice saves nothing.
            let choice = match &state.modal {
                ModalKind::Fonts(choice) => choice.clone(),
                _ => return vec![],
            };
            state.set_modal(ModalKind::None);
            let slot = match choice.role {
                FontRole::Interface => &mut state.settings.font_family,
                FontRole::Mono => &mut state.settings.mono_font_family,
            };
            let picked = choice.picked.unwrap_or_default();
            if *slot == picked {
                return vec![Effect::Notify];
            }
            *slot = picked;
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::FontReset(role) => {
            // Back to the theme's family (Argus `save_font(target, None)`).
            let slot = match role {
                FontRole::Interface => &mut state.settings.font_family,
                FontRole::Mono => &mut state.settings.mono_font_family,
            };
            if slot.is_empty() {
                return vec![];
            }
            slot.clear();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::ToggleShowMemory => {
            state.prefs.show_memory = !state.prefs.show_memory;
            state.service.read(|s| s.save_prefs(&state.prefs));
            vec![Effect::Notify]
        }
        Action::ToggleMcpEnabled => {
            state.settings.mcp_enabled = !state.settings.mcp_enabled;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::ToggleMcpWrite => {
            state.settings.mcp_write_enabled = !state.settings.mcp_write_enabled;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::ToggleMcpLog => {
            state.settings.mcp_log = !state.settings.mcp_log;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            state.mcp_access = crate::state::McpAccess::Unchecked;
            if state.settings.mcp_log && state.settings.mcp_enabled {
                return vec![Effect::Run(Job::McpAccess), Effect::Notify];
            }
            vec![Effect::Notify]
        }
        Action::OpenMcpLogFolder => vec![Effect::OpenMcpLogFolder],
        Action::ToggleStatusBar => {
            state.prefs.show_status_bar = !state.prefs.show_status_bar;
            state.service.read(|s| s.save_prefs(&state.prefs));
            vec![Effect::Notify]
        }
        Action::ToggleEpsBatch => {
            state.settings.eps_batch = !state.settings.eps_batch;
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::ToggleSubjectComplete => {
            state.settings.subject_complete = !state.settings.subject_complete;
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::SetOrderByAirTime(by_air_time) => {
            if state.settings.order_by_air_time != by_air_time {
                state.settings.order_by_air_time = by_air_time;
                sort_watch_progress(&mut state.progress.items, by_air_time);
                state.service.read(|s| s.save_settings(&state.settings));
            }
            vec![Effect::Notify]
        }
        Action::ToggleUseBangumiData => {
            state.settings.use_bangumi_data = !state.settings.use_bangumi_data;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            let mut effects = vec![Effect::Notify];
            effects.extend(recompute_progress_air_time(state));
            effects
        }
        Action::ToggleAirSites => {
            state.settings.use_bangumi_data_air_sites = !state.settings.use_bangumi_data_air_sites;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            // The shown site list follows the switch at once (it hides or
            // comes back without a reload).
            let mut effects = air_sites_refresh(state);
            effects.push(Effect::Notify);
            effects
        }
        Action::ToggleBiliApp => {
            state.settings.use_bili_app = !state.settings.use_bili_app;
            state.service.read(|s| s.save_settings(&state.settings));
            // The bilibili app-scheme links resolve differently now —
            // rebuild the stream (the season-id pass follows it).
            let mut effects = air_sites_refresh(state);
            effects.push(Effect::Notify);
            effects
        }
        Action::ToggleAirTime => {
            state.settings.use_bangumi_data_air_time = !state.settings.use_bangumi_data_air_time;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            let mut effects = vec![Effect::Notify];
            effects.extend(recompute_progress_air_time(state));
            effects
        }
        Action::ToggleDataAutoUpdate => {
            // Use one switch for automatic dataset checks and downloads.
            state.settings.bangumi_data_auto_update = !state.settings.bangumi_data_auto_update;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::UiMotion(on) => {
            // 界面动画 (Argus `settings/animation.rs::motion_toggle`): an
            // explicit choice replaces the system default (reduce `true` =
            // animations off).
            state.settings.ui_motion = if on { "on" } else { "off" }.to_string();
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::SetReduceMotion(!on), Effect::Notify]
        }
        Action::ToggleBackgroundLowPower => {
            // 后台窗口低功耗 (设置-动画): a preferences-bag value read when
            // the window is made (next launch applies it). Off is the
            // default; only the opt-in throttle is written.
            state.prefs.background_low_power = !state.prefs.background_low_power;
            state.service.read(|s| s.save_prefs(&state.prefs));
            vec![Effect::Notify]
        }
        Action::ToggleHardwareAcceleration => {
            // 硬件加速 (设置-动画, Argus `SetHardwareAcceleration`): the
            // renderer request follows at once where a renderer routes it
            // (`graphics::apply_graphics_settings`; the GPU choice is kept
            // for when acceleration is on again, Argus keeps it too).
            state.settings.hardware_acceleration = !state.settings.hardware_acceleration;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            crate::graphics::apply_graphics_settings(&state.settings);
            vec![Effect::Notify]
        }
        Action::SetGraphicsAdapter(adapter) => {
            // 渲染 GPU (设置-动画, Argus `SetGraphicsAdapter`).
            state.settings.graphics_adapter = adapter;
            state.settings.sanitize();
            state.service.read(|s| s.save_settings(&state.settings));
            crate::graphics::apply_graphics_settings(&state.settings);
            vec![Effect::Notify]
        }
        Action::DataInterval(days) => {
            let days = days.clamp(DATA_INTERVAL_MIN, DATA_INTERVAL_MAX);
            if state.settings.bangumi_data_check_interval != days {
                state.settings.bangumi_data_check_interval = days;
                state.service.read(|s| s.save_settings(&state.settings));
                vec![Effect::Notify]
            } else {
                vec![]
            }
        }
        Action::DataIntervalSpin(up) => {
            // The check-interval box steps as the font-size box does
            // (Argus `Setting::spin`).
            let Some(next) = number_box::spin(
                &state.settings.bangumi_data_check_interval.to_string(),
                up,
                DATA_INTERVAL_MIN..=DATA_INTERVAL_MAX,
            ) else {
                return vec![];
            };
            state.settings.bangumi_data_check_interval = next;
            state.service.read(|s| s.save_settings(&state.settings));
            vec![Effect::Notify]
        }
        Action::ClearCache => {
            state.loading = true;
            vec![Effect::Run(Job::ClearCache), Effect::Notify]
        }
        Action::UpdateBangumiData(force) => {
            state.loading = true;
            vec![Effect::Run(Job::UpdateBangumiData(force)), Effect::Notify]
        }
        Action::SitesOpen => {
            let dataset = state.service.read(|s| s.load_dataset());
            let order = state.service.read(|s| s.enabled_site_order());
            // One staging list per `siteMeta` site: enabled rows first in
            // the saved order, the rest after them in dataset order
            // (`bangumi_view_logic::sites_dialog::panel_rows`).
            state.sites.rows = sites_dialog::panel_rows(&dataset, &order);
            state.set_modal(ModalKind::Sites);
            vec![Effect::Notify]
        }
        Action::SitesToggle(index, enable) => {
            if let Some(row) = state.sites.rows.get_mut(index) {
                row.checked = enable;
            }
            vec![Effect::Notify]
        }
        Action::SitesMove(from, to) => {
            if from < state.sites.rows.len() && to < state.sites.rows.len() {
                let row = state.sites.rows.remove(from);
                state.sites.rows.insert(to, row);
            }
            vec![Effect::Notify]
        }
        Action::SitesSave => {
            if !matches!(state.modal, ModalKind::Sites) {
                return vec![];
            }
            // Persist only enabled sites, in panel order.
            let order = sites_dialog::save_order(&state.sites.rows);
            state.service.read(|s| {
                let mut config = s.load_data_config();
                config.sites_enabled_order = order;
                s.save_data_config(&config);
            });
            state.set_modal(ModalKind::None);
            let mut effects = vec![
                Effect::Toast(
                    bangumi_core::tr!("actions.sites.saved"),
                    NotifyType::Message,
                ),
                Effect::Notify,
            ];
            // The enabled order just changed: the episode page's split
            // button list follows it at once.
            effects.extend(air_sites_refresh(state));
            effects
        }
        Action::SitesReset => {
            // Staging only: the default panel (every `onair` site enabled,
            // the dataset's own order — `DataSet::onair_site_keys`) with no
            // disk write; whether it is saved stays with the user.
            let dataset = state.service.read(|s| s.load_dataset());
            state.sites.rows = sites_dialog::default_rows(&dataset);
            vec![Effect::Notify]
        }

        Action::OpenCollectionMenu(x, y, subject_id) => {
            state.share_menu_open = false;
            // 改收藏状态 gate: a guest's right-click on a card
            // opens the login guide instead of the status menu.
            if !state.is_login() {
                return show_login_guide(state);
            }
            let (_, kind) = subject_name_kind(state, subject_id);
            let items = CollectionStatusType::ALL
                .into_iter()
                .map(|status| {
                    MenuItem::item(
                        domain::label(domain::collection_status_key(status, kind)),
                        Action::QuickCollectionStatus(subject_id, status),
                    )
                })
                .collect::<Vec<_>>();
            // A context menu opens at the pointer, its top-left corner there
            // so the body spreads to the lower right and only flips when it
            // would leave the window (Argus `menus.rs:386-410` `menu_origin`).
            state.menu = Some(PopupMenu::open(
                (x, y),
                Some(bangumi_core::tr!("actions.menu.changeStatus")),
                items,
            ));
            vec![Effect::Notify]
        }
        Action::OpenProgressSitesMenu(x, y, subject_id) => {
            state.share_menu_open = false;
            // Resolve the context menu locally when broadcast sites are enabled, without
            // waiting for season ID lookups.
            if !state.settings.use_bangumi_data_air_sites {
                return vec![];
            }
            let sites = state.service.read(|s| s.air_site_links_local(subject_id));
            let items = if sites.is_empty() {
                vec![MenuItem {
                    disabled: true,
                    ..MenuItem::item(
                        bangumi_core::tr!("pages.progress.noSites"),
                        Action::CloseMenu,
                    )
                }]
            } else {
                sites
                    .into_iter()
                    .map(|(title, url)| MenuItem::item(title, Action::OpenAirSite(url)))
                    .collect()
            };
            state.menu = Some(PopupMenu::open(
                (x, y),
                Some(bangumi_core::tr!("pages.episode.sites")),
                items,
            ));
            vec![Effect::Notify]
        }
        Action::OpenEpisodePanel(y, ep_id) => {
            // The panel is a popover anchored to the tile; the state only
            // tracks which episode's panel is open.
            state.menu = None;
            let ep = episode_groups(state)
                .iter()
                .flat_map(|(_, eps)| eps)
                .find(|e| e.id == ep_id)
                .cloned();
            if let Some(ep) = ep {
                // The flyout (~250 px) opens above the tile, centred on it;
                // near the top of the window it flips below the button.
                state.set_modal(ModalKind::EpisodePop(crate::state::EpisodePop {
                    ep,
                    flip_down: episode_flip_down(y),
                    loading: false,
                }));
            }
            vec![Effect::Notify]
        }
        Action::DismissEpisodePanel(ep_id) => {
            // A popover closing must not close a panel that has already
            // switched to another tile in the same press.
            if matches!(&state.modal, ModalKind::EpisodePop(pop) if pop.ep.id == ep_id) {
                state.set_modal(ModalKind::None);
                vec![Effect::Notify]
            } else {
                vec![]
            }
        }
        Action::ToggleNavPosition => {
            state.prefs.nav_position = if state.prefs.nav_on_side() {
                "top"
            } else {
                "side"
            }
            .to_string();
            state.nav.set_top_nav(!state.prefs.nav_on_side());
            state.service.read(|s| s.save_prefs(&state.prefs));
            vec![Effect::Notify]
        }
        Action::SetNavSide | Action::SetNavTop => {
            let target = if matches!(action, Action::SetNavSide) {
                "side"
            } else {
                "top"
            };
            let changed = state.prefs.nav_position != target;
            if changed {
                state.prefs.nav_position = target.to_string();
                state.service.read(|s| s.save_prefs(&state.prefs));
            }
            // The temp-tab rule follows the navigation mode: top mode's
            // 用户/设置/关于 are temporary tabs, the side rail's bottom group
            // keeps them ordinary pages.
            state.nav.set_top_nav(!state.prefs.nav_on_side());
            if changed {
                vec![Effect::Notify]
            } else {
                vec![]
            }
        }
        Action::ToggleNavCollapse => {
            state.prefs.nav_collapsed = !state.prefs.nav_collapsed;
            state.service.read(|s| s.save_prefs(&state.prefs));
            vec![Effect::Notify]
        }
        Action::SetNavWidth(width) => {
            if state.prefs.set_nav_width(width) {
                state.service.read(|s| s.save_prefs(&state.prefs));
            }
            vec![Effect::Notify]
        }
        Action::ToggleAlwaysOnTop => {
            state.prefs.always_on_top = !state.prefs.always_on_top;
            state.service.read(|s| s.save_prefs(&state.prefs));
            vec![Effect::Notify]
        }
        Action::CoverShape(shape) => {
            // Apply the cover shape on the next frame, falling back to square for unknown
            // values.
            let shape = if shape == COVER_SHAPE_PORTRAIT {
                COVER_SHAPE_PORTRAIT
            } else {
                COVER_SHAPE_SQUARE
            };
            if state.prefs.cover_shape != shape {
                state.prefs.cover_shape = shape.to_string();
                state.service.read(|s| s.save_prefs(&state.prefs));
                vec![Effect::Notify]
            } else {
                vec![]
            }
        }
        Action::ToggleSitesMenu(x, y) => {
            if state.menu.is_some() {
                state.menu = None;
                return vec![Effect::Notify];
            }
            state.share_menu_open = false;
            let sites = state.episode.sites.clone();
            let items = sites
                .into_iter()
                .map(|(title, url)| MenuItem::item(title, Action::OpenAirSite(url)))
                .collect::<Vec<_>>();
            state.menu = Some(PopupMenu::open(
                (x, y),
                Some(bangumi_core::tr!("pages.episode.sites")),
                items,
            ));
            vec![Effect::Notify]
        }
        Action::OpenShareMenu => {
            // The share menu is a component popover anchored to the button
            // itself (centred on its top edge), so it takes no coordinates.
            state.menu = None;
            state.share_menu_open = true;
            vec![Effect::Notify]
        }
        Action::OpenTypeMenu(x, y) | Action::OpenSearchCatMenu(x, y) => {
            state.share_menu_open = false;
            let items = if matches!(action, Action::OpenTypeMenu(_, _)) {
                SubjectType::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(i, kind)| {
                        MenuItem::item(
                            domain::label(domain::subject_type_key(kind)),
                            Action::CollectionType(i),
                        )
                    })
                    .collect::<Vec<_>>()
            } else {
                SearchCategory::ALL
                    .into_iter()
                    .map(|c| MenuItem::item(c.title(), Action::SearchCategory(c)))
                    .collect::<Vec<_>>()
            };
            state.menu = Some(PopupMenu::open((x, y), None, items));
            vec![Effect::Notify]
        }
        Action::OpenCalendarOrderMenu(x, y) => {
            state.share_menu_open = false;
            let mut menu = PopupMenu::open((x, y), None, calendar_order_menu(state.calendar.order));
            if let Some(index) = menu.items.iter().position(|item| item.checked) {
                menu.focus = bangumi_view_logic::menu_layout::MenuFocus::Top(index);
                menu.focus_visible = true;
            }
            state.menu = Some(menu);
            vec![Effect::Notify]
        }
        Action::OpenMoreMenu(x, y, folded) => {
            // Keep appearance choices together above navigation (Argus `layout.rs`).
            state.share_menu_open = false;
            let mut items = if folded {
                folded_page_controls(state)
            } else {
                Vec::new()
            };
            if state.page == Page::Progress {
                items.push(progress_order_menu(state));
            }
            if !items.is_empty() {
                items.push(MenuItem::separator());
            }
            let on_side = state.prefs.nav_on_side();
            items.push(MenuItem::parent(
                bangumi_core::tr!("shell.nav.positionMenu"),
                vec![
                    MenuItem::check(
                        bangumi_core::tr!("shell.nav.sideLabel"),
                        Action::SetNavSide,
                        on_side,
                    ),
                    MenuItem::check(
                        bangumi_core::tr!("shell.nav.topLabel"),
                        Action::SetNavTop,
                        !on_side,
                    ),
                ],
            ));
            // The cover-shape choice sits directly below the navigation
            // position and reuses the settings page's own action
            // (`Action::CoverShape`) and labels — the pref it writes is read
            // every frame by the card metrics, so the covers redraw at once.
            let portrait = state.prefs.cover_shape_portrait();
            items.push(MenuItem::parent(
                bangumi_core::tr!("settings.appearance.coverShape"),
                vec![
                    MenuItem::check(
                        bangumi_core::tr!("settings.appearance.coverSquare"),
                        Action::CoverShape(COVER_SHAPE_SQUARE),
                        !portrait,
                    ),
                    MenuItem::check(
                        bangumi_core::tr!("settings.appearance.coverPortrait"),
                        Action::CoverShape(COVER_SHAPE_PORTRAIT),
                        portrait,
                    ),
                ],
            ));
            // The menu system's separator row (MenuItem::separator →
            // SEPARATOR 9, `widgets/menus.rs`, tidied by `PopupMenu::open`)
            // between the appearance group (position + cover shape) and the
            // page entries; Argus's More menu opens its own trailing group
            // with a separator the same way (`layout.rs:1463`).
            items.push(MenuItem::separator());
            // The top tab strip carries only the four main pages now:
            // 用户/设置/关于 moved here (they also stay in the side rail's
            // bottom group — both entries reach them in either navigation
            // mode). The action is the same `Navigate` a tab press sends, so
            // the nav-history step, page slide and Back behaviour match. In
            // top mode these three pages are temporary tabs
            // (`nav_history`'s temp tab, same as 章节/详情).
            for page in Page::BOTTOM {
                items.push(MenuItem::item(page.title(), Action::Navigate(page)));
            }
            // The menu hangs from its button's bottom-right corner (the
            // render side measured that corner into `x, y`), clamped and
            // flipped like any menu at an anchor (Argus `open_anchored`
            // `Side::Below`, `layout.rs:1423-1445`).
            state.menu = Some(PopupMenu::open((x, y), None, items));
            vec![Effect::Notify]
        }
        Action::OpenCopyMenu(x, y, menu) => {
            // The right-click copy menu of a text cluster:
            // entries name what they copy ("复制{what}", Argus's copy-item
            // family) and an empty value renders disabled rather than
            // vanishing (Argus `list_copy.rs::add_column`'s `nothing`).
            state.share_menu_open = false;
            let mut items: Vec<MenuItem> = Vec::new();
            let add = |items: &mut Vec<MenuItem>, row: &crate::actions::CopyRow| {
                let mut item = MenuItem::item(
                    bangumi_core::tr!("actions.menu.copyNamed", what = row.label.clone()),
                    Action::CopyText(row.text.clone(), row.label.clone()),
                );
                item.disabled = row.text.is_empty();
                items.push(item);
            };
            if let Some(all) = &menu.all {
                add(&mut items, all);
                if !menu.rows.is_empty() {
                    items.push(MenuItem::separator());
                }
            }
            for row in &menu.rows {
                add(&mut items, row);
            }
            state.menu = Some(PopupMenu::open((x, y), None, items));
            vec![Effect::Notify]
        }
        Action::CopyText(text, what) => {
            // The clipboard path is the share menu's own (Effect::Copy →
            // `Window` clipboard); Argus confirms every copy the same way
            // ("已复制{what}。", `actions.json::copied`).
            if text.is_empty() {
                return vec![];
            }
            vec![
                Effect::Copy(text),
                Effect::Toast(
                    bangumi_core::tr!("actions.copied", what = what),
                    NotifyType::Message,
                ),
            ]
        }
        Action::CloseMenu => {
            state.menu = None;
            state.share_menu_open = false;
            vec![Effect::Notify]
        }
        Action::MenuClick(path) => menu_click(state, path),
        Action::MenuKey(key) => menu_key(state, key),
        Action::MenuHover(path) => {
            let Some(menu) = &mut state.menu else {
                return vec![];
            };
            menu.hover = path.clone();
            if let [index] = path.as_slice()
                && menu
                    .items
                    .get(*index)
                    .is_some_and(MenuItem::is_calendar_choice)
            {
                menu.focus = bangumi_view_logic::menu_layout::MenuFocus::Top(*index);
                menu.focus_visible = true;
            } else if !path.is_empty() {
                menu.focus_visible = false;
            }
            // Only the menu's own top entries run the submenu timer: hovering
            // one opens its submenu — or gives way to it from another item's —
            // after the hover delay. Leaving an entry schedules nothing, so
            // the parent row, the gap beside the submenu and the submenu
            // itself all read as one hover region and a normal-speed move can
            // never lose the open submenu (Argus `menus.rs:926-955`).
            if matches!(path.as_slice(), [_]) {
                menu.hover_epoch = menu.hover_epoch.wrapping_add(1);
                return vec![Effect::After(
                    bangumi_view_logic::menu_layout::SUBMENU_DELAY,
                    Action::MenuHoverOpen(path, menu.hover_epoch),
                )];
            }
            vec![]
        }
        Action::MenuHoverOpen(path, epoch) => {
            let Some(menu) = &mut state.menu else {
                return vec![];
            };
            // Only the latest schedule still counts: anything queued before
            // the last top-entry hover or surface enter is stale.
            if menu.hover_epoch != epoch {
                return vec![];
            }
            match path.as_slice() {
                // A submenu opens on an entry that can own one; on any other
                // entry the open submenu goes (Argus `menus.rs:942-947`).
                [owner]
                    if menu
                        .items
                        .get(*owner)
                        .is_some_and(|item| !item.disabled && !item.children.is_empty()) =>
                {
                    if menu.sub.as_ref().map(|sub| sub.owner) != Some(*owner) {
                        menu.sub = Some(crate::state::OpenSubmenu {
                            owner: *owner,
                            opened: std::time::Instant::now(),
                            origin: None,
                            on_left: false,
                        });
                    }
                }
                _ => menu.sub = None,
            }
            vec![Effect::Notify]
        }
        Action::MenuHoverInterrupt => {
            // Entering any menu surface supersedes the pending timer (Argus
            // `menus.rs:1392-1394`): the submenu keeps its place while the
            // pointer travels over rows, padding or the gap beside it.
            if let Some(menu) = &mut state.menu {
                menu.hover_epoch = menu.hover_epoch.wrapping_add(1);
            }
            vec![]
        }
        Action::OpenSelectMenu(kind, press_y) => {
            // The trigger toggles its own list (Argus `widgets.rs:1427-1431`).
            if state.select.is_some() {
                return close_select(state);
            }
            state.menu = None;
            state.share_menu_open = false;
            let (options, selected) = select_options(state, kind);
            let active = selected.unwrap_or(0);
            state.select = Some(OpenSelect {
                kind,
                options,
                selected,
                active,
                press_y,
                opened: std::time::Instant::now(),
            });
            vec![Effect::Notify]
        }
        Action::SelectKey(key) => {
            let Some(open) = &mut state.select else {
                return vec![];
            };
            let last = open.options.len().saturating_sub(1);
            match key {
                // The keys of an open list, as a combo box's own (Argus
                // `widgets.rs:1557-1582`).
                "up" => open.active = open.active.saturating_sub(1),
                "down" => open.active = (open.active + 1).min(last),
                "home" => open.active = 0,
                "end" => open.active = last,
                "enter" | "space" => return pick_select(state, None),
                "escape" | "tab" => return close_select(state),
                _ => return vec![],
            }
            vec![Effect::Notify]
        }
        Action::SelectPick(index) => pick_select(state, Some(index)),
        Action::SelectHover(index) => {
            // The active row follows the pointer (Argus `widgets.rs:1718-1727`).
            let Some(open) = &mut state.select else {
                return vec![];
            };
            if open.active != index {
                open.active = index;
                return vec![Effect::Notify];
            }
            vec![]
        }
        Action::CloseSelect => close_select(state),
        Action::DismissToast(id) => {
            state.dismiss_toast(id);
            vec![Effect::Notify]
        }

        Action::NetworkStatus(offline) => {
            // Ignore repeated network samples and update the indicator without a toast.
            if state.offline == offline {
                vec![]
            } else {
                state.offline = offline;
                vec![Effect::Notify]
            }
        }
        Action::Tick => {
            // Only repaint when something actually changed: a periodic notify
            // would fight hover states and animations every 250 ms. The login
            // wait's timeout reports through the same clock.
            let mut effects = if state.tick_toasts() {
                vec![Effect::Notify]
            } else {
                vec![]
            };
            if state.login.tick(bangumi_app::service::now_seconds()) {
                effects.push(Effect::Notify);
            }
            effects
        }
    }
}

// -- popup geometry ---------------------------------------------------------

/// Presses above this height leave no room for the ~250 px episode panel
/// above the tile; the flyout flips below the button instead.
const EP_FLIP_BELOW_Y: f32 = 310.;

/// Whether the episode flyout flips below its tile: a press higher than
/// [`EP_FLIP_BELOW_Y`] (window content coordinates) leaves no room for the
/// panel above the button.
fn episode_flip_down(press_y: f32) -> bool {
    press_y < EP_FLIP_BELOW_Y
}

/// The screenshot workflow's deferred panel (`--modal ep:N`, `app.rs`):
/// the episode data has not landed at startup, so the request parks on
/// [`crate::state::EpisodeState::pending_panel`] and opens at the first
/// tile rebuild that carries its tile ([`episode_tiles_refresh`]'s tail —
/// the cache-first hydrate and every job arrival pass through it). `N` is
/// the tile's label (sort), the number the grid draws on it. Returns
/// whether a panel opened; a request whose tile is not in the model yet
/// stays parked for the next rebuild.
pub fn open_episode_panel_preset(state: &mut App) -> bool {
    let Some(sort) = state.episode.pending_panel else {
        return false;
    };
    let Some(ep) = episode_groups(state)
        .iter()
        .flat_map(|(_, eps)| eps)
        .find(|e| (e.sort - sort).abs() < 0.25)
        .cloned()
    else {
        return false;
    };
    state.episode.pending_panel = None;
    state.menu = None;
    state.set_modal(ModalKind::EpisodePop(crate::state::EpisodePop {
        ep,
        // A pose at rest: above its tile, the ordinary case a press at the
        // tile's centre produces.
        flip_down: false,
        loading: false,
    }));
    true
}

// -- menu interaction -------------------------------------------------------

/// Reflow invalidates menu anchors. Drop the outgoing list as well so
/// its closing animation cannot reappear beside a newly positioned trigger.
pub fn update_viewport(state: &mut App, size: (f32, f32)) -> bool {
    if state.window_size == size {
        return false;
    }
    state.window_size = size;
    state.menu = None;
    state.select = None;
    state.select_leaving = None;
    state.share_menu_open = false;
    true
}

fn folded_page_controls(state: &App) -> Vec<MenuItem> {
    use crate::actions::SelectKind;
    let (title, kind) = match state.page {
        Page::Calendar => return calendar_order_menu(state.calendar.order),
        Page::Progress => (
            bangumi_core::tr!("actions.menu.category"),
            SelectKind::ProgressFilter,
        ),
        Page::Collection => (
            bangumi_core::tr!("actions.menu.type"),
            SelectKind::SubjectType,
        ),
        Page::Search => (
            bangumi_core::tr!("actions.menu.category"),
            SelectKind::SearchCategory,
        ),
        _ => return vec![],
    };
    let (choices, selected) = select_options(state, kind);
    let children = choices
        .into_iter()
        .enumerate()
        .map(|(i, (label, action))| MenuItem {
            checked: Some(i) == selected,
            ..MenuItem::item(label, action)
        })
        .collect();
    vec![MenuItem::parent(title, children)]
}

fn progress_order_menu(state: &App) -> MenuItem {
    let (choices, selected) = select_options(state, crate::actions::SelectKind::ProgressOrder);
    let children = choices
        .into_iter()
        .enumerate()
        .map(|(i, (label, action))| MenuItem::check(label, action, Some(i) == selected))
        .collect();
    MenuItem::parent(bangumi_core::tr!("pages.progress.order.label"), children)
}

fn calendar_order_menu(selected: CalendarOrder) -> Vec<MenuItem> {
    let choice = |order: CalendarOrder| MenuItem {
        checked: order == selected,
        ..MenuItem::item(order.title(), Action::CalendarOrder(order))
    };
    let mut items = vec![MenuItem::heading(bangumi_core::tr!(
        "pages.calendar.order.group"
    ))];
    items.extend(CalendarOrder::GROUPS.map(choice));
    items.push(MenuItem::separator());
    items.push(MenuItem::heading(bangumi_core::tr!(
        "pages.calendar.order.sort"
    )));
    items.extend(CalendarOrder::SORTS.map(choice));
    items
}

/// The options and current choice of a drop-down (Argus `widgets.rs:41-97`;
/// assembled here so the renderer only draws).
pub fn select_options(
    state: &App,
    kind: crate::actions::SelectKind,
) -> (Vec<(String, Action)>, Option<usize>) {
    use crate::actions::SelectKind;
    match kind {
        SelectKind::Language => {
            // Follow the system first, then the catalogs in order (Argus
            // `language_select`: `Language::System` chained with
            // `Locale::ALL`, each named in its own language).
            let system = bangumi_core::tr!("common.languageSystem");
            let zh_cn = bangumi_core::tr!("common.languageName.zhCN");
            let en_us = bangumi_core::tr!("common.languageName.enUS");
            let items = vec![
                (
                    system,
                    Action::SetLanguage(bangumi_view_logic::prefs::LANGUAGE_SYSTEM.to_string()),
                ),
                (zh_cn, Action::SetLanguage("zh-CN".to_string())),
                (en_us, Action::SetLanguage("en-US".to_string())),
            ];
            let selected = match state.settings.language.as_str() {
                "zh-CN" => 1,
                "en-US" => 2,
                _ => 0,
            };
            (items, Some(selected))
        }
        SelectKind::ProxyMode => {
            let items = vec![
                (
                    bangumi_core::tr!("settings.network.proxy.none"),
                    Action::ProxyMode("none"),
                ),
                (
                    bangumi_core::tr!("settings.network.proxy.system"),
                    Action::ProxyMode("system"),
                ),
                (
                    bangumi_core::tr!("settings.network.proxy.custom"),
                    Action::ProxyMode("custom"),
                ),
            ];
            let selected = match state.settings.proxy_mode.as_str() {
                "none" => 0,
                "system" => 1,
                _ => 2,
            };
            (items, Some(selected))
        }
        SelectKind::SubjectType => {
            let items = SubjectType::ALL
                .into_iter()
                .enumerate()
                .map(|(i, kind)| {
                    (
                        domain::label(domain::subject_type_key(kind)),
                        Action::CollectionType(i),
                    )
                })
                .collect();
            (items, Some(state.collection.kind_index.min(4)))
        }
        SelectKind::ProgressFilter => {
            let items = ProgressFilter::ALL
                .into_iter()
                .map(|filter| {
                    let key = match filter {
                        ProgressFilter::All => "pages.progress.filter.all",
                        ProgressFilter::Book => "pages.progress.filter.book",
                        ProgressFilter::Anime => "pages.progress.filter.anime",
                        ProgressFilter::Real => "pages.progress.filter.real",
                    };
                    (
                        bangumi_core::i18n::text(key),
                        Action::ProgressFilter(filter),
                    )
                })
                .collect();
            let selected = ProgressFilter::ALL
                .iter()
                .position(|filter| *filter == state.progress.filter);
            (items, selected)
        }
        SelectKind::ProgressOrder => {
            let items = vec![
                (
                    bangumi_core::tr!("pages.progress.order.airTime"),
                    Action::SetOrderByAirTime(true),
                ),
                (
                    bangumi_core::tr!("pages.progress.order.modified"),
                    Action::SetOrderByAirTime(false),
                ),
            ];
            (items, Some(usize::from(!state.settings.order_by_air_time)))
        }
        SelectKind::SearchCategory => {
            let items = SearchCategory::ALL
                .into_iter()
                .map(|c| (c.title(), Action::SearchCategory(c)))
                .collect();
            (items, Some(state.search.category.index()))
        }
        SelectKind::AirSites => {
            let items = state
                .episode
                .sites
                .iter()
                .map(|(title, url)| (title.clone(), Action::OpenAirSite(url.clone())))
                .collect::<Vec<_>>();
            let selected =
                (!items.is_empty()).then(|| state.episode.site_index.min(items.len() - 1));
            (items, selected)
        }
        SelectKind::GraphicsAdapter => {
            // 渲染 GPU (Argus `gpu_choices`, `settings/animation.rs:44-88`):
            // 自动 first, then every listed card (same-name cards numbered
            // `#n`), and last a saved card the listing lacks, marked
            // unavailable — its choice is kept (Argus keeps it through
            // software rendering and hot-plug alike).
            use bangumi_view_logic::graphics::{
                GraphicsAdapter, adapter_ordinals, clip_adapter_name,
            };
            let ordinals = adapter_ordinals(&state.graphics_adapters);
            let mut items: Vec<(String, Action)> =
                Vec::with_capacity(state.graphics_adapters.len() + 2);
            items.push((
                bangumi_core::tr!("settings.motion.gpu.auto"),
                Action::SetGraphicsAdapter(GraphicsAdapter::Auto),
            ));
            for (adapter, ordinal) in state.graphics_adapters.iter().zip(ordinals) {
                let short = clip_adapter_name(&adapter.name);
                let label = match ordinal {
                    Some(index) => bangumi_core::tr!(
                        "settings.motion.gpu.numbered",
                        name = short,
                        index = index
                    ),
                    None => short,
                };
                items.push((
                    label,
                    Action::SetGraphicsAdapter(GraphicsAdapter::Adapter(adapter.clone())),
                ));
            }
            let selected = match &state.settings.graphics_adapter {
                GraphicsAdapter::Auto => Some(0),
                GraphicsAdapter::Adapter(saved) => match saved.select(&state.graphics_adapters) {
                    Some(index) => Some(index + 1),
                    None => {
                        let fallback = if saved.name.is_empty() {
                            format!("0x{:04X}:0x{:04X}", saved.vendor_id, saved.device_id)
                        } else {
                            clip_adapter_name(&saved.name)
                        };
                        items.push((
                            bangumi_core::tr!("settings.motion.gpu.unavailable", name = fallback),
                            Action::SetGraphicsAdapter(GraphicsAdapter::Adapter(saved.clone())),
                        ));
                        Some(items.len() - 1)
                    }
                },
            };
            (items, selected)
        }
    }
}

/// The open drop-down's list rolls up and the chosen option acts (Argus
/// `widgets.rs:1585-1619`).
fn pick_select(state: &mut App, index: Option<usize>) -> Vec<Effect> {
    let Some(open) = state.select.clone() else {
        return vec![];
    };
    let mut effects = close_select(state);
    let index = index.unwrap_or(open.active);
    // Selecting a broadcast site opens it even when already selected. The same selection in
    // a settings control leaves the preference unchanged.
    let site_menu = open.kind == crate::actions::SelectKind::AirSites;
    if index < open.options.len() && (site_menu || Some(index) != open.selected) {
        if site_menu {
            state.episode.site_index = index;
        }
        let action = open.options[index].1.clone();
        effects.extend(reduce(state, action));
    }
    effects.push(Effect::Notify);
    effects
}

/// The list goes, still rolling up for 83 ms (Argus `widgets.rs:1621-1626`).
fn close_select(state: &mut App) -> Vec<Effect> {
    if let Some(open) = state.select.take() {
        state.select_leaving = Some((open, std::time::Instant::now()));
    }
    vec![Effect::Notify]
}

/// A menu entry was chosen: it runs what it stands for and the menu closes —
/// unless it is a `stay` entry, which flips its check where it is drawn and
/// leaves the menu open (Argus `menus.rs:189-214`).
fn menu_click(state: &mut App, path: Vec<usize>) -> Vec<Effect> {
    let Some(menu) = &mut state.menu else {
        return vec![];
    };
    let Some(item) = menu.entry_at(&path).cloned() else {
        return vec![];
    };
    if item.separator || item.disabled {
        return vec![];
    }
    if item.stay {
        if let Some(entry) = menu.entry_at_mut(&path) {
            // Treat siblings as radio options. Selecting the active row again
            // must leave it checked.
            entry.checked = true;
        }
        // …and the check leaves the entry's `stay` siblings.
        let index = path[path.len() - 1];
        let siblings: &mut [MenuItem] = match path.split_first() {
            Some((_, [])) => menu.items.as_mut_slice(),
            Some((owner, _)) => match menu.items.get_mut(*owner) {
                Some(owner) => owner.children.as_mut_slice(),
                None => &mut [],
            },
            None => &mut [],
        };
        for (sibling, other) in siblings.iter_mut().enumerate() {
            if sibling != index && other.stay {
                other.checked = false;
            }
        }
        // An owner showing a count of its checked entries counts again
        // (Argus `menus.rs:195-210`).
        if path.len() == 2
            && let Some(owner) = menu.items.get_mut(path[0])
            && owner.detail.is_some()
        {
            let entries = owner.children.iter().filter(|item| !item.separator);
            let checked = entries.clone().filter(|item| item.checked).count();
            owner.detail = Some(format!("{checked}/{}", entries.count()));
        }
        return match item.action {
            Some(action) => reduce(state, action),
            None => vec![Effect::Notify],
        };
    }
    // A submenu owner opens its submenu instead of closing the menu (Argus
    // `menus.rs:957-980` `menu_activate`).
    if path.len() == 1 && !item.children.is_empty() {
        let owner = path[0];
        let Some(menu) = state.menu.as_mut() else {
            return vec![];
        };
        if menu.sub.as_ref().map(|sub| sub.owner) != Some(owner) {
            menu.sub = Some(crate::state::OpenSubmenu {
                owner,
                opened: std::time::Instant::now(),
                origin: None,
                on_left: false,
            });
        }
        // The keyboard moves in on the first entry that can take it.
        let entries = menu_entries(&item.children);
        let first = bangumi_view_logic::menu_layout::enabled(&entries)
            .first()
            .copied();
        menu.focus = first
            .map(bangumi_view_logic::menu_layout::MenuFocus::Sub)
            .unwrap_or(bangumi_view_logic::menu_layout::MenuFocus::Tab);
        menu.focus_visible = true;
        return vec![Effect::Notify];
    }
    state.menu = None;
    state.share_menu_open = false;
    match item.action {
        Some(action) => reduce(state, action),
        None => vec![Effect::Notify],
    }
}

/// A key press in the open menu (Argus `menus.rs:1000-1084`): the arrows move
/// over the entries that can take them, Enter/Space fire the focused one,
/// Right opens its submenu, Left backs out of one, and Escape closes the
/// submenu first and the menu after. Home/End land on the level's ends (the
/// acceptance table lists them for menus as for drop-downs).
fn menu_key(state: &mut App, key: &str) -> Vec<Effect> {
    use bangumi_view_logic::menu_layout::{self, MenuFocus, Step};
    let mut click = None;
    let effects = {
        let Some(menu) = &mut state.menu else {
            return vec![];
        };
        let in_sub = menu.in_sub();
        // Inside the open submenu or on its owner, left and right follow the
        // side it was placed on (Argus `menus.rs:1011-1021`).
        let placed = menu.sub.as_ref().and_then(|sub| {
            (in_sub || menu.focus == MenuFocus::Top(sub.owner)).then_some(sub.on_left)
        });
        let key = match placed {
            Some(on_left) => menu_layout::submenu_key(key, on_left),
            None => key,
        };
        // Tab takes the keyboard into the open submenu (MenuFocus::Sub).
        if key == "tab" && !in_sub && menu.sub.is_some() {
            let entries = menu.focus_entries();
            let owner = menu.sub.as_ref().map(|sub| sub.owner);
            let entries = match owner {
                Some(owner) => menu
                    .items
                    .get(owner)
                    .map(|item| menu_entries(&item.children))
                    .unwrap_or_default(),
                None => entries,
            };
            if let Some(first) = menu_layout::enabled(&entries).first().copied() {
                menu.focus = MenuFocus::Sub(first);
                menu.focus_visible = true;
                return vec![Effect::Notify];
            }
            return vec![];
        }
        // Movement within the level the keyboard sits in.
        if let Some(index) = menu_layout::level_step(key, &menu.focus_entries(), menu.focus_index())
        {
            menu.hover.clear();
            menu.focus = if in_sub {
                MenuFocus::Sub(index)
            } else {
                MenuFocus::Top(index)
            };
            menu.focus_visible = true;
            return vec![Effect::Notify];
        }
        let focused = menu.focus_path();
        let has_children = focused
            .as_ref()
            .and_then(|path| menu.entry_at(path))
            .is_some_and(|item| !item.children.is_empty());
        match menu_layout::key_step(key, in_sub, has_children) {
            Step::Ignore | Step::Move(_) => vec![],
            Step::Back => {
                let owner = menu.sub.as_ref().map(|sub| sub.owner);
                menu.sub = None;
                if let Some(owner) = owner {
                    menu.focus = MenuFocus::Top(owner);
                }
                menu.focus_visible = true;
                vec![Effect::Notify]
            }
            Step::Close => {
                menu.focus_visible = true;
                state.menu = None;
                state.share_menu_open = false;
                vec![Effect::Notify]
            }
            Step::Open => {
                if let Some(path) = &focused
                    && let Some(owner) = path.first().copied()
                {
                    if menu.sub.as_ref().map(|sub| sub.owner) != Some(owner) {
                        menu.sub = Some(crate::state::OpenSubmenu {
                            owner,
                            opened: std::time::Instant::now(),
                            origin: None,
                            on_left: false,
                        });
                    }
                    // The keyboard moves in on the first entry that can take
                    // it (Argus `menus.rs:1035`).
                    let entries = menu
                        .items
                        .get(owner)
                        .map(|item| menu_entries(&item.children))
                        .unwrap_or_default();
                    let first = menu_layout::enabled(&entries).first().copied();
                    menu.focus = first.map(MenuFocus::Sub).unwrap_or(MenuFocus::Tab);
                    menu.focus_visible = true;
                    return vec![Effect::Notify];
                }
                vec![]
            }
            Step::Activate => {
                if has_children {
                    // Enter on an owner opens its submenu (as Right does).
                    if let Some(path) = &focused
                        && let Some(owner) = path.first().copied()
                    {
                        menu.sub = Some(crate::state::OpenSubmenu {
                            owner,
                            opened: std::time::Instant::now(),
                            origin: None,
                            on_left: false,
                        });
                        let entries = menu
                            .items
                            .get(owner)
                            .map(|item| menu_entries(&item.children))
                            .unwrap_or_default();
                        let first = menu_layout::enabled(&entries).first().copied();
                        menu.focus = first.map(MenuFocus::Sub).unwrap_or(MenuFocus::Tab);
                        menu.focus_visible = true;
                        return vec![Effect::Notify];
                    }
                    vec![]
                } else {
                    click = focused;
                    vec![Effect::Notify]
                }
            }
        }
    };
    match click {
        Some(path) => menu_click(state, path),
        None => effects,
    }
}

/// Share the canonical ID once resolved, otherwise use the requested ID.
fn share_subject_id(state: &App) -> i64 {
    if state.episode.canonical_id > 0 {
        state.episode.canonical_id
    } else {
        state.episode.subject_id
    }
}

/// Save the last accessible page before clearing history. Guest access restores it, while
/// successful login opens progress.
fn show_login_guide(state: &mut App) -> Vec<Effect> {
    // The page behind the guide is its entry source, taken from the
    // navigation entry (the subject pages keep their subject). Re-entry
    // while the guide is up keeps the source first recorded: the guide's
    // own page is never a source.
    if state.page != Page::Login {
        state.login_guide_origin = state.nav.current_shown();
    }
    state.nav.clear(Page::Login);
    state.page = Page::Login;
    // Session expiry overrides the welcome image after this step.
    state.login_guide_image = GuideImage::Welcome;
    state.menu = None;
    state.select = None;
    state.select_leaving = None;
    if !state.settings.login_guide_seen {
        state.settings.login_guide_seen = true;
        state.service.read(|s| s.save_settings(&state.settings));
    }
    vec![Effect::Notify]
}

fn navigate(state: &mut App, page: Page) -> Vec<Effect> {
    if page == Page::Detail
        && (state.subject_blocked(state.episode.subject_id)
            || (state.episode.subject.is_none() && !state.episode.loading))
    {
        return vec![];
    }
    // Intercept guest access before recording a private destination. Guest access can then
    // return to the page the user left.
    if !state.is_login() && matches!(page, Page::Progress | Page::Collection | Page::User) {
        return show_login_guide(state);
    }
    let subject = match page {
        Page::Episode | Page::Detail => state.episode.subject_id,
        _ => 0,
    };
    state.nav.enter(page, subject);
    let entry = state.nav.current();
    goto(state, entry, false)
}

/// Restore the instance named by `entry`. The caller owns the history operation and this
/// step hydrates the visible page.
fn goto(state: &mut App, entry: NavEntry, restored: bool) -> Vec<Effect> {
    // A drop-down open goes with its page: an option picked from it would
    // make a choice out of view (Argus `widgets.rs:92-96` `drop_select`).
    state.select = None;
    state.select_leaving = None;
    state.page = entry.page;
    match entry.page {
        // Check the gate again when restoring history because the session may have ended.
        Page::Collection | Page::User if !state.is_login() => show_login_guide(state),
        Page::Progress => {
            hydrate::progress(state);
            // Reuse the initial load on revisits and check guest access on both Back and
            // Forward.
            if state
                .pulled
                .opens_with_pull(first_open::Pull::Progress, restored)
            {
                refresh_progress(state)
            } else if state.is_login() {
                vec![Effect::Notify]
            } else {
                show_login_guide(state)
            }
        }
        Page::Collection => {
            let kind = SubjectType::ALL[state.collection.kind_index.min(4)];
            hydrate::collection(state, kind);
            // A re-entry before the pull landed rides it instead of racing a
            // second job (refresh re-entrancy guard).
            if state
                .pulled
                .opens_with_pull(first_open::Pull::Collection(kind), restored)
                && !state.collection.loading
            {
                state.collection.loading = true;
                vec![Effect::Run(Job::LoadCollections(kind)), Effect::Notify]
            } else {
                vec![Effect::Notify]
            }
        }
        Page::Calendar => {
            hydrate::calendar(state);
            if state
                .pulled
                .opens_with_pull(first_open::Pull::Calendar, restored)
                && !state.calendar.loading
            {
                state.calendar.loading = true;
                vec![Effect::Run(Job::LoadCalendar), Effect::Notify]
            } else {
                vec![Effect::Notify]
            }
        }
        Page::Episode | Page::Detail => subject_page(state, entry, restored),
        // Settings polls the AI access status and lists the rendering GPU
        // adapters on every arrival (Argus `poll_settings`,
        // `pages/settings/mod.rs:55-63`). Every navigation — the nav rail's
        // `Navigate`, back/forward, the `OpenSettings` shortcut — lands
        // here, so the list never depends on one particular entry point.
        Page::Settings => {
            let mut effects = vec![Effect::Run(Job::ListGraphicsAdapters), Effect::Notify];
            if state.settings.mcp_enabled && state.settings.mcp_log {
                effects.push(Effect::Run(Job::McpAccess));
            }
            effects
        }
        _ => vec![Effect::Notify],
    }
}

/// Episode and detail pages share one subject record. Paint the cache first. Fresh visits
/// refresh in the background, while history navigation fetches only on a miss.
fn subject_page(state: &mut App, entry: NavEntry, restored: bool) -> Vec<Effect> {
    let id = entry.subject;
    if id <= 0 {
        return vec![Effect::Notify];
    }
    if state.episode.subject_id != id {
        // Another subject's instance: the record left behind goes with it.
        state.episode = Default::default();
        state.episode.subject_id = id;
    }
    hydrate::subject(state, id);
    let have = state.episode.subject.is_some();
    let fetch = match entry.page {
        // The detail page reuses the subject loaded for episodes.
        Page::Detail => !have,
        _ => !restored || !have,
    };
    // The streaming sites are their own local-first stream — a page entry
    // onto an instance that has none yet starts it at once (no waiting for
    // the record's network load below); a re-entry keeps the list standing.
    let mut effects = if state.episode.sites.is_empty() {
        air_sites_refresh(state)
    } else {
        vec![]
    };
    // Deduplicate repeated startup navigation per subject. Details and status load
    // concurrently, but editing always needs a valid subject.
    let detail_in_flight = state.episode.loading && state.episode.subject_id == id;
    let status_in_flight = state.episode.status_loading && state.episode.subject_id == id;
    if fetch {
        if !detail_in_flight {
            state.episode.loading = true;
            effects.push(Effect::Run(Job::LoadSubject(id)));
        }
        if !status_in_flight {
            // Guests skip the status request and enter the guide on attempted edits.
            state.episode.status_loading = state.is_login();
            effects.push(Effect::Run(Job::LoadSubjectStatus(id)));
        }
    }
    effects.push(Effect::Notify);
    effects
}

/// Load the local dataset and season cache first, selecting the first site. Resolve
/// Bilibili season IDs in a separate job so links display without waiting for the network.
fn air_sites_refresh(state: &mut App) -> Vec<Effect> {
    let id = state.episode.subject_id;
    state.episode.site_index = 0;
    if id <= 0 || !state.settings.use_bangumi_data_air_sites {
        state.episode.sites = Vec::new();
        return vec![Effect::Notify];
    }
    // First-frame paint (首帧即显): the local half comes from the service's
    // memoized dataset — memory-only, the hydrate rule — so the row shows
    // with the page's own first frame instead of landing a job later. The
    // warm probe answers `None` only before the memo's first parse (the
    // startup warm-up `prime_dataset_cache` usually gets there first): the
    // background job below then loads, paints and warms the memo for every
    // later entry.
    if let Some(sites) = state.service.read(|s| s.air_sites_local_warm(id)) {
        state.episode.sites = sites;
        // The season-id lookup is the only network step left (the increment
        // re-resolves the same list with the app-scheme URLs filled in).
        let mut effects = vec![Effect::Notify];
        if state.settings.use_bili_app {
            effects.push(Effect::Run(Job::AirSiteSeasons(id)));
        }
        return effects;
    }
    vec![Effect::Run(Job::AirSitesLocal(id)), Effect::Notify]
}

fn refresh(state: &mut App) -> Vec<Effect> {
    // Ignore refresh while the target is loading to prevent out-of-order results.
    let busy = match state.page {
        Page::Progress => state.progress.loading,
        Page::Collection => state.collection.loading,
        Page::Calendar => state.calendar.loading,
        // Both halves count: a repeat press while the status request alone
        // is still out must not start a second pair.
        Page::Episode | Page::Detail => state.episode.loading || state.episode.status_loading,
        // A search tab can hold a stale `loading` from a superseded query;
        // only the same query still in flight counts as busy.
        Page::Search => {
            state.search.page().loading && state.search.page().last_query == state.search.text
        }
        _ => false,
    };
    if busy {
        return vec![Effect::Notify];
    }
    let effects = match state.page {
        Page::Progress => refresh_progress(state),
        Page::Collection => {
            let kind = SubjectType::ALL[state.collection.kind_index.min(4)];
            state.collection.loading = true;
            vec![Effect::Run(Job::LoadCollections(kind))]
        }
        Page::Calendar => {
            state.calendar.loading = true;
            vec![Effect::Run(Job::LoadCalendar)]
        }
        Page::Search => {
            let text = state.search.text.clone();
            if text.trim().is_empty() {
                vec![]
            } else {
                state.search.reset_page();
                vec![Effect::Run(Job::LoadSearch(text, state.search.category, 0))]
            }
        }
        Page::Episode | Page::Detail => {
            let id = state.episode.subject_id;
            if id <= 0 {
                vec![]
            } else {
                // The manual refresh is the one load that ignores the
                // repeat-open TTL (短时间重复打开才跳过请求): drop the fetch
                // stamps first, so both halves go out fresh.
                state.service.read(|s| s.expire_detail_fetches(id));
                state.episode.loading = true;
                state.episode.status_loading = state.is_login();
                vec![
                    Effect::Run(Job::LoadSubject(id)),
                    Effect::Run(Job::LoadSubjectStatus(id)),
                ]
            }
        }
        _ => vec![],
    };
    // Only a manual refresh shows a completion toast.
    if effects
        .iter()
        .any(|effect| matches!(effect, Effect::Run(_)))
    {
        state.manual_refresh = true;
    }
    effects
}

fn refresh_progress(state: &mut App) -> Vec<Effect> {
    if !state.is_login() {
        return show_login_guide(state);
    }
    // One load in flight (repeated triggers merge into one load): the first-open pull,
    // the session restore and the refresh button all ride the same load.
    if state.progress.loading {
        return vec![Effect::Notify];
    }
    state.progress.requested = true;
    state.progress.loading = true;
    state.progress.air_time_pending = false;
    state.progress.edits_during_load.clear();
    vec![Effect::Run(Job::RefreshProgress), Effect::Notify]
}

/// A dataset or preference change only affects the derived clock labels.
/// Defer until a pending server snapshot has replaced the previous cards.
fn recompute_progress_air_time(state: &mut App) -> Vec<Effect> {
    state.progress.air_time_pending = state.progress.loading;
    if state.progress.loading || state.progress.items.is_empty() || !state.is_login() {
        return Vec::new();
    }
    state.progress.air_time_revision = state.progress.air_time_revision.wrapping_add(1);
    vec![Effect::Run(Job::ProgressAirTimes(
        state.progress.air_time_revision,
    ))]
}

pub use bangumi_view_logic::watch::collect_episode_for_sort;

/// Groups for the episode page header/grid.
pub fn episode_groups(
    state: &App,
) -> Vec<(EpisodeType, Vec<bangumi_view_logic::watch::EpisodeForSort>)> {
    let Some(subject) = &state.episode.subject else {
        return vec![];
    };
    let eps = collect_episode_for_sort(subject, &state.episode.progress);
    group_episodes(&eps)
}

/// Rebuilds the derived episode tile model after the episode data changed
/// (a subject or progress landing, an episode status update): the tile grid
/// draws this model every frame and never re-derives it (先 reduce 后绘制).
/// Every arrival path passes through here, so the screenshot preset's
/// parked panel ([`open_episode_panel_preset`]) opens at the first rebuild
/// that carries its tile.
pub fn episode_tiles_refresh(state: &mut App) {
    let (tiles, ep_pink) = match state.episode.subject.as_ref() {
        Some(subject) => {
            let eps = collect_episode_for_sort(subject, &state.episode.progress);
            let tiles = bangumi_view_logic::episode::tile_groups(&eps)
                .into_iter()
                .map(|(ty, tiles)| (ty, tiles.into_iter().map(std::rc::Rc::new).collect()))
                .collect();
            // The counter rows' EpColor half rides the same episode set
            // (derived here, never per frame).
            let ep_pink = bangumi_view_logic::watch::ep_pink(Some(&eps));
            (tiles, ep_pink)
        }
        None => (Vec::new(), false),
    };
    state.episode.tiles = tiles;
    state.episode.ep_pink = ep_pink;
    open_episode_panel_preset(state);
}

/// Seed chapter and volume counters from the saved entry so unchanged updates can be
/// skipped.
pub fn seed_book_counters(state: &mut App, subject_id: i64) {
    if let Some(entry) = state.episode.collection_status.as_ref() {
        state.episode.book_chap = entry.ep_status;
        state.episode.book_vol = entry.vol_status;
        state
            .book_saved
            .insert(subject_id, (entry.ep_status, entry.vol_status));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episode_panel_flips_below_only_near_the_top() {
        assert!(episode_flip_down(EP_FLIP_BELOW_Y - 1.));
        assert!(!episode_flip_down(EP_FLIP_BELOW_Y));
        assert!(!episode_flip_down(600.));
    }

    /// Menu placement and measurement live in `bangumi_view_logic::menu_layout`
    /// with their tests; this one covers the reducer's own tidying of a menu
    /// model (separator rows only between entries).
    #[test]
    fn menu_items_tidy_their_separators() {
        let items = vec![
            MenuItem::separator(),
            MenuItem::item("a", Action::Refresh),
            MenuItem::separator(),
            MenuItem::separator(),
            MenuItem::item("b", Action::Refresh),
            MenuItem::separator(),
        ];
        let tidied = crate::state::tidy_menu(items);
        let labels: Vec<&str> = tidied.iter().map(|item| item.label.as_str()).collect();
        // The leading, doubled and trailing separators are gone; the one
        // between "a" and "b" stays.
        assert_eq!(labels, vec!["a", "", "b"]);
    }
}
