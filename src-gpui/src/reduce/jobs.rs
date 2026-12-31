//! Background jobs and their results: the shell-facing work units
//! (`run_job`) and how their outcomes fold back into the state.

use super::*;
use bangumi_app::assemble::assemble_cached;
use bangumi_view_logic::domain;
use bangumi_view_logic::first_open::Pull;

/// Card labels are display hints. Only a valid detail record enables editing.
pub(super) fn subject_name_kind(state: &App, subject_id: i64) -> (String, SubjectType) {
    if let Some(w) = state
        .progress
        .items
        .iter()
        .find(|i| i.subject_id == subject_id)
    {
        return (w.display_name(), w.kind);
    }
    if let Some(s) = &state.episode.subject
        && s.base.id == subject_id
    {
        return (s.base.display_name(), s.base.subject_type());
    }
    for group in &state.collection.groups {
        if let Some(item) = group.items.iter().find(|i| i.subject_id == subject_id) {
            return (item.subject.display_name(), item.subject.subject_type());
        }
    }
    for group in &state.calendar.groups {
        if let Some(item) = group.items.iter().find(|i| i.base.id == subject_id) {
            return (item.base.display_name(), item.base.subject_type());
        }
    }
    (bangumi_core::tr!("domain.subject"), SubjectType::Anime)
}

// ---------------------------------------------------------------------------
// Background jobs (run on a worker thread)
// ---------------------------------------------------------------------------

pub fn run_job(service: &bangumi_app::BgmService, job: Job) -> JobResult {
    let result = match &job {
        Job::Session => service.me().map(JobResult::Session),
        Job::SyncCard(id) => Ok(JobResult::SyncedCard(*id, service.changed_card(*id))),
        Job::RefreshProgress => {
            let now = bangumi_app::service::now_seconds();
            service.refresh_progress_data(now).map(|list| {
                let order_by_air_time = service.load_settings().order_by_air_time;
                JobResult::Progress {
                    items: assemble_cached(service, &list, order_by_air_time),
                    order_by_air_time,
                }
            })
        }
        Job::ProgressAirTimes(revision) => {
            let times = service
                .cached_progress_cards(false)
                .into_iter()
                .map(|card| (card.subject_id, card.air_time))
                .collect();
            Ok(JobResult::ProgressAirTimes(*revision, times))
        }
        Job::LoadCollections(kind) => service.collections(*kind).map(|c| {
            JobResult::Collections(
                *kind,
                bangumi_view_logic::collection::display_groups(&mut c.groups.clone()),
            )
        }),
        Job::LoadCalendar => service.calendar().map(|mut groups| {
            let today = bangumi_view_logic::format::weekday_of_iso(&today_iso());
            // Fill the user's collection status for every subject (batched).
            let mut marks_loaded = false;
            if service.is_login() {
                let ids: Vec<i64> = groups
                    .iter()
                    .flat_map(|g| g.items.iter().map(|i| i.base.id))
                    .collect();
                if let Ok(map) = service.status_batch(&ids) {
                    marks_loaded = true;
                    for group in &mut groups {
                        for item in &mut group.items {
                            if let Some(status) = map.get(&item.base.id) {
                                item.status = status.status_type();
                            }
                        }
                    }
                } else {
                    let cache = service.cache.lock().unwrap();
                    let now = bangumi_app::service::now_seconds();
                    bangumi_view_logic::calendar::fill_status(&mut groups, |id| {
                        cache
                            .cached_status(id, now)
                            .and_then(|entry| entry.status.status_type())
                    });
                }
            }
            reorder_by_today(&mut groups, today);
            JobResult::Calendar {
                groups,
                live: service.calendar_used_live(),
                marks_loaded,
            }
        }),
        Job::LoadSubject(id) => {
            // Fetch the subject and episode progress. Collection status has a separate job,
            // and local site links can be displayed immediately.
            let subject = service.subject(*id);
            match subject {
                Ok(subject) => {
                    let progress = if service.is_login() {
                        service.progress(*id).unwrap_or_default()
                    } else {
                        Progress::default()
                    };
                    Ok(JobResult::Subject(*id, subject, progress))
                }
                Err(e) => Err(e),
            }
        }
        Job::LoadSubjectStatus(id) => {
            // Skip the status request for guests. The collection action can open the login
            // guide.
            let status = if service.is_login() {
                service.status(*id).ok()
            } else {
                None
            };
            Ok(JobResult::SubjectStatus(*id, status))
        }
        Job::AirSitesLocal(id) => {
            // Apply the site preference before reading the dataset and season cache.
            let sites = if service.load_settings().use_bangumi_data_air_sites {
                service.air_site_links_local(*id)
            } else {
                Vec::new()
            };
            Ok(JobResult::AirSites(*id, sites, false))
        }
        Job::AirSiteSeasons(id) => {
            // The increment: the same links with the missing bilibili
            // season ids fetched (`BiliSeasonIdMapper`, persisted in
            // `map.json`) so the app-scheme URLs fill in.
            let sites = if service.load_settings().use_bangumi_data_air_sites {
                service.air_site_links(*id)
            } else {
                Vec::new()
            };
            Ok(JobResult::AirSites(*id, sites, true))
        }
        Job::LoadSearch(text, category, offset) => {
            service
                .search(
                    text,
                    category.api_type(),
                    *offset,
                    bangumi_view_logic::search::PAGE_SIZE,
                )
                .map(|mut result| {
                    // Search results lack personal status. Fetch it in a batch, falling
                    // back to cached marks if the lookup fails.
                    if service.is_login() {
                        let ids: Vec<i64> =
                            result.results.iter().map(|item| item.base.id).collect();
                        if let Ok(map) = service.status_batch(&ids) {
                            bangumi_view_logic::search::fill_status(&mut result.results, |id| {
                                map.get(&id).and_then(|entry| entry.status_type())
                            });
                        }
                    }
                    JobResult::Search(text.clone(), *category, *offset, result)
                })
        }
        Job::SetEpStatus(ep_id, status) => service
            .set_ep_status(*ep_id, *status)
            .map(|_| JobResult::EpStatusDone(*ep_id, *status)),
        Job::SetEpStatusBatch(ep_id, ids) => service
            .set_ep_status_batch(*ep_id, ids)
            .map(|_| JobResult::EpBatchDone(ids.clone())),
        Job::UpdateCollection(id, status, comment, rating, privacy) => service
            .update_collection(*id, *status, comment, *rating, *privacy)
            .map(|_| JobResult::CollectionDone(*id, *status)),
        Job::UpdateBook(id, chap, vol) => service
            .update_book_progress(*id, *chap, *vol)
            .map(|_| JobResult::BookDone(*id, *chap, *vol)),
        Job::UpdateBangumiData(force) => {
            let repo = DataRepo::new(service.transport(), service.store().dir().to_path_buf());
            let mut config = service.load_data_config();
            let outcome = repo.update(&mut config, *force);
            service.save_data_config(&config);
            // Report the installed dataset version alongside any available update.
            let mut latest = None;
            let message = match outcome {
                UpdateOutcome::UpToDate => bangumi_core::tr!("actions.dataUpdate.upToDate"),
                UpdateOutcome::Updated(v) => {
                    bangumi_core::tr!("actions.dataUpdate.updated", version = v)
                }
                UpdateOutcome::CheckFailed => {
                    let hint = bangumi_core::tr!("actions.dataUpdate.forceHint");
                    bangumi_core::tr!("actions.dataUpdate.checkFailed", error = hint)
                }
                UpdateOutcome::DownloadFailed {
                    error,
                    latest: pending,
                } => {
                    latest = pending;
                    bangumi_core::tr!("actions.dataUpdate.downloadFailed", error = error)
                }
            };
            let version = bangumi_view_logic::data_version::DataVersion {
                version: config.version.clone(),
                has_data: service.dataset_present(),
                latest,
                // The 上次更新日期 row: the record this run left (a check
                // that found no update refreshes the date too — `data_repo`).
                last_update: config.last_update.clone(),
            };
            Ok(JobResult::BangumiData(message, version))
        }
        Job::AutoUpdateBangumiData => {
            // Check and download the dataset at the configured interval. Zero means every
            // startup.
            (|| {
                if service.is_demo() {
                    return Ok(JobResult::BangumiDataAutoSkipped);
                }
                let repo = DataRepo::new(service.transport(), service.store().dir().to_path_buf());
                let mut config = service.load_data_config();
                let settings = service.load_settings();
                config.auto_check = settings.bangumi_data_auto_update;
                config.auto_update = settings.bangumi_data_auto_update;
                config.check_interval = settings.bangumi_data_check_interval;
                let today =
                    bangumi_view_logic::format::format_js_date(bangumi_app::service::now_seconds());
                if !DataRepo::auto_check_due(&config, &today) {
                    return Ok(JobResult::BangumiDataAutoSkipped);
                }
                let outcome = repo.update(&mut config, false);
                service.save_data_config(&config);
                let mut latest = None;
                let message = match outcome {
                    UpdateOutcome::UpToDate => None,
                    UpdateOutcome::Updated(v) => {
                        Some(bangumi_core::tr!("actions.dataUpdate.updated", version = v))
                    }
                    // A background check stays quiet: nothing changed, and a
                    // network hiccup must not nag at every launch.
                    UpdateOutcome::CheckFailed => None,
                    UpdateOutcome::DownloadFailed {
                        error,
                        latest: pending,
                    } => {
                        latest = pending;
                        Some(bangumi_core::tr!(
                            "actions.dataUpdate.downloadFailed",
                            error = error
                        ))
                    }
                };
                let version = bangumi_view_logic::data_version::DataVersion {
                    version: config.version.clone(),
                    has_data: service.dataset_present(),
                    latest,
                    last_update: config.last_update.clone(),
                };
                Ok(JobResult::BangumiDataAuto(message, version))
            })()
        }
        Job::ClearCache => {
            service.clear_cache();
            Ok(JobResult::CacheCleared)
        }
        Job::LoginCode(code) => service
            .login_with_code(code, bangumi_app::service::now_seconds())
            .map(JobResult::LoggedIn),
        Job::Logout => {
            service.logout();
            Ok(JobResult::LoggedOut)
        }
        Job::RenewSession => {
            // Renew quietly. A failed refresh clears the session in ensure_token, and the
            // next unauthorized request opens the guide.
            let _ = service.ensure_token(bangumi_app::service::now_seconds());
            Ok(JobResult::SessionRenewed)
        }
        // The settings page's poll of the AI access status (Argus
        // `poll_settings`, `pages/settings/mod.rs`): the audit log's tail
        // read off-thread like the rest of the disk work here.
        Job::McpAccess => Ok(JobResult::McpAccess(service.store().last_mcp_activity())),
        // 渲染 GPU 列表 (设置-动画): the adapter listing is a platform query
        // taken off-thread (Argus lists on its background executor).
        Job::ListGraphicsAdapters => Ok(JobResult::GraphicsAdapters(
            crate::graphics::list_graphics_adapters(),
        )),
    };
    // Keep the error separate from the translated failure template.
    result.unwrap_or_else(|e| {
        let auth_expired = matches!(
            e,
            bangumi_core::error::CoreError::Unauthorized
                | bangumi_core::error::CoreError::StatusUnauthorized
        );
        let error = e.to_string();
        match &job {
            Job::LoginCode(_) => {
                JobResult::LoginFailed(bangumi_core::tr!("actions.login.failed", error = error))
            }
            Job::Logout => {
                JobResult::Failed(bangumi_core::tr!("actions.logout.failed", error = error))
            }
            // An expired session takes precedence over page-specific failures.
            _ if auth_expired => {
                JobResult::AuthExpired(bangumi_core::tr!("actions.failed", error = error))
            }
            Job::LoadCollections(kind) => JobResult::CollectionsFailed(*kind),
            Job::LoadSubject(id) => JobResult::SubjectFailed(
                *id,
                matches!(e, bangumi_core::CoreError::SubjectUnavailable),
            ),
            Job::UpdateCollection(id, ..)
                if matches!(e, bangumi_core::CoreError::SubjectUnavailable) =>
            {
                JobResult::CollectionUnavailable(*id)
            }
            // A search page's own failure keeps its identity so the right
            // tab can park its auto-load for a retry (`SearchPageState::fail`).
            Job::LoadSearch(text, category, offset) => JobResult::SearchFailed(
                text.clone(),
                *category,
                *offset,
                bangumi_core::tr!("actions.failed", error = error),
            ),
            _ => JobResult::Failed(bangumi_core::tr!("actions.failed", error = error)),
        }
    })
}

fn today_iso() -> String {
    let secs = bangumi_app::service::now_seconds();
    format::format_js_date(secs)
}

// ---------------------------------------------------------------------------
// Applying job results
// ---------------------------------------------------------------------------

/// Keep an open episode flyout in step with a finished save: the panel holds
/// a copy of the episode, so its status follows the job result and the
/// spinner goes away.
pub(super) fn sync_episode_panel(state: &mut App, ep_id: i64, status: EpStatusType) {
    if let ModalKind::EpisodePop(pop) = &mut state.modal
        && pop.ep.id == ep_id
    {
        pop.ep.ep_status = status;
        pop.loading = false;
    }
}

/// The completion feedback of a manual refresh: one toast when
/// the load the refresh button started lands. The cache-first loads a page
/// switch starts (and their background refreshes) stay quiet. Like the demo
/// schedule's fallback notice, the reducer applies the toast to the state
/// itself (`App::notify`) and reports the repaint.
fn refresh_ack(state: &mut App) -> Vec<Effect> {
    if state.manual_refresh {
        state.manual_refresh = false;
        state.notify(
            bangumi_core::tr!("actions.refresh.done"),
            NotifyType::Message,
        );
        vec![Effect::Notify]
    } else {
        vec![]
    }
}

/// A failure leaves nothing busy: shared by the plain failure landing and
/// the expired-session one (the failure carries no page identity, so the
/// flags clear blanket-wide).
fn land_failure_flags(state: &mut App) {
    state.loading = false;
    state.progress.loading = false;
    // Restore the card action even when a write fails.
    for item in &mut state.progress.items {
        item.is_updating = false;
    }
    // The book pushes die with the failure — including one queued
    // re-push: the counters stay local and the next press retries.
    state.book_pushing.clear();
    state.book_push_queued.clear();
    state.episode.updating = false;
    state.episode.loading = false;
    state.episode.status_loading = false;
    // A failed load must not leave its page claiming a load is still
    // running (the refresh re-entrancy guard would then lock the page
    // out of refreshing for good).
    state.collection.loading = false;
    state.calendar.loading = false;
    state.search.page_mut().loading = false;
    // The error toast is the refresh's completion feedback;
    // a second notice would say the same twice.
    state.manual_refresh = false;
    if matches!(&state.modal, ModalKind::CollectionEdit(edit) if edit.detail_pending || !edit.loaded)
    {
        state.set_modal(ModalKind::None);
    } else if let ModalKind::CollectionEdit(edit) = &mut state.modal {
        edit.saving = false;
    }
    // The flyout stays open on failure: only its spinner goes away.
    if let ModalKind::EpisodePop(pop) = &mut state.modal {
        pop.loading = false;
    }
}

/// Logout and expiry clear account data and refresh markers together. Keep public
/// subjects, schedules and search results available for guest access.
fn land_session_cleared(state: &mut App) {
    state.user = None;
    state.loading = false;
    state.login.finish();
    state
        .service
        .read(|s| bangumi_app::protocol::forget_pending_login(s.store().dir()));
    state.progress.items.clear();
    state.progress.edits_during_load.clear();
    state.progress.loading = false;
    state.progress.requested = false;
    state.progress.air_time_pending = false;
    state.progress.air_time_revision = state.progress.air_time_revision.wrapping_add(1);
    state.collection.groups.clear();
    state.collection.loading = false;
    state.collection.failed = false;
    state.unavailable_subjects.clear();
    state.episode.collection_status = None;
    state.episode.progress = Progress::default();
    super::episode_tiles_refresh(state);
    state.calendar.marks_loaded = false;
    for group in &mut state.calendar.groups {
        for item in &mut group.items {
            item.status = None;
        }
    }
    for page in &mut state.search.pages {
        for item in &mut page.items {
            item.status = None;
        }
    }
    state.pulled.clear();
}

/// Refresh version metadata after every run and rebuild dependent cards when the dataset
/// changes. Automatic checks can complete without a message.
fn land_data_version(
    state: &mut App,
    message: Option<String>,
    version: bangumi_view_logic::data_version::DataVersion,
) -> Vec<Effect> {
    // A check alone can change the date or pending marker. Forced downloads
    // have no tag, so keep their date as a fallback.
    let changed = !state.data_version.has_data
        || state.data_version.version != version.version
        || (version.version.is_empty() && state.data_version.last_update != version.last_update);
    let has_data = version.has_data;
    state.data_version = version;
    let mut effects = Vec::new();
    if let Some(message) = message {
        effects.push(Effect::Toast(message, NotifyType::Message));
    }
    effects.push(Effect::Notify);
    // The dataset is an air-time input (the switch is the other): re-derive
    // the cards assembled from the previous/missing dataset. A check that
    // left no dataset alone must stay quiet.
    if changed && has_data {
        effects.extend(recompute_progress_air_time(state));
    }
    effects
}

pub fn apply_result(state: &mut App, result: JobResult) -> Vec<Effect> {
    match result {
        JobResult::Session(user) => {
            if state.service.read(|s| s.user_id()) != Some(user.id) {
                return vec![];
            }
            state.user = Some(user);
            state.loading = false;
            // Startup navigation and the profile request run concurrently.
            // Other start pages still prefetch progress after restoring the profile.
            if state.progress.requested {
                vec![Effect::Notify]
            } else {
                refresh_progress(state)
            }
        }
        JobResult::LoggedIn(user) => {
            state.unavailable_subjects.clear();
            state.user = Some(user);
            state.loading = false;
            state.login.finish();
            state
                .service
                .read(|s| bangumi_app::protocol::forget_pending_login(s.store().dir()));
            state.set_modal(ModalKind::None);
            state.page = Page::Progress;
            // Start a new navigation history on successful login. Discard the guest return
            // target.
            state.login_guide_origin = None;
            state.nav.clear(Page::Progress);
            let mut effects = vec![Effect::Toast(
                bangumi_core::tr!("actions.login.done"),
                NotifyType::Message,
            )];
            effects.append(&mut refresh_progress(state));
            effects
        }
        JobResult::LoggedOut => {
            land_session_cleared(state);
            // Discard private pages and temporary tabs when entering the login guide after
            // logout.
            let mut effects = vec![Effect::Toast(
                bangumi_core::tr!("actions.logout.done"),
                NotifyType::Message,
            )];
            effects.append(&mut show_login_guide(state));
            effects
        }
        JobResult::SyncedCard(id, card) => sync::land_card(state, id, card),
        JobResult::ProgressAirTimes(revision, mut times) => {
            if revision != state.progress.air_time_revision || !state.is_login() {
                return vec![];
            }
            // Preserve edits and pending writes made while the local job ran.
            for card in &mut state.progress.items {
                if let Some(time) = times.remove(&card.subject_id) {
                    card.air_time = time;
                }
            }
            sort_watch_progress(&mut state.progress.items, state.settings.order_by_air_time);
            vec![Effect::Notify]
        }
        JobResult::Progress {
            mut items,
            order_by_air_time,
        } => {
            if !state.is_login() {
                return vec![];
            }
            // A newer snapshot supersedes clock jobs for the old cards.
            state.progress.air_time_revision = state.progress.air_time_revision.wrapping_add(1);
            // The user can change the order while the worker assembles the cards.
            if order_by_air_time != state.settings.order_by_air_time {
                sort_watch_progress(&mut items, state.settings.order_by_air_time);
            }
            state.progress.loading = false;
            state.progress.items = items;
            sync::replay_changes(state);
            // A fresh list restamps what the server holds — the reference
            // the unchanged-update guard of `Action::UpdateBook` compares
            // against.
            for item in &state.progress.items {
                state
                    .book_saved
                    .insert(item.subject_id, (item.chap_status, item.vol_status));
            }
            state.pulled.mark(Pull::Progress);
            state.loading = false;
            let mut effects = vec![Effect::Notify];
            effects.append(&mut refresh_ack(state));
            if state.progress.air_time_pending {
                effects.extend(recompute_progress_air_time(state));
            }
            effects
        }
        JobResult::CollectionsFailed(kind) => {
            if kind != SubjectType::ALL[state.collection.kind_index.min(4)] || !state.is_login() {
                return vec![];
            }
            state.collection.loading = false;
            state.collection.failed = true;
            state.pulled.forget(Pull::Collection(kind));
            if state.page != Page::Collection {
                return vec![];
            }
            state.manual_refresh = false;
            vec![
                Effect::Toast(
                    bangumi_core::tr!("pages.collection.failed"),
                    NotifyType::Warn,
                ),
                Effect::Notify,
            ]
        }
        JobResult::Collections(kind, groups) => {
            // Stale result (切换分类后落地的仍是切换前的缓存):
            // the type changed while this load ran, so the screen belongs to
            // the new type now — drop the old set like a changed search word
            // is dropped (the stale-result rule of `JobResult::Search` /
            // `JobResult::Subject`), leaving the current type's own load in
            // charge of the busy flag it will clear.
            if !state.is_login() || kind != SubjectType::ALL[state.collection.kind_index.min(4)] {
                return vec![];
            }
            state.collection.loading = false;
            state.collection.failed = false;
            state.collection.groups = groups;
            // Each category is its own pulled set: a landed
            // 动画 list must not cover 书籍's first open.
            state.pulled.mark(Pull::Collection(kind));
            let mut effects = vec![Effect::Notify];
            effects.append(&mut refresh_ack(state));
            effects
        }
        JobResult::Calendar {
            mut groups,
            live,
            marks_loaded,
        } => {
            state.calendar.loading = false;
            state.calendar.marks_loaded = marks_loaded && state.is_login();
            if !state.is_login() {
                for item in groups.iter_mut().flat_map(|g| &mut g.items) {
                    item.status = None;
                }
            }
            state.calendar.set_groups(groups);
            state.pulled.mark(Pull::Calendar);
            state.loading = false;
            let mut effects = vec![Effect::Notify];
            if !live && !state.calendar_fallback_notified {
                state.calendar_fallback_notified = true;
                state.notify(
                    bangumi_core::tr!("actions.network.demoCalendar"),
                    crate::state::NotifyType::Warn,
                );
                effects.push(Effect::Notify);
            }
            effects.append(&mut refresh_ack(state));
            effects
        }
        JobResult::CollectionUnavailable(id) | JobResult::SubjectFailed(id, _) => {
            let write = matches!(result, JobResult::CollectionUnavailable(_));
            let unavailable = write || matches!(result, JobResult::SubjectFailed(_, true));
            let editing =
                matches!(&state.modal, ModalKind::CollectionEdit(edit) if edit.subject_id == id);
            let current = state.episode.subject_id == id;
            if unavailable {
                state.unavailable_subjects.insert(id);
            }
            if unavailable || (current && state.episode.subject.is_none()) {
                state.nav.discard_detail(id);
                if current && state.page == Page::Detail {
                    state.page = Page::Episode;
                }
            }
            if editing {
                state.set_modal(ModalKind::None);
            }
            if current {
                state.episode.loading = false;
                state.episode.load_failed = true;
                if unavailable {
                    state.episode.subject = None;
                    state.episode.collection_status = None;
                    state.episode.canonical_id = id;
                    state.detail = Default::default();
                    super::episode_tiles_refresh(state);
                }
                if matches!(state.page, Page::Episode | Page::Detail) {
                    state.manual_refresh = false;
                    state.loading = false;
                }
            }
            if !current && !editing && !write {
                return vec![];
            }
            if write || editing || (current && state.episode.subject.is_some()) {
                let message = if unavailable {
                    bangumi_core::tr!("pages.episode.unavailable")
                } else {
                    bangumi_core::tr!("pages.episode.failed")
                };
                return vec![Effect::Toast(message, NotifyType::Warn), Effect::Notify];
            }
            vec![Effect::Notify]
        }
        JobResult::Subject(id, subject, progress) => {
            state.unavailable_subjects.remove(&id);
            // The edit dialog may have opened before the subject loaded:
            // the record answers its pending name (the entry that fills its
            // fields rides `JobResult::SubjectStatus`).
            if let ModalKind::CollectionEdit(edit) = &mut state.modal
                && edit.subject_id == id
                && edit.detail_pending
            {
                edit.subject_name = subject.base.display_name();
                edit.detail_pending = false;
                edit.kind = subject.base.subject_type();
            }
            // A stale result — the subject left the screen for another
            // instance while the job ran: it has written the fresh record
            // into the cache (the next visit paints it at once), and the page
            // keeps showing the instance it is on.
            if state.episode.subject_id != id {
                return vec![];
            }
            state.episode.loading = false;
            state.episode.load_failed = false;
            state.detail = crate::state::DetailState::from_subject(&subject);
            // A merged subject can redirect. Share the response ID from now on.
            state.episode.canonical_id = subject.base.id;
            state.episode.subject = Some(subject);
            state.episode.progress = progress;
            state.episode.subject_id = id;
            // The landed subject/progress are the tile model's inputs.
            super::episode_tiles_refresh(state);
            state.loading = false;
            let mut effects = vec![Effect::Notify];
            effects.append(&mut refresh_ack(state));
            effects
        }
        JobResult::SubjectStatus(id, status) => {
            // A known collection with an unreadable entry is not a blank draft.
            if status.is_none()
                && state
                    .service
                    .read(|s| s.cached_subject(id).status.is_some())
            {
                if state.episode.subject_id == id {
                    state.episode.status_loading = false;
                }
                if matches!(&state.modal, ModalKind::CollectionEdit(edit) if edit.subject_id == id && !edit.loaded)
                {
                    state.set_modal(ModalKind::None);
                    return vec![
                        Effect::Toast(
                            bangumi_core::tr!("pages.collection.failed"),
                            NotifyType::Warn,
                        ),
                        Effect::Notify,
                    ];
                }
                return vec![Effect::Notify];
            }
            // Populate rating, comment and privacy before enabling save so an edit
            // preserves untouched fields.
            if let ModalKind::CollectionEdit(edit) = &mut state.modal
                && edit.subject_id == id
                && !edit.loaded
            {
                if let Some(entry) = &status {
                    if !edit.has_status {
                        // A collected entry opens on its status; the row
                        // of filled radios stays all-off otherwise.
                        if let Some(t) = entry.status.status_type() {
                            edit.status = t;
                            edit.has_status = true;
                        }
                    }
                    edit.rating = entry.rating;
                    edit.comment = entry.comment.clone();
                    edit.privacy = entry.private != 0;
                }
                // An answer without an entry is an uncollected subject:
                // the dialog's empty fields are its starting values.
                edit.loaded = true;
            }
            // A stale answer (the page stepped onto another subject) has
            // still filled the dialog above; the page keeps its instance.
            if state.episode.subject_id != id {
                return vec![];
            }
            state.episode.status_loading = false;
            if state.subject_blocked(id) {
                return vec![Effect::Notify];
            }
            state.episode.collection_status = status;
            // The same entry supplies book counters.
            super::seed_book_counters(state, id);
            vec![Effect::Notify]
        }
        JobResult::AirSites(id, sites, seasons_done) => {
            // The air-sites stream paints onto the subject instance that
            // asked (a stale answer for another instance is dropped like
            // `JobResult::Subject`'s). The local pass lands first and queues
            // the season-id increment; the increment is the same list with
            // the app-scheme URLs filled in.
            if state.episode.subject_id != id {
                return vec![];
            }
            state.episode.sites = sites;
            let mut effects = vec![Effect::Notify];
            if !seasons_done && state.settings.use_bili_app {
                effects.push(Effect::Run(Job::AirSiteSeasons(id)));
            }
            effects
        }
        JobResult::Search(text, category, offset, mut result) => {
            // A result lands only for the tab and load that asked for it
            // (its query, category and `start` offset): a superseded or
            // duplicate page is dropped instead of re-appended — the
            // stale-result rule of `JobResult::Search`, tightened to the
            // load's own identity (`SearchPageState::accepts`). Anything
            // else belongs to a load whose tab is already busy with a newer
            // one, whose own result carries its flag down.
            if !state.search.page_at(category).accepts(&text, offset) {
                return vec![];
            }
            // Any result still missing a mark (a failed batch lookup, or
            // an API that omitted it) is filled from the cached status map
            // when logged in; a missing cache entry leaves the card bare.
            bangumi_view_logic::search::fill_status(&mut result.results, |id| {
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
            // Update the requesting tab even if the user has switched away.
            state
                .search
                .page_at_mut(category)
                .merge_results(result.results, result.result_count);
            let mut effects = vec![Effect::Notify];
            effects.append(&mut refresh_ack(state));
            effects
        }
        JobResult::SearchFailed(text, category, offset, message) => {
            // The failed load parks that tab's auto-load until the scroller
            // moves again (`SearchPageState::fail`) — a load that would not
            // have been accepted is superseded and needs no park.
            if state.search.page_at(category).accepts(&text, offset) {
                state.search.page_at_mut(category).fail();
            }
            vec![Effect::Toast(message, NotifyType::Error), Effect::Notify]
        }
        JobResult::EpStatusDone(ep_id, status) => {
            state.episode.updating = false;
            sync_episode_panel(state, ep_id, status);
            // Prompt for a rating only when this mark completes the last unwatched main
            // episode of this subject. Repeated marks must not reopen the editor.
            let mut completed: Option<i64> = None;
            // The toast names the marked episode; the card's own item knows
            // its sort even when the episode page has never loaded the
            // subject (a progress-card mark lands with no episode page).
            let mut mark_sort: Option<f64> = None;
            if let Some(item) = state.progress.items.iter_mut().find(|i| {
                i.eps
                    .as_ref()
                    .map(|eps| eps.iter().any(|e| e.id == ep_id))
                    .unwrap_or(false)
            }) {
                item.is_updating = false;
                // Was this episode the item's `NextEp` before the mark?
                let was_next = item.next_ep().is_some_and(|e| e.id == ep_id);
                if let Some(eps) = item.eps.as_mut()
                    && let Some(ep) = eps.iter_mut().find(|e| e.id == ep_id)
                {
                    mark_sort = Some(ep.sort);
                    ep.ep_status = status;
                }
                if status == EpStatusType::Watched && was_next && item.next_ep().is_none() {
                    completed = Some(item.subject_id);
                }
            }
            if let Some(eps) = state
                .episode
                .progress
                .eps
                .iter_mut()
                .find(|e| e.id == ep_id)
            {
                eps.status = status.to_ep_status();
            } else {
                state.episode.progress.eps.push(EpStatusE {
                    id: ep_id,
                    status: status.to_ep_status(),
                });
            }
            // The episode status above colours the tile model's tiles.
            super::episode_tiles_refresh(state);
            let sort = mark_sort
                .or_else(|| {
                    state
                        .episode
                        .subject
                        .as_ref()
                        .and_then(|s| {
                            s.eps
                                .as_ref()
                                .and_then(|eps| eps.iter().find(|e| e.id == ep_id))
                        })
                        .map(|e| e.sort)
                })
                .map(bangumi_view_logic::watch::trim_sort)
                .unwrap_or_default();
            let mut effects = vec![
                Effect::Toast(
                    bangumi_core::tr!(
                        "actions.mark.epDone",
                        sort = sort,
                        status = domain::label(domain::ep_status_key(status))
                    ),
                    NotifyType::Message,
                ),
                Effect::Notify,
            ];
            // Prompt once for the completed subject, which can differ from the open page.
            if let Some(subject_id) = completed
                && state.settings.subject_complete
            {
                effects.append(&mut reduce(state, Action::EditCollectionOpen(subject_id)));
            }
            // Progress page "next" button may need re-sorting.
            sort_watch_progress(&mut state.progress.items, state.settings.order_by_air_time);
            effects
        }
        JobResult::EpBatchDone(ids) => {
            state.episode.updating = false;
            for id in &ids {
                sync_episode_panel(state, *id, EpStatusType::Watched);
                if let Some(eps) = state.episode.progress.eps.iter_mut().find(|e| e.id == *id) {
                    eps.status = EpStatusType::Watched.to_ep_status();
                } else {
                    state.episode.progress.eps.push(EpStatusE {
                        id: *id,
                        status: EpStatusType::Watched.to_ep_status(),
                    });
                }
            }
            // The episode statuses above colour the tile model's tiles.
            super::episode_tiles_refresh(state);
            vec![
                Effect::Toast(
                    bangumi_core::tr!("actions.mark.batchDone", count = ids.len()),
                    NotifyType::Message,
                ),
                Effect::Notify,
            ]
        }
        JobResult::CollectionDone(subject_id, status) => {
            state.loading = false;
            if let ModalKind::CollectionEdit(edit) = &state.modal
                && edit.subject_id == subject_id
            {
                state.set_modal(ModalKind::None);
            }
            let (name, kind) = subject_name_kind(state, subject_id);
            let status_label = domain::label(domain::collection_status_key(status, kind));
            let mut effects = vec![
                Effect::CloseModal,
                Effect::Toast(
                    bangumi_core::tr!(
                        "actions.mark.collectionDone",
                        name = name,
                        status = status_label
                    ),
                    NotifyType::Message,
                ),
            ];
            effects.extend(sync::collection(state, subject_id, status, kind));
            effects
        }
        JobResult::BookDone(id, chap, vol) => {
            // If a step arrived during the request, send the latest values immediately and
            // stay busy until the final response.
            state.book_saved.insert(id, (chap, vol));
            if state.book_push_queued.remove(&id)
                && let Some((next_chap, next_vol)) = state.book_counters(id)
                && state.book_saved.get(&id) != Some(&(next_chap, next_vol))
            {
                return vec![
                    Effect::Run(Job::UpdateBook(id, next_chap, next_vol)),
                    Effect::Notify,
                ];
            }
            state.book_pushing.remove(&id);
            if let Some(item) = state.progress.items.iter_mut().find(|i| i.subject_id == id) {
                item.is_updating = false;
            }
            let name = subject_name_kind(state, id).0;
            vec![
                Effect::Toast(
                    bangumi_core::tr!("actions.mark.progressDone", name = name),
                    NotifyType::Message,
                ),
                Effect::Notify,
            ]
        }
        JobResult::BangumiData(message, version) => {
            state.loading = false;
            land_data_version(state, Some(message), version)
        }
        JobResult::BangumiDataAuto(message, version) => land_data_version(state, message, version),
        JobResult::BangumiDataAutoSkipped => Vec::new(),
        JobResult::CacheCleared => {
            state.loading = false;
            // Gone with the cache: every page is a first open again.
            state.pulled.clear();
            vec![
                Effect::Toast(
                    bangumi_core::tr!("actions.cache.clearDone"),
                    NotifyType::Message,
                ),
                Effect::Notify,
            ]
        }
        JobResult::McpAccess(when) => {
            // The AI access status card's reading (Argus `Heard::said`).
            let next = crate::state::McpAccess::Checked(when);
            if state.mcp_access == next {
                return vec![];
            }
            state.mcp_access = next;
            vec![Effect::Notify]
        }
        JobResult::GraphicsAdapters(listed) => {
            // The rendering GPU list takes the fresh listing; a list opened
            // meanwhile relists in place (Argus `adapters_listed`).
            state.graphics_adapters = listed;
            let kind = crate::actions::SelectKind::GraphicsAdapter;
            if state.select.as_ref().is_some_and(|open| open.kind == kind) {
                let (options, selected) = select_options(state, kind);
                if let Some(open) = state.select.as_mut() {
                    open.options = options;
                    open.selected = selected;
                    open.active = open.active.min(open.options.len().saturating_sub(1));
                }
            }
            vec![Effect::Notify]
        }
        JobResult::LoginFailed(message) => {
            // The dialog keeps its place and switches to the retry state; the
            // toast carries the error text (never the code or the redirect).
            state.loading = false;
            state.login.exchange_failed();
            state
                .service
                .read(|s| bangumi_app::protocol::forget_pending_login(s.store().dir()));
            if state.login.is_active() {
                state.set_modal(ModalKind::Login);
            }
            vec![Effect::Toast(message, NotifyType::Error), Effect::Notify]
        }
        JobResult::Failed(message) => {
            land_failure_flags(state);
            let mut effects = vec![Effect::Toast(message, NotifyType::Error), Effect::Notify];
            if state.progress.air_time_pending {
                effects.extend(recompute_progress_air_time(state));
            }
            effects
        }
        JobResult::AuthExpired(message) => {
            // Session expiry clears private state and busy flags before showing the guide.
            land_failure_flags(state);
            state.service.read(|s| s.logout());
            land_session_cleared(state);
            let mut effects = vec![Effect::Toast(message, NotifyType::Error)];
            effects.append(&mut show_login_guide(state));
            // The guide resets its figure for ordinary entries; this entry
            // swaps in the expired-session variant afterwards.
            state.login_guide_image = GuideImage::Unauthorized;
            effects
        }
        JobResult::SessionRenewed => Vec::new(),
        JobResult::OfflineSkipped => {
            // Leave cached data visible and reset busy flags because a skipped read has no
            // response.
            land_failure_flags(state);
            vec![Effect::Notify]
        }
        JobResult::OfflineBlocked => {
            // Warn when declining an offline write.
            land_failure_flags(state);
            vec![
                Effect::Toast(bangumi_core::tr!("actions.offline"), NotifyType::Warn),
                Effect::Notify,
            ]
        }
    }
}
