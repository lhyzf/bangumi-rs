//! Behavior tests for the reducer using the demo service.

use bangumi_app::BgmService;
use bangumi_app::demo::DemoTransport;
use bangumi_app::store::Store;
use bangumi_core::REDIRECT_URL;
use bangumi_core::models::*;
use bangumi_native::actions::{Action, Effect, Job, JobResult};
use bangumi_native::reduce::{apply_result, reduce, run_job};
use bangumi_native::service_holder::ServiceHandle;
use bangumi_native::state::{App, MenuItem, ModalKind, PopupMenu};
use bangumi_view_logic::first_open::Pull;
use bangumi_view_logic::page::Page;

fn demo_app() -> App {
    let (handle, mut app) = demo_service();
    // Pretend we are logged in so authenticated pages work.
    let user = run_job(&handle.service(), Job::Session);
    let mut effects = apply_result(&mut app, user);
    // Land on the progress page like the app does at startup.
    effects.extend(reduce(&mut app, Action::Navigate(Page::Progress)));
    drain(&handle, &mut app, effects);
    app
}

/// The demo app landed on `landing`, like the startup dispatch does.
fn demo_app_landing(landing: Page) -> App {
    let (handle, mut app) = demo_service();
    let user = run_job(&handle.service(), Job::Session);
    let mut effects = apply_result(&mut app, user);
    effects.extend(reduce(&mut app, Action::Navigate(landing)));
    drain(&handle, &mut app, effects);
    app
}

/// A guest app landed on the public calendar: the boot dispatch steps onto
/// the very page the app starts on.
fn guest_calendar_app() -> App {
    let (_handle, mut app) = demo_service();
    reduce(&mut app, Action::Navigate(Page::Calendar));
    app
}

/// A demo service over a private store, and a fresh app on its boot page.
fn demo_service() -> (ServiceHandle, App) {
    service_with(true)
}

/// A service over a private store backed by the demo dataset, in or out of
/// demo mode (`false` = real session rules, still offline).
fn service_with(demo: bool) -> (ServiceHandle, App) {
    // Landing feedback is read as exact copy here: register the embedded
    // catalogs and pin the source language so neither the machine's locale
    // nor a missing registration can move the strings under the tests.
    bangumi_view_logic::catalog::register();
    bangumi_core::i18n::set_locale(bangumi_core::i18n::Locale::ZhCn);
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("bangumi-reduce-{}-{seq}", std::process::id()));
    let store = Store::open(dir).unwrap();
    let service = BgmService::new(Box::new(DemoTransport), store, demo);
    let handle = ServiceHandle::new(service);
    let app = App::new(handle.clone());
    (handle, app)
}

/// Run the queued jobs to completion, applying each result.
fn drain(handle: &ServiceHandle, app: &mut App, mut effects: Vec<Effect>) {
    while let Some(effect) = effects.pop() {
        if let Effect::Run(job) = effect {
            let result = run_job(&handle.service(), job);
            effects.extend(apply_result(app, result));
        }
    }
}

fn jobs_of(effects: &[Effect]) -> Vec<Job> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Run(j) => Some(j.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn login_flow_reaches_progress_page() {
    let app = demo_app();
    assert!(app.is_login());
    assert_eq!(app.page, Page::Progress);
    assert_eq!(app.progress.items.len(), 3);
}

#[test]
fn progress_cards_carry_derived_fields() {
    let app = demo_app();
    let first = &app.progress.items[0];
    assert!(first.eps.is_some());
    assert!(!first.watched_and_air_desc().is_empty());
    assert!(!first.next_ep_desc().is_empty() || first.next_ep().is_none());
}

#[test]
fn mark_next_episode_dispatches_job() {
    let mut app = demo_app();
    let subject_id = app.progress.items[0].subject_id;
    let effects = reduce(&mut app, Action::MarkNextEp(subject_id));
    let jobs = jobs_of(&effects);
    assert!(matches!(
        jobs.first(),
        Some(Job::SetEpStatus(_, EpStatusType::Watched))
    ));
}

#[test]
fn mark_next_episode_busy_state_round_trips() {
    let mut app = demo_app();
    // 迷宫饭 (subject 1) is 23 / 24: its next mark is the last episode.
    let effects = reduce(&mut app, Action::MarkNextEp(1));
    let item = app
        .progress
        .items
        .iter()
        .find(|i| i.subject_id == 1)
        .unwrap();
    assert!(item.is_updating, "the card's button swaps to its spinner");
    // A repeat press while the mark is in flight is swallowed (防重入).
    assert!(jobs_of(&reduce(&mut app, Action::MarkNextEp(1))).is_empty());
    let mut toasts = Vec::new();
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        for out in apply_result(&mut app, result) {
            if let Effect::Toast(message, _) = out {
                toasts.push(message);
            }
        }
    }
    let item = app
        .progress
        .items
        .iter()
        .find(|i| i.subject_id == 1)
        .unwrap();
    assert!(!item.is_updating, "the landing restores the button");
    // The toast names the marked episode — its sort comes from the card's
    // own item, not the episode page (which never loaded the subject here).
    assert!(
        toasts.iter().any(|m| m.contains("ep.24")),
        "the landing toast names the episode: {toasts:?}"
    );
}

#[test]
fn the_watched_out_prompt_opens_the_collection_editor() {
    let mut app = demo_app();
    // The demo item starts at 23 of 24. The final mark opens that subject's editor when the
    // completion prompt is enabled.
    let effects = reduce(&mut app, Action::MarkNextEp(1));
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    match &app.modal {
        ModalKind::CollectionEdit(edit) => {
            assert_eq!(edit.subject_id, 1, "the dialog belongs to the marked item");
        }
        other => panic!("the watched-out prompt opens the collection editor: {other:?}"),
    }
}

#[test]
fn a_mark_that_leaves_episodes_open_stays_quiet() {
    let mut app = demo_app();
    // 三体 (subject 4) is 12 / 30: marking its next episode leaves plenty
    // open, so the watched-out prompt must not fire (非最后一话不弹).
    let effects = reduce(&mut app, Action::MarkNextEp(4));
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    assert!(
        matches!(app.modal, ModalKind::None),
        "no dialog for a mid-series mark"
    );
}

#[test]
fn an_already_watched_out_item_never_re_prompts() {
    let mut app = demo_app();
    // 芙莉莲 (subject 2) is 28 / 28 — 已看完. Re-marking one of its watched
    // episodes is not the transition into complete and must not re-open the
    // dialog (与既有「已看完」状态区分).
    let effects = reduce(&mut app, Action::SetEpStatus(2020, EpStatusType::Watched));
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    assert!(
        matches!(app.modal, ModalKind::None),
        "no dialog without a watched-out transition"
    );
}

#[test]
fn the_watched_out_prompt_follows_its_switch() {
    let mut app = demo_app();
    let _ = reduce(&mut app, Action::ToggleSubjectComplete);
    let effects = reduce(&mut app, Action::MarkNextEp(1));
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    assert!(
        matches!(app.modal, ModalKind::None),
        "switch off, no dialog"
    );
}

#[test]
fn the_book_update_button_busy_state_round_trips() {
    let mut app = demo_app();
    // 三体 (subject 4) books 12 Chap. / 0 Vol.: a counter step and the 更新
    // button commit both counters in one request and swap to their spinner
    // while it is in flight.
    reduce(&mut app, Action::MarkNextChap(4, 13));
    let effects = reduce(&mut app, Action::UpdateBook(4));
    let item = app
        .progress
        .items
        .iter()
        .find(|i| i.subject_id == 4)
        .unwrap();
    assert!(item.is_updating, "the update button swaps to its spinner");
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::UpdateBook(4, 13, 0)))
    );
    // A repeat press while the update is in flight starts no second request
    // (防重入; a stepped counter queues its own re-push below).
    assert!(jobs_of(&reduce(&mut app, Action::UpdateBook(4))).is_empty());
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    let item = app
        .progress
        .items
        .iter()
        .find(|i| i.subject_id == 4)
        .unwrap();
    assert!(!item.is_updating, "the landing restores the button");
    assert!(!app.book_pushing.contains(&4), "no push stays in flight");
}

#[test]
fn an_update_that_changes_nothing_sends_no_request() {
    let mut app = demo_app();
    // The saved counters are 12 Chap. / 0 Vol.: a press that repeats them
    // (the API rejects a same-value push) is answered without a request.
    let effects = reduce(&mut app, Action::UpdateBook(4));
    assert!(jobs_of(&effects).is_empty(), "no doomed request");
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Toast(m, _) if m.contains("进度无变化"))),
        "the press explains itself instead of failing"
    );
}

#[test]
fn a_step_during_an_in_flight_push_re_pushes_the_latest_counters() {
    let mut app = demo_app();
    reduce(&mut app, Action::MarkNextChap(4, 13));
    let first = reduce(&mut app, Action::UpdateBook(4));
    assert!(
        jobs_of(&first)
            .iter()
            .any(|j| matches!(j, Job::UpdateBook(4, 13, 0)))
    );
    // The step lands while the first push is still flying — queued behind
    // it, never dropped.
    reduce(&mut app, Action::MarkNextChap(4, 14));
    assert!(jobs_of(&reduce(&mut app, Action::UpdateBook(4))).is_empty());
    // The first landing re-pushes the latest counters and stays busy.
    let handle = app.service.clone();
    let mut effects = vec![];
    for job in jobs_of(&first) {
        effects.extend(apply_result(&mut app, run_job(&handle.service(), job)));
    }
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::UpdateBook(4, 14, 0))),
        "the landing pushes the queued step"
    );
    let item = app
        .progress
        .items
        .iter()
        .find(|i| i.subject_id == 4)
        .unwrap();
    assert!(item.is_updating, "still busy until the last push lands");
    // The last landing restores everything and stamps the accepted counters.
    drain(&handle, &mut app, effects);
    let item = app
        .progress
        .items
        .iter()
        .find(|i| i.subject_id == 4)
        .unwrap();
    assert!(!item.is_updating, "the landing restores the button");
    assert_eq!(
        app.book_saved.get(&4),
        Some(&(14, 0)),
        "the accepted counters are stamped"
    );
}

#[test]
fn numeric_search_opens_subject() {
    let mut app = demo_app();
    let effects = reduce(&mut app, Action::SearchText("2".into()));
    assert!(effects.is_empty());
    assert!(app.search.suggestion_revision().is_none());
    let effects = reduce(&mut app, Action::SearchSubmit);
    let jobs = jobs_of(&effects);
    // The record's own load — the local-first air-sites stream may be
    // queued beside it.
    assert!(jobs.contains(&Job::LoadSubject(2)));
    assert_eq!(app.page, Page::Episode);
}

#[test]
fn keyword_search_loads_results() {
    let mut app = demo_app();
    reduce(&mut app, Action::SearchText("芙莉莲".into()));
    assert!(app.search.suggestion_revision().is_some());
    let effects = reduce(&mut app, Action::SearchSubmit);
    assert!(app.search.suggestion_revision().is_none());
    assert!(matches!(
        jobs_of(&effects).first(),
        Some(Job::LoadSearch(..))
    ));
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    assert_eq!(app.search.page().items.len(), 1);
}

#[test]
fn withheld_subject_disables_detail_and_collection_until_successful_retry() {
    let (handle, mut app) = demo_app_with_service();
    let id = 90003;
    let effects = reduce(&mut app, Action::OpenSubject(id));
    assert!(!app.detail_ready());
    drain(&handle, &mut app, effects);
    assert_eq!(app.page, Page::Episode);
    assert_eq!(app.subject_hint(), "pages.episode.unavailable");
    assert!(app.episode.subject.is_none());
    assert!(!app.episode.loading);
    assert!(!app.detail_ready());
    for action in [
        Action::OpenDetail,
        Action::Navigate(Page::Detail),
        Action::EditCollectionOpen(id),
        Action::OpenCollectionMenu(0., 0., id),
        Action::QuickCollectionStatus(id, CollectionStatusType::Wish),
    ] {
        assert!(jobs_of(&reduce(&mut app, action)).is_empty());
        assert_eq!(app.page, Page::Episode);
        assert!(matches!(app.modal, ModalKind::None));
    }
    assert!(jobs_of(&reduce(&mut app, Action::Refresh)).contains(&Job::LoadSubject(id)));
    let JobResult::Subject(_, mut subject, progress) =
        run_job(&handle.service(), Job::LoadSubject(1))
    else {
        panic!("missing fixture")
    };
    subject.base.id = id;
    apply_result(&mut app, JobResult::Subject(id, subject, progress));
    assert!(app.detail_ready());
    reduce(&mut app, Action::OpenDetail);
    assert_eq!(app.page, Page::Detail);
}

#[test]
fn detail_failure_reuses_the_episode_and_removes_the_empty_history_entry() {
    let (handle, mut app) = demo_app_with_service();
    reduce(&mut app, Action::Navigate(Page::Search));
    let effects = reduce(&mut app, Action::OpenSubject(90003));
    let slot = app.nav.current_slot();
    // Startup can request a detail before the response arrives.
    reduce(&mut app, Action::OpenDetail);
    drain(&handle, &mut app, effects);
    assert_eq!(app.page, Page::Episode);
    assert_eq!(app.nav.current_slot(), slot);
    assert_eq!(app.nav.temp_tab(), Some(Page::Episode));
    assert!(!app.nav.can_forward());
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Search);
}

#[test]
fn editor_waits_for_details_and_quick_action_reports_a_refusal() {
    let (handle, mut app) = demo_app_with_service();
    let id = 90003;
    reduce(&mut app, Action::EditCollectionOpen(id));
    apply_result(&mut app, JobResult::SubjectStatus(id, None));
    reduce(&mut app, Action::EditStatus(CollectionStatusType::Wish));
    assert!(jobs_of(&reduce(&mut app, Action::EditSubmit)).is_empty());
    apply_result(&mut app, JobResult::SubjectFailed(id, true));
    assert!(matches!(app.modal, ModalKind::None));
    let result = run_job(
        &handle.service(),
        Job::UpdateCollection(id, CollectionStatusType::Wish, String::new(), 0, false),
    );
    assert!(matches!(result, JobResult::CollectionUnavailable(_)));
    assert!(
        apply_result(&mut app, result)
            .iter()
            .any(|e| matches!(e, Effect::Toast(..)))
    );
}

#[test]
fn a_late_failure_never_empties_another_subject_or_collection() {
    let (handle, mut app) = demo_app_with_service();
    let effects = reduce(&mut app, Action::OpenSubject(2));
    drain(&handle, &mut app, effects);
    assert!(apply_result(&mut app, JobResult::SubjectFailed(1, true)).is_empty());
    assert!(app.detail_ready());
    assert_eq!(app.episode.subject_id, 2);
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    drain(&handle, &mut app, effects);
    let before = app.collection.groups.clone();
    assert!(!before.is_empty());
    assert!(apply_result(&mut app, JobResult::CollectionsFailed(SubjectType::Book)).is_empty());
    assert!(!app.collection.failed);
    apply_result(&mut app, JobResult::CollectionsFailed(SubjectType::Anime));
    assert!(app.collection.failed);
    assert_eq!(app.collection.groups, before);
}

#[test]
fn collection_editor_opens_and_submits() {
    let mut app = demo_app();
    let effects = reduce(&mut app, Action::EditCollectionOpen(1));
    assert!(matches!(app.modal, ModalKind::CollectionEdit(_)));
    // Wait for the saved rating, comment and privacy flag before enabling submit.
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    let ModalKind::CollectionEdit(edit) = &app.modal else {
        panic!("the dialog stays open while its entry loads");
    };
    assert!(edit.loaded);
    assert_eq!(edit.rating, 8);
    assert_eq!(edit.comment, "演示短评");
    assert!(!edit.privacy);
    reduce(&mut app, Action::EditStatus(CollectionStatusType::Collect));
    reduce(&mut app, Action::EditRating(9));
    let effects = reduce(&mut app, Action::EditSubmit);
    let jobs = jobs_of(&effects);
    assert!(matches!(
        jobs.first(),
        Some(Job::UpdateCollection(
            1,
            CollectionStatusType::Collect,
            _,
            9,
            _
        ))
    ));
}

#[test]
fn saving_waits_for_the_current_entry() {
    let mut app = demo_app();
    let _ = reduce(&mut app, Action::EditCollectionOpen(1));
    // Nothing is sent while the entry is still on its way: the empty fields
    // must not reach the account.
    let effects = reduce(&mut app, Action::EditSubmit);
    assert!(jobs_of(&effects).is_empty());
}

#[test]
fn eps_batch_marks_every_episode_only_on_collect() {
    let mut app = demo_app();
    let mut effects = reduce(&mut app, Action::OpenSubject(1));
    effects.extend(reduce(&mut app, Action::Navigate(Page::Episode)));
    for effect in jobs_of(&effects) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    let _ = reduce(&mut app, Action::ToggleEpsBatch);
    assert!(app.settings.eps_batch);
    // Collect can mark all remaining main episodes. Do changes the collection only.
    let _ = reduce(&mut app, Action::EditCollectionOpen(1));
    reduce(&mut app, Action::EditStatus(CollectionStatusType::Collect));
    let jobs = jobs_of(&reduce(&mut app, Action::EditSubmit));
    assert!(
        matches!(jobs.first(), Some(Job::SetEpStatusBatch(_, _))),
        "Collect + EpsBatch marks the episodes: {jobs:?}"
    );
    assert!(matches!(jobs.last(), Some(Job::UpdateCollection(..))));

    let _ = reduce(&mut app, Action::EditCollectionOpen(1));
    reduce(&mut app, Action::EditStatus(CollectionStatusType::Do));
    let jobs = jobs_of(&reduce(&mut app, Action::EditSubmit));
    assert!(
        !jobs
            .iter()
            .any(|j| matches!(j, Job::SetEpStatusBatch(_, _))),
        "Do + EpsBatch leaves the episodes alone: {jobs:?}"
    );
}

#[test]
fn settings_toggles_survive_a_restart() {
    let mut app = demo_app();
    reduce(&mut app, Action::ToggleEpsBatch);
    reduce(&mut app, Action::ToggleSubjectComplete);
    reduce(&mut app, Action::SetOrderByAirTime(false));
    reduce(&mut app, Action::ToggleDataAutoUpdate);
    // A fresh service over the same store reads them back (the write path
    // is the store, not the in-memory struct); the four defaults are
    // false/true/true/false and all flip.
    let saved = app.service.read(|s| s.load_settings());
    assert!(saved.eps_batch);
    assert!(!saved.subject_complete);
    assert!(!saved.order_by_air_time);
    assert!(saved.bangumi_data_auto_update);
}

#[test]
fn preference_toggles_survive_a_restart() {
    // The display switches are preference keys now (`showStatusBar`/
    // `showMemory` of the `values` bag), toggled through `save_prefs`, not
    // `settings.json`.
    let mut app = demo_app();
    assert!(!app.prefs.show_status_bar);
    assert!(app.prefs.show_memory);
    reduce(&mut app, Action::ToggleStatusBar);
    reduce(&mut app, Action::ToggleShowMemory);
    let saved = app.service.read(|s| s.load_prefs());
    assert!(saved.show_status_bar);
    assert!(!saved.show_memory);
    let bag = app.service.read(|s| {
        s.store()
            .load_json::<serde_json::Value>("preferences.json")
            .unwrap_or_default()
    });
    assert_eq!(bag["values"]["showStatusBar"], serde_json::json!(true));
    assert_eq!(bag["values"]["showMemory"], serde_json::json!(false));
    reduce(&mut app, Action::ToggleStatusBar);
    let hidden = app.service.read(|s| s.load_prefs());
    assert!(!hidden.show_status_bar);
    assert!(!hidden.show_memory);
    assert!(!hidden.values().contains_key("showStatusBar"));
}

#[test]
fn the_inactive_window_frame_limit_switch_persists_in_the_bag() {
    use bangumi_native::app::FramePolicy;
    let interval = |background_low_power| {
        FramePolicy {
            background_low_power,
        }
        .window_options()
        .inactive_frame_interval
    };
    let (_handle, mut app) = demo_service();
    assert!(!app.prefs.background_low_power);
    assert_eq!(interval(app.prefs.background_low_power), None);
    let effects = reduce(&mut app, Action::ToggleBackgroundLowPower);
    assert!(app.prefs.background_low_power);
    assert!(effects.iter().any(|e| matches!(e, Effect::Notify)));

    let saved = app.service.read(|s| s.load_prefs());
    assert!(saved.background_low_power);
    assert_eq!(
        interval(saved.background_low_power),
        Some(std::time::Duration::from_micros(33_333))
    );
    let bag = app.service.read(|s| {
        s.store()
            .load_json::<serde_json::Value>("preferences.json")
            .unwrap_or_default()
    });
    assert_eq!(bag["values"]["backgroundLowPower"], serde_json::json!(true));
    assert!(
        bag.get("backgroundLowPower").is_none(),
        "not a settings.json key"
    );

    // Back off writes nothing: the bag stores non-default values only.
    reduce(&mut app, Action::ToggleBackgroundLowPower);
    assert!(!app.prefs.background_low_power);
    assert_eq!(
        interval(app.service.read(|s| s.load_prefs()).background_low_power),
        None
    );
    let bag = app.service.read(|s| {
        s.store()
            .load_json::<serde_json::Value>("preferences.json")
            .unwrap_or_default()
    });
    assert!(bag["values"].get("backgroundLowPower").is_none());
}

#[test]
fn the_render_backend_switches_persist_in_settings_json() {
    // 硬件加速 / 渲染 GPU are typed settings (`settings.json`, Argus
    // `Settings`): the defaults — acceleration on, the automatic adapter —
    // write nothing, and the toggles apply without any restart.
    use bangumi_view_logic::graphics::{GraphicsAdapter, SelectedAdapter};
    let (_handle, mut app) = demo_service();
    assert!(app.settings.hardware_acceleration);
    let effects = reduce(&mut app, Action::ToggleHardwareAcceleration);
    assert!(!app.settings.hardware_acceleration);
    assert!(effects.iter().any(|e| matches!(e, Effect::Notify)));
    let saved = app.service.read(|s| s.load_settings());
    assert!(!saved.hardware_acceleration);
    let json = app.service.read(|s| {
        s.store()
            .load_json::<serde_json::Value>("settings.json")
            .unwrap_or_default()
    });
    assert_eq!(json["hardwareAcceleration"], serde_json::json!(false));

    // A pinned card round-trips through the same file.
    let card = SelectedAdapter {
        vendor_id: 4318,
        device_id: 4642,
        sub_sys_id: None,
        pci: Some((1, 0, 0)),
        name: "Contoso Card".into(),
    };
    reduce(
        &mut app,
        Action::SetGraphicsAdapter(GraphicsAdapter::Adapter(card.clone())),
    );
    let saved = app.service.read(|s| s.load_settings());
    assert_eq!(saved.graphics_adapter, GraphicsAdapter::Adapter(card));
    let json = app.service.read(|s| {
        s.store()
            .load_json::<serde_json::Value>("settings.json")
            .unwrap_or_default()
    });
    assert_eq!(
        json["graphicsAdapter"]["name"],
        serde_json::json!("Contoso Card")
    );

    // Back to the defaults writes nothing (sparse settings.json).
    reduce(&mut app, Action::ToggleHardwareAcceleration);
    reduce(&mut app, Action::SetGraphicsAdapter(GraphicsAdapter::Auto));
    let json = app.service.read(|s| {
        s.store()
            .load_json::<serde_json::Value>("settings.json")
            .unwrap_or_default()
    });
    assert!(json.get("hardwareAcceleration").is_none());
    assert!(json.get("graphicsAdapter").is_none());
}

#[test]
fn the_rendering_gpu_list_relists_with_the_adapter_listing() {
    // 渲染 GPU lists 自动 plus every listed card, and keeps a saved card the
    // listing lacks as the last choice (Argus `gpu_choices`). The listing
    // arrives through its job and relists a list open meanwhile.
    use bangumi_native::actions::SelectKind;
    use bangumi_view_logic::graphics::{GraphicsAdapter, SelectedAdapter};
    let (_handle, mut app) = demo_service();
    reduce(
        &mut app,
        Action::OpenSelectMenu(SelectKind::GraphicsAdapter, 0.),
    );
    assert!(app.select.is_some());

    let card = SelectedAdapter {
        vendor_id: 4098,
        device_id: 5567,
        sub_sys_id: None,
        pci: Some((101, 0, 0)),
        name: "Contoso iGPU".into(),
    };
    apply_result(&mut app, JobResult::GraphicsAdapters(vec![card.clone()]));
    let open = app.select.as_ref().unwrap();
    // 自动 + one card; the automatic choice is still selected.
    assert_eq!(open.options.len(), 2);
    assert_eq!(open.selected, Some(0));
    assert_eq!(
        open.options[1].1,
        Action::SetGraphicsAdapter(GraphicsAdapter::Adapter(card.clone()))
    );

    // Picking the card pins it; the reopened list rides it.
    reduce(&mut app, Action::SelectPick(1));
    assert_eq!(
        app.settings.graphics_adapter,
        GraphicsAdapter::Adapter(card.clone())
    );
    reduce(
        &mut app,
        Action::OpenSelectMenu(SelectKind::GraphicsAdapter, 0.),
    );
    apply_result(&mut app, JobResult::GraphicsAdapters(vec![card.clone()]));
    let open = app.select.as_ref().unwrap();
    assert_eq!(open.selected, Some(1));

    // Taken out of the machine: the choice stays pickable, last in the list.
    apply_result(&mut app, JobResult::GraphicsAdapters(vec![]));
    let open = app.select.as_ref().unwrap();
    assert_eq!(open.options.len(), 2);
    assert_eq!(open.selected, Some(1));
    assert_eq!(
        open.options[1].1,
        Action::SetGraphicsAdapter(GraphicsAdapter::Adapter(card))
    );
}

#[test]
fn settings_only_poll_enabled_mcp_logs_and_expose_the_log_folder() {
    let mut app = demo_app();
    let effects = reduce(&mut app, Action::OpenSettings);
    assert!(!jobs_of(&effects).contains(&Job::McpAccess));
    reduce(&mut app, Action::ToggleMcpEnabled);
    let effects = reduce(&mut app, Action::ToggleMcpLog);
    assert!(jobs_of(&effects).contains(&Job::McpAccess));
    let service = app.service.service();
    let store = service.store();
    assert!(matches!(
        run_job(&service, Job::McpAccess),
        JobResult::McpAccess(None)
    ));
    assert!(!store.mcp_log_path().exists());
    use bangumi_view_logic::ai_access::audit::{ErrorKind, Operation, Record, Tool};
    store
        .append_mcp_log(&Record::new(
            1_796_365_925_000,
            Some("Example Client"),
            Operation::Call,
            Some(Tool::SetEpisodeStatus),
            std::time::Duration::from_millis(12),
            Some(ErrorKind::WriteDisabled),
        ))
        .unwrap();
    let result = run_job(&service, Job::McpAccess);
    assert!(matches!(&result, JobResult::McpAccess(Some(activity))
        if activity.outcome == bangumi_view_logic::ai_access::Outcome::Denied
            && activity.client.as_deref() == Some("Example Client")));
    assert_eq!(apply_result(&mut app, result.clone()), [Effect::Notify]);
    assert!(apply_result(&mut app, result).is_empty());
    assert_eq!(
        reduce(&mut app, Action::OpenMcpLogFolder),
        [Effect::OpenMcpLogFolder]
    );
    let effects = reduce(&mut app, Action::ToggleMcpLog);
    assert!(!jobs_of(&effects).contains(&Job::McpAccess));
}

#[test]
fn opening_the_settings_page_lists_the_graphics_adapters() {
    // Every way into 设置 lands in `goto`'s settings arm: the nav rail's
    // `Navigate` (back/forward included) and the `OpenSettings` shortcut.
    // Each arrival lists the adapters exactly once — the rendering GPU row
    // stays 自动-only if this job never runs.
    let mut app = demo_app();
    for action in [Action::Navigate(Page::Settings), Action::OpenSettings] {
        let effects = reduce(&mut app, action);
        assert_eq!(
            jobs_of(&effects)
                .iter()
                .filter(|job| **job == Job::ListGraphicsAdapters)
                .count(),
            1
        );
    }
}

#[test]
fn quick_status_creates_update_job() {
    let mut app = demo_app();
    let effects = reduce(
        &mut app,
        Action::QuickCollectionStatus(1, CollectionStatusType::Wish),
    );
    assert!(matches!(
        jobs_of(&effects).first(),
        Some(Job::UpdateCollection(1, CollectionStatusType::Wish, ..))
    ));
}

// Updating a single entry through the editor or status menu.

/// The demo set: 在看（24）shows subjects 1, 2; 看过（137）shows 3, 6 —
/// the headers carry the server's whole-collection counts, the lists the
/// visible page.
#[test]
fn returning_from_search_or_chapters_shows_the_new_watching_card() {
    for action in [Action::Navigate(Page::Search), Action::OpenSubject(3)] {
        let mut app = demo_app();
        let handle = app.service.clone();
        let effects = reduce(&mut app, action);
        drain(&handle, &mut app, effects);
        assert!(app.progress.items.iter().all(|i| i.subject_id != 3));
        let effects = reduce(
            &mut app,
            Action::QuickCollectionStatus(3, CollectionStatusType::Do),
        );
        drain(&handle, &mut app, effects);
        let effects = reduce(&mut app, Action::Back);
        assert_eq!(app.page, Page::Progress);
        assert!(jobs_of(&effects).is_empty());
        let cards = app
            .progress
            .items
            .iter()
            .filter(|i| i.subject_id == 3)
            .collect::<Vec<_>>();
        assert_eq!(cards.len(), 1);
        assert!(cards[0].eps.is_some());
    }
}

#[test]
fn external_writes_follow_the_account_and_do_not_replay_a_write() {
    use bangumi_app::protocol::{AccountChange, Change};
    let mut app = demo_app();
    let handle = app.service.clone();
    let effects = reduce(&mut app, Action::OpenSubject(1));
    drain(&handle, &mut app, effects);
    let mut event = AccountChange {
        user_id: 2,
        subject_id: 1,
        change: Change::Episode {
            id: 1024,
            status: EpStatusType::Watched,
        },
    };
    assert!(reduce(&mut app, Action::ExternalChange(event)).is_empty());
    let count = |app: &App| {
        app.progress
            .items
            .iter()
            .find(|i| i.subject_id == 1)
            .unwrap()
            .watched_eps_count()
    };
    assert_eq!(count(&app), 23);
    event.user_id = 1;
    assert!(jobs_of(&reduce(&mut app, Action::ExternalChange(event))).is_empty());
    assert_eq!(count(&app), 24);
    assert!(app.episode.progress.eps.iter().any(|e| e.id == 1024));
    assert!(matches!(app.modal, ModalKind::None));
    event.change = Change::Episode {
        id: 1024,
        status: EpStatusType::Remove,
    };
    reduce(&mut app, Action::ExternalChange(event));
    assert_eq!(count(&app), 23);
    assert!(app.episode.progress.eps.iter().all(|e| e.id != 1024));
}

#[test]
fn an_external_collection_updates_marks_but_cannot_seed_an_incomplete_editor() {
    use bangumi_app::protocol::{AccountChange, Change};
    let mut app = offline_demo_app_landing(Page::Calendar);
    let handle = app.service.clone();
    for action in [Action::Navigate(Page::Collection), Action::OpenSubject(1)] {
        let effects = reduce(&mut app, action);
        drain(&handle, &mut app, effects);
    }
    let event = AccountChange {
        user_id: 1,
        subject_id: 1,
        change: Change::Collection {
            kind: SubjectType::Anime,
            status: CollectionStatusType::Wish,
            rating: 7,
            chapters: 0,
            volumes: 0,
        },
    };
    reduce(&mut app, Action::ExternalChange(event));
    let entry = app.episode.collection_status.as_ref().unwrap();
    assert_eq!(entry.rating, 7);
    assert_eq!(entry.status.status_type(), Some(CollectionStatusType::Wish));
    assert!(app.progress.items.iter().all(|i| i.subject_id != 1));
    assert!(calendar_marks(&app).contains(&(1, Some(CollectionStatusType::Wish))));
    let jobs = jobs_of(&reduce(&mut app, Action::EditCollectionOpen(1)));
    assert!(jobs.contains(&Job::LoadSubjectStatus(1)));
    assert!(jobs_of(&reduce(&mut app, Action::EditSubmit)).is_empty());
    apply_result(&mut app, JobResult::SubjectStatus(1, None));
    assert!(matches!(app.modal, ModalKind::None));
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Collection);
    assert!(app.collection.groups.iter().any(|g| g.status.status_type()
        == Some(CollectionStatusType::Wish)
        && g.items.iter().any(|item| item.subject_id == 1)));
}

#[test]
fn a_late_pull_or_card_cannot_undo_an_external_edit() {
    use bangumi_app::protocol::{AccountChange, Change};
    let mut app = demo_app();
    let handle = app.service.clone();
    let change = |status| {
        Action::ExternalChange(AccountChange {
            user_id: 1,
            subject_id: 3,
            change: Change::Collection {
                kind: SubjectType::Anime,
                status,
                rating: 8,
                chapters: 0,
                volumes: 0,
            },
        })
    };
    app.progress.loading = true;
    let actions = reduce(&mut app, change(CollectionStatusType::Do));
    assert_eq!(jobs_of(&actions), [Job::SyncCard(3)]);
    let card = run_job(&handle.service(), Job::SyncCard(3));
    let stale = run_job(&handle.service(), Job::RefreshProgress);
    apply_result(&mut app, stale);
    assert!(app.progress.items.iter().any(|i| i.subject_id == 3));
    reduce(&mut app, change(CollectionStatusType::Wish));
    apply_result(&mut app, card);
    assert!(app.progress.items.iter().all(|i| i.subject_id != 3));
}

#[test]
fn a_collection_edit_moves_the_entry_between_the_groups() {
    let mut app = demo_app();
    let handle = app.service.clone();
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    drain(&handle, &mut app, effects);
    assert_eq!(
        app.collection.groups.len(),
        2,
        "the demo answers 在看 → 看过"
    );

    // The editor dialog marks subject 1 (在看) as 看过 and saves.
    let effects = reduce(&mut app, Action::EditCollectionOpen(1));
    drain(&handle, &mut app, effects);
    reduce(&mut app, Action::EditStatus(CollectionStatusType::Collect));
    let effects = reduce(&mut app, Action::EditSubmit);
    drain(&handle, &mut app, effects);
    assert!(
        matches!(app.modal, ModalKind::None),
        "the dialog closes on success"
    );

    let groups = &app.collection.groups;
    assert_eq!(groups.len(), 2, "no group is added or reordered");
    assert_eq!(
        groups[0].status.status_type(),
        Some(CollectionStatusType::Do)
    );
    assert_eq!(
        groups[1].status.status_type(),
        Some(CollectionStatusType::Collect)
    );
    let ids = |g: &CollectionGroup| g.items.iter().map(|i| i.subject_id).collect::<Vec<_>>();
    assert_eq!(ids(&groups[0]), vec![2], "the entry leaves the old group");
    assert_eq!(
        ids(&groups[1]),
        vec![1, 3, 6],
        "the entry lands at the head of the target group"
    );
    // The headers keep the server's counts and step ±1 locally (24→23,
    // 137→138) until the next pull replaces the list.
    assert_eq!(groups[0].count, 23);
    assert_eq!(groups[1].count, 138);
}

/// Remove groups with no visible rows even when the server total is larger.
#[test]
fn quick_menu_move_drops_an_emptied_group() {
    let mut app = demo_app();
    let handle = app.service.clone();
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    drain(&handle, &mut app, effects);
    for id in [1, 2] {
        let effects = reduce(
            &mut app,
            Action::QuickCollectionStatus(id, CollectionStatusType::Wish),
        );
        drain(&handle, &mut app, effects);
    }
    let groups = &app.collection.groups;
    assert_eq!(
        groups.len(),
        2,
        "在看's page ran out and the group left the screen"
    );
    assert_eq!(
        groups[0].status.status_type(),
        Some(CollectionStatusType::Collect)
    );
    assert_eq!(
        groups[1].status.status_type(),
        Some(CollectionStatusType::Wish)
    );
    assert_eq!(
        groups[1]
            .items
            .iter()
            .map(|i| i.subject_id)
            .collect::<Vec<_>>(),
        vec![2, 1],
        "a missing group is appended at the end and fills from the head"
    );
    assert_eq!(groups[1].count, 2);
}

#[test]
fn batch_seen_selects_unmarked_prefix() {
    let mut app = demo_app();
    // Episode 1 of subject 1 has 23 of 24 watched in the demo data.
    reduce(&mut app, Action::OpenSubject(1));
    for effect in jobs_of(&reduce(&mut app, Action::Navigate(Page::Episode))) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    let ep_id = 1000 + 24;
    let effects = reduce(&mut app, Action::BatchSeen(ep_id));
    match jobs_of(&effects).first() {
        Some(Job::SetEpStatusBatch(anchor, ids)) => {
            assert_eq!(*anchor, ep_id);
            assert_eq!(ids, &vec![ep_id]);
        }
        other => panic!("unexpected job: {other:?}"),
    }
}

#[test]
fn settings_dependencies_are_enforced() {
    let mut app = demo_app();
    // Disabling bangumi-data clears dependent switches (the notification
    // switches are gone with the notification feature).
    reduce(&mut app, Action::ToggleUseBangumiData);
    assert!(!app.settings.use_bangumi_data_air_time);
    assert!(!app.settings.use_bangumi_data_air_sites);
}

#[test]
fn ep_status_result_updates_episode_state() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSubject(1));
    for effect in jobs_of(&reduce(&mut app, Action::Navigate(Page::Episode))) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    apply_result(
        &mut app,
        JobResult::EpStatusDone(1024, EpStatusType::Watched),
    );
    assert!(
        app.episode
            .progress
            .eps
            .iter()
            .any(|e| e.id == 1024 && e.status.id == EpStatusType::Watched)
    );
}

#[test]
fn ep_status_keeps_the_flyout_open_while_saving() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSubject(1));
    for effect in jobs_of(&reduce(&mut app, Action::Navigate(Page::Episode))) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    reduce(&mut app, Action::OpenEpisodePanel(400., 1005));
    assert!(matches!(&app.modal, ModalKind::EpisodePop(pop) if pop.ep.id == 1005));
    let effects = reduce(&mut app, Action::SetEpStatus(1005, EpStatusType::Watched));
    // The flyout stays open with its spinner up while the job is queued.
    assert!(matches!(&app.modal, ModalKind::EpisodePop(pop) if pop.loading));
    assert_eq!(jobs_of(&effects).len(), 1);
}

#[test]
fn ep_status_done_updates_the_open_flyout() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSubject(1));
    for effect in jobs_of(&reduce(&mut app, Action::Navigate(Page::Episode))) {
        let result = run_job(&app.service.service(), effect);
        apply_result(&mut app, result);
    }
    reduce(&mut app, Action::OpenEpisodePanel(400., 1005));
    reduce(&mut app, Action::SetEpStatus(1005, EpStatusType::Queue));
    apply_result(&mut app, JobResult::EpStatusDone(1005, EpStatusType::Queue));
    // The panel's copy follows the save and the spinner goes away.
    assert!(matches!(
        &app.modal,
        ModalKind::EpisodePop(pop)
            if !pop.loading && pop.ep.ep_status == EpStatusType::Queue
    ));
}

#[test]
fn job_pipeline_updates_calendar() {
    let mut app = demo_app();
    let result = run_job(&app.service.service(), Job::LoadCalendar);
    apply_result(&mut app, result);
    assert_eq!(app.calendar.groups.len(), 7);
    // Groups start at today's weekday.
    let today = bangumi_view_logic::format::weekday_of_iso(
        &bangumi_view_logic::format::format_js_date(bangumi_app::service::now_seconds()),
    );
    assert_eq!(app.calendar.groups[0].weekday.id, today);
}

// Submenu hover bounds (Argus `menus.rs:926-955, 1391-1396`).

/// The hover generation a queued `MenuHoverOpen` for `path` carries.
fn scheduled_epoch(effects: &[Effect], path: &[usize]) -> u64 {
    effects
        .iter()
        .find_map(|effect| match effect {
            Effect::After(_, Action::MenuHoverOpen(scheduled, epoch))
                if scheduled.as_slice() == path =>
            {
                Some(*epoch)
            }
            _ => None,
        })
        .expect("the hover should queue a submenu timer")
}

fn submenu_owner(app: &App) -> Option<usize> {
    app.menu
        .as_ref()
        .and_then(|menu| menu.sub.as_ref())
        .map(|sub| sub.owner)
}

/// Isolate hover behaviour with a submenu owner and one ordinary row.
fn submenu_fixture(app: &mut App) {
    let items = vec![
        MenuItem::parent(
            "owner",
            vec![
                MenuItem::item("child-a", Action::Refresh),
                MenuItem::item("child-b", Action::Refresh),
            ],
        ),
        MenuItem::item("plain", Action::Refresh),
    ];
    app.menu = Some(PopupMenu::open((100., 40.), None, items));
}

#[test]
fn submenu_survives_the_gap_and_the_sub_rows() {
    let mut app = demo_app();
    submenu_fixture(&mut app);
    // Hovering the owner entry opens its submenu once the delay elapses.
    let effects = reduce(&mut app, Action::MenuHover(vec![0]));
    let epoch = scheduled_epoch(&effects, &[0]);
    reduce(&mut app, Action::MenuHoverOpen(vec![0], epoch));
    assert_eq!(submenu_owner(&app), Some(0));
    // Moving off the owner through the gap and onto a submenu row queues
    // nothing, so a normal-speed move never loses the open submenu.
    assert!(reduce(&mut app, Action::MenuHover(Vec::new())).is_empty());
    assert!(reduce(&mut app, Action::MenuHover(vec![0, 1])).is_empty());
    assert_eq!(submenu_owner(&app), Some(0));
}

#[test]
fn reaching_the_submenu_supersedes_a_pending_close() {
    let mut app = demo_app();
    submenu_fixture(&mut app);
    let effects = reduce(&mut app, Action::MenuHover(vec![0]));
    let epoch = scheduled_epoch(&effects, &[0]);
    reduce(&mut app, Action::MenuHoverOpen(vec![0], epoch));
    // Crossing the plain entry queues the close…
    let effects = reduce(&mut app, Action::MenuHover(vec![1]));
    let stale = scheduled_epoch(&effects, &[1]);
    // …but reaching the submenu surface supersedes it.
    reduce(&mut app, Action::MenuHoverInterrupt);
    reduce(&mut app, Action::MenuHoverOpen(vec![1], stale));
    assert_eq!(submenu_owner(&app), Some(0));
}

#[test]
fn hover_on_a_plain_entry_closes_the_submenu_after_the_delay() {
    let mut app = demo_app();
    submenu_fixture(&mut app);
    let effects = reduce(&mut app, Action::MenuHover(vec![0]));
    let epoch = scheduled_epoch(&effects, &[0]);
    reduce(&mut app, Action::MenuHoverOpen(vec![0], epoch));
    assert_eq!(submenu_owner(&app), Some(0));
    let effects = reduce(&mut app, Action::MenuHover(vec![1]));
    let epoch = scheduled_epoch(&effects, &[1]);
    reduce(&mut app, Action::MenuHoverOpen(vec![1], epoch));
    assert_eq!(submenu_owner(&app), None);
}

// Dialog presence is keyed to the panel.

#[test]
fn panel_state_changes_keep_the_dialog_presence_key() {
    let mut app = demo_app();
    reduce(&mut app, Action::EditCollectionOpen(1));
    let key = app.modal.presence_key();
    // Status/privacy/rating/comment edits stay inside the same panel: the
    // entrance clock belongs to the panel identity and must not restart.
    reduce(&mut app, Action::EditStatus(CollectionStatusType::Collect));
    reduce(&mut app, Action::EditPrivacy(true));
    reduce(&mut app, Action::EditRating(8));
    reduce(&mut app, Action::EditComment("demo".into()));
    assert_eq!(app.modal.presence_key(), key);
    // Another subject is another panel and enters again.
    reduce(&mut app, Action::CloseModal);
    reduce(&mut app, Action::EditCollectionOpen(2));
    assert_ne!(app.modal.presence_key(), key);
}

#[test]
fn theme_and_nav_position_picks_take_effect() {
    let mut app = demo_app();
    reduce(&mut app, Action::ThemeMode("dark"));
    assert_eq!(app.settings.theme_mode, "dark");
    assert!(app.settings.theme_dark(false));
    reduce(&mut app, Action::SetNavTop);
    assert!(!app.prefs.nav_on_side());
    reduce(&mut app, Action::SetNavSide);
    assert!(app.prefs.nav_on_side());
}

#[test]
fn resize_dismisses_anchored_menus_without_applying_choices_or_closing_dialogs() {
    use bangumi_native::actions::SelectKind;
    use bangumi_native::reduce::update_viewport;
    let mut app = demo_app();
    let (w, h) = app.window_size;
    reduce(&mut app, Action::OpenMoreMenu(100., 100., false));
    reduce(&mut app, Action::MenuKey("right"));
    assert!(!update_viewport(&mut app, (w, h)));
    assert!(app.menu.as_ref().unwrap().sub.is_some());
    assert!(update_viewport(&mut app, (w - 1., h)));
    assert!(app.menu.is_none());

    reduce(&mut app, Action::OpenCollectionMenu(10., 10., 42));
    assert!(app.menu.is_some());
    assert!(update_viewport(&mut app, (w - 1., h + 1.)));
    assert!(app.menu.is_none());

    reduce(&mut app, Action::OpenShareMenu);
    assert!(app.share_menu_open);
    update_viewport(&mut app, (w, h));
    assert!(!app.share_menu_open);

    let filter = app.progress.filter;
    reduce(
        &mut app,
        Action::OpenSelectMenu(SelectKind::ProgressFilter, 50.),
    );
    reduce(&mut app, Action::SelectKey("down"));
    assert!(app.select.is_some());
    update_viewport(&mut app, (w, h + 1.));
    assert!(app.select.is_none() && app.select_leaving.is_none());
    assert_eq!(app.progress.filter, filter);

    reduce(
        &mut app,
        Action::OpenSelectMenu(SelectKind::ProgressFilter, 50.),
    );
    reduce(&mut app, Action::CloseSelect);
    assert!(app.select_leaving.is_some());
    app.modal = ModalKind::LogoutConfirm;
    update_viewport(&mut app, (w, h));
    assert!(app.select_leaving.is_none());
    assert!(matches!(app.modal, ModalKind::LogoutConfirm));
}

#[test]
fn select_ownership_follows_page_and_dialog_transitions() {
    use bangumi_native::actions::SelectKind;
    let mut app = demo_app_landing(Page::Settings);
    let open = || Action::OpenSelectMenu(SelectKind::ProgressOrder, 48.);
    let original = app.settings.order_by_air_time;
    reduce(&mut app, open());
    assert!(app.select.is_some());
    reduce(&mut app, Action::LogoutConfirm);
    assert!(app.select.is_none());
    reduce(&mut app, Action::SelectPick(usize::from(original)));
    assert_eq!(app.settings.order_by_air_time, original);

    reduce(&mut app, open());
    reduce(&mut app, Action::CloseSelect);
    assert!(app.select_leaving.is_some());
    reduce(&mut app, Action::CloseModal);
    assert!(app.select.is_none() && app.select_leaving.is_none());
}

#[test]
fn more_menu_without_page_controls_leads_with_the_nav_position_choice() {
    let mut app = demo_app_landing(Page::Search);
    reduce(&mut app, Action::OpenMoreMenu(100., 100., false));
    let items = &app.menu.as_ref().expect("the More menu is open").items;
    assert_eq!(items.len(), 6);
    assert_eq!(items[0].children.len(), 2);
    assert_eq!(items[0].label, bangumi_core::tr!("shell.nav.positionMenu"));
    assert_eq!(
        items[1].label,
        bangumi_core::tr!("settings.appearance.coverShape")
    );
    assert_eq!(items[1].children.len(), 2);
    assert!(items[1].children[0].checked, "square is the default shape");
    assert!(items[2].separator);
    assert_eq!(items[3].label, Page::User.title());
    assert_eq!(items[4].label, Page::Settings.title());
    assert_eq!(items[5].label, Page::About.title());
    // The submenu's 顶部导航 entry is addressed as [owner, index] and the
    // click lands on the nav-position switch.
    reduce(&mut app, Action::MenuClick(vec![0, 1]));
    assert!(!app.prefs.nav_on_side());
    // The cover-shape submenu reuses the settings page's Action: choosing
    // 长方形 writes the same preference the segmented pick does.
    reduce(&mut app, Action::MenuClick(vec![1, 1]));
    assert!(app.prefs.cover_shape_portrait());
}

#[test]
fn progress_order_menu_and_settings_share_one_persistent_choice() {
    use bangumi_native::actions::SelectKind;

    let mut app = demo_app();
    // Make a book the most recent edit so the two orders differ.
    let book = app.progress.items.last_mut().unwrap();
    assert_eq!(book.kind, SubjectType::Book);
    book.last_touch = i64::MAX;
    let pending = JobResult::Progress {
        items: app.progress.items.clone(),
        order_by_air_time: true,
    };

    reduce(&mut app, Action::OpenMoreMenu(100., 100., false));
    let items = &app.menu.as_ref().unwrap().items;
    assert_eq!(items[0].label, "排序");
    assert!(items[1].separator);
    let choices = &items[0].children;
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[0].label, "放送时间");
    assert_eq!(choices[1].label, "修改时间");
    assert!(choices.iter().all(|choice| choice.stay));
    assert!(choices[0].checked && !choices[1].checked);
    for key in ["right", "down", "enter"] {
        let effects = reduce(&mut app, Action::MenuKey(key));
        assert!(jobs_of(&effects).is_empty());
    }
    let choices = &app.menu.as_ref().unwrap().items[0].children;
    assert!(!choices[0].checked && choices[1].checked);
    reduce(&mut app, Action::CloseMenu);
    assert!(!app.settings.order_by_air_time);
    let restarted = App::new(app.service.clone());
    assert!(!restarted.settings.order_by_air_time);
    assert_eq!(app.progress.items[0].kind, SubjectType::Book);

    apply_result(&mut app, pending);
    assert_eq!(app.progress.items[0].kind, SubjectType::Book);
    reduce(&mut app, Action::OpenMoreMenu(100., 100., true));
    let choices = &app.menu.as_ref().unwrap().items[1].children;
    assert!(!choices[0].checked && choices[1].checked);
    reduce(&mut app, Action::MenuClick(vec![1, 1]));
    let choices = &app.menu.as_ref().unwrap().items[1].children;
    assert!(!choices[0].checked && choices[1].checked);
    reduce(&mut app, Action::CloseMenu);
    assert!(!app.settings.order_by_air_time);

    reduce(&mut app, Action::Navigate(Page::Settings));
    reduce(
        &mut app,
        Action::OpenSelectMenu(SelectKind::ProgressOrder, 0.),
    );
    let open = app.select.as_ref().unwrap();
    assert_eq!(open.selected, Some(1));
    assert_eq!(open.active, 1);
    assert_eq!(open.options[0].0, "放送时间");
    assert_eq!(open.options[1].0, "修改时间");
    reduce(&mut app, Action::SelectKey("up"));
    let effects = reduce(&mut app, Action::SelectKey("enter"));
    assert!(jobs_of(&effects).is_empty());
    assert!(app.select.is_none());
    assert!(App::new(app.service.clone()).settings.order_by_air_time);
    assert_eq!(app.progress.items.last().unwrap().kind, SubjectType::Book);
    reduce(&mut app, Action::Navigate(Page::Progress));
    reduce(&mut app, Action::OpenMoreMenu(100., 100., false));
    let choices = &app.menu.as_ref().unwrap().items[0].children;
    assert!(choices[0].checked && !choices[1].checked);
}

#[test]
fn folded_more_menu_puts_page_filters_first() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenMoreMenu(100., 100., true));
    let items = &app.menu.as_ref().expect("the More menu is open").items;
    assert_eq!(items.len(), 9);
    assert_eq!(items[0].label, bangumi_core::tr!("actions.menu.category"));
    assert_eq!(items[0].children.len(), 4);
    assert!(items[0].children[0].checked);
    assert_eq!(items[1].label, "排序");
    assert!(items[2].separator);
    assert_eq!(items[3].label, bangumi_core::tr!("shell.nav.positionMenu"));
    // Its children are the same local filter choices the page-bar select
    // offers; picking 书籍 applies it.
    reduce(&mut app, Action::MenuClick(vec![0, 1]));
    assert_eq!(
        app.progress.filter,
        bangumi_view_logic::watch::ProgressFilter::Book
    );
}

#[test]
fn top_mode_more_pages_open_temporary_tabs() {
    let mut app = demo_app();
    reduce(&mut app, Action::SetNavTop);
    reduce(&mut app, Action::Navigate(Page::User));
    assert_eq!(app.temp_tab(), Some(Page::User));
    reduce(&mut app, Action::Navigate(Page::Settings));
    assert_eq!(app.temp_tab(), Some(Page::Settings));
    // Back onto the previous temporary page resumes its tab; stepping out
    // to the ordinary Progress page closes it.
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::User);
    assert_eq!(app.temp_tab(), Some(Page::User));
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Progress);
    assert_eq!(app.temp_tab(), None);
    // In side mode the bottom group's page stays an ordinary page.
    reduce(&mut app, Action::SetNavSide);
    reduce(&mut app, Action::Navigate(Page::User));
    assert_eq!(app.temp_tab(), None);
}

#[test]
fn check_interval_box_commits_and_steps() {
    // Typed values clamp to 0–90. Stepping stops at each bound.
    let mut app = demo_app();
    reduce(&mut app, Action::DataInterval(30));
    assert_eq!(app.settings.bangumi_data_check_interval, 30);
    reduce(&mut app, Action::DataInterval(200));
    assert_eq!(app.settings.bangumi_data_check_interval, 90);
    reduce(&mut app, Action::DataIntervalSpin(false));
    assert_eq!(app.settings.bangumi_data_check_interval, 89);
    for _ in 0..200 {
        reduce(&mut app, Action::DataIntervalSpin(false));
    }
    assert_eq!(app.settings.bangumi_data_check_interval, 0);
    assert!(reduce(&mut app, Action::DataIntervalSpin(false)).is_empty());
}

#[test]
fn font_size_commits_and_steps() {
    // Invalid font sizes reset to the default. Stepping stops at the maximum.
    let mut app = demo_app();
    reduce(&mut app, Action::SetFontSize(16));
    assert_eq!(app.settings.font_size, 16);
    reduce(&mut app, Action::SetFontSize(25));
    assert_eq!(app.settings.font_size, 13);
    reduce(&mut app, Action::FontSizeSpin(true));
    assert_eq!(app.settings.font_size, 14);
    for _ in 0..40 {
        reduce(&mut app, Action::FontSizeSpin(true));
    }
    assert_eq!(app.settings.font_size, 20);
    assert!(reduce(&mut app, Action::FontSizeSpin(true)).is_empty());
}

// -- navigation history --------------------------------------

#[test]
fn back_retraces_the_path_one_page_at_a_time() {
    let (handle, mut app) = demo_app_with_service();
    // A detail step without a subject is refused and adds no history.
    reduce(&mut app, Action::OpenDetail);
    assert_eq!(app.page, Page::Progress);
    let effects = reduce(&mut app, Action::OpenSubject(2));
    drain(&handle, &mut app, effects);
    reduce(&mut app, Action::OpenDetail);
    assert_eq!(app.page, Page::Detail);
    reduce(&mut app, Action::OpenSubject(1));
    assert_eq!(app.page, Page::Episode);
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Detail);
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Episode);
    assert_eq!(app.episode.subject_id, 2);
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Progress);
    // The path is exhausted: another Back stands still.
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Progress);
}

#[test]
fn opening_a_subject_from_the_guest_calendar_steps_back_to_it() {
    // Regression (时间表 → 条目 → 返回): a guest boot lands on the calendar,
    // the very page the app starts on — no real navigation there. Opening
    // the subject from a schedule card must still record the calendar behind
    // it: the back arrow retraces instead of standing still on an empty
    // history.
    let mut app = guest_calendar_app();
    assert_eq!(app.page, Page::Calendar);
    reduce(&mut app, Action::OpenSubject(1));
    assert_eq!(app.page, Page::Episode);
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Calendar);
}

#[test]
fn detail_and_episode_step_back_from_wherever_they_opened() {
    // From any page, opening the subject page (章节) and then its detail
    // leaves the path back, one level at a time (the page bar's back arrow).
    for origin in [
        Page::Calendar,
        Page::Progress,
        Page::Collection,
        Page::Search,
    ] {
        let mut app = demo_app_landing(origin);
        reduce(&mut app, Action::OpenSubject(1));
        assert_eq!(app.page, Page::Episode);
        reduce(&mut app, Action::OpenDetail);
        assert_eq!(app.page, Page::Detail);
        reduce(&mut app, Action::Back);
        assert_eq!(app.page, Page::Episode);
        reduce(&mut app, Action::Back);
        assert_eq!(app.page, origin);
    }
}

#[test]
fn forward_replays_the_steps_back_over() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSubject(1));
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Progress);
    // The mouse forward button walks the step back over again.
    reduce(&mut app, Action::Forward);
    assert_eq!(app.page, Page::Episode);
    // Backing out and branching off drops the step forward.
    reduce(&mut app, Action::Back);
    reduce(&mut app, Action::Navigate(Page::Search));
    reduce(&mut app, Action::Forward);
    assert_eq!(app.page, Page::Search);
}

#[test]
fn open_search_records_where_it_came_from() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSearch);
    assert_eq!(app.page, Page::Search);
    // A plain page with history: the arrow (and the mouse back button)
    // retraces it, not just the temporary pages.
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Progress);
}

#[test]
fn stepping_out_of_a_temporary_page_closes_its_tab() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSubject(1));
    assert_eq!(app.temp_tab(), Some(Page::Episode));
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Progress);
    assert_eq!(app.temp_tab(), None);
}

#[test]
fn the_temporary_tab_follows_the_page_stepped_onto() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSubject(1));
    reduce(&mut app, Action::OpenDetail);
    assert_eq!(app.temp_tab(), Some(Page::Detail));
    // Back onto the episode page: its tab comes back, not Detail's.
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Episode);
    assert_eq!(app.temp_tab(), Some(Page::Episode));
}

#[test]
fn session_changes_clear_the_path_and_the_tab() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSubject(1));
    let user = match run_job(&app.service.service(), Job::Session) {
        JobResult::Session(user) => user,
        other => panic!("unexpected job result: {other:?}"),
    };
    apply_result(&mut app, JobResult::LoggedIn(user));
    assert_eq!(app.page, Page::Progress);
    assert_eq!(app.temp_tab(), None);
    // The path behind belongs to the login screen; Back stands still.
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Progress);
}

// -- cache-first loading ------------------------------------

/// A signed-in demo app after the startup loads, with the service handle to
/// run its jobs.
fn demo_app_with_service() -> (ServiceHandle, App) {
    let (handle, mut app) = demo_service();
    let user = run_job(&handle.service(), Job::Session);
    let mut effects = apply_result(&mut app, user);
    effects.extend(reduce(&mut app, Action::Navigate(Page::Progress)));
    drain(&handle, &mut app, effects);
    (handle, app)
}

#[test]
fn a_cache_hit_paints_the_subject_in_the_same_transition() {
    let (handle, mut app) = demo_app_with_service();
    // First visit: the load fills the cache (the job writes it back).
    let effects = reduce(&mut app, Action::OpenSubject(42));
    assert!(
        app.episode.subject.is_none(),
        "the fixture must start without this subject in the cache"
    );
    drain(&handle, &mut app, effects);
    assert!(app.episode.subject.is_some());

    // Leave, then re-enter: the cached record is on screen within the very
    // transition — before any job runs (no 「暂无条目」 flash).
    reduce(&mut app, Action::Navigate(Page::Search));
    let effects = reduce(&mut app, Action::OpenSubject(42));
    assert_eq!(app.episode.subject_id, 42);
    assert!(app.episode.subject.is_some(), "the cache hit flashed empty");
    assert!(
        app.episode.loading,
        "the background refresh is still running"
    );
    // ...and the network refresh rides along to update it afterwards.
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::LoadSubject(42)))
    );
}

#[test]
fn a_first_visit_shows_the_loading_state_not_the_empty_one() {
    let (_handle, mut app) = demo_app_with_service();
    let effects = reduce(&mut app, Action::OpenSubject(43));
    // Show a loading hint and disable commands until data arrives.
    assert!(app.episode.subject.is_none());
    assert!(
        app.episode.loading,
        "no load in flight: the page would draw 暂无条目"
    );
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::LoadSubject(43)))
    );
}

#[test]
fn back_restores_the_subject_of_that_instance() {
    let (handle, mut app) = demo_app_with_service();
    // Two subject instances, each with its own history entry.
    let effects = reduce(&mut app, Action::OpenSubject(42));
    drain(&handle, &mut app, effects);
    reduce(&mut app, Action::OpenDetail);
    let detail_two = app.detail.name.clone();
    reduce(&mut app, Action::Navigate(Page::Search));
    let effects = reduce(&mut app, Action::OpenSubject(43));
    drain(&handle, &mut app, effects);
    reduce(&mut app, Action::OpenDetail);

    // The path back: 详情(43) → 章节(43) → 搜索 → 详情(42), the earlier
    // instance's own subject restored from the cache.
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Episode);
    assert_eq!(app.episode.subject_id, 43);
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Search);
    let effects = reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Detail);
    assert_eq!(
        app.episode.subject_id, 42,
        "the step back landed on the wrong instance"
    );
    assert_eq!(app.detail.name, detail_two);
    // Back and Forward reuse the cached record without a request.
    assert!(
        jobs_of(&effects)
            .iter()
            .all(|j| !matches!(j, Job::LoadSubject(_))),
        "the restore refetched what the cache already had"
    );
}

#[test]
fn a_manual_refresh_reports_its_completion() {
    let (handle, mut app) = demo_app_with_service();
    app.toasts.clear();
    let effects = reduce(&mut app, Action::Refresh);
    assert!(
        app.manual_refresh,
        "the refresh button's load must be acknowledged"
    );
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::RefreshProgress))
    );
    drain(&handle, &mut app, effects);
    assert!(!app.manual_refresh);
    let done = bangumi_core::tr!("actions.refresh.done");
    assert!(
        app.toasts.iter().any(|toast| toast.message == done),
        "the refresh ended without its completion feedback"
    );
}

#[test]
fn an_automatic_page_load_stays_quiet() {
    let (handle, mut app) = demo_app_with_service();
    app.toasts.clear();
    let effects = reduce(&mut app, Action::OpenSubject(44));
    assert!(!app.manual_refresh);
    drain(&handle, &mut app, effects);
    assert!(
        app.toasts.is_empty(),
        "a page's own cache-first load must not announce itself"
    );
}

#[test]
fn cancelled_dialogs_ignore_queued_confirmations() {
    let (_, mut app) = demo_service();
    for (open, confirm) in [
        (Action::LogoutConfirm, Action::Logout),
        (Action::SitesOpen, Action::SitesSave),
    ] {
        reduce(&mut app, open);
        reduce(&mut app, Action::CloseModal);
        assert!(reduce(&mut app, confirm).is_empty());
        assert!(!app.loading);
    }
}

// Web login and redirect callback.

use bangumi_view_logic::login::{Failure, Phase};

/// The `state` nonce of the authorization URL one attempt sent out.
fn state_of(url: &str) -> String {
    url.split("state=")
        .nth(1)
        .map(|rest| rest.split('&').next().unwrap_or(rest).to_string())
        .unwrap_or_default()
}

#[test]
fn web_login_opens_the_authorization_page_and_exchanges_the_callback() {
    let (handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::StartLogin);
    let url = effects
        .iter()
        .find_map(|e| match e {
            Effect::OpenUrl(url) => Some(url.clone()),
            _ => None,
        })
        .expect("the sign-in button must hand the browser the authorization page");
    assert!(url.contains("client_id="), "missing client id: {url}");
    assert!(
        url.contains("response_type=code"),
        "missing response type: {url}"
    );
    assert_eq!(*app.login.phase(), Phase::Waiting);
    assert!(
        matches!(app.modal, ModalKind::Login),
        "the wait has a surface"
    );

    // The web page calls back at the registered redirect, code and state.
    let redirect = format!("{REDIRECT_URL}?code=code-1&state={}", state_of(&url));
    let effects = reduce(&mut app, Action::LoginRedirect(redirect));
    assert_eq!(jobs_of(&effects), vec![Job::LoginCode("code-1".into())]);
    assert_eq!(*app.login.phase(), Phase::Exchanging);

    // The exchange lands: token stored, session entered, dialog gone.
    drain(&handle, &mut app, effects);
    assert!(app.is_login(), "the token exchange must land the session");
    assert_eq!(app.page, Page::Progress);
    assert_eq!(app.modal, ModalKind::None);
}

#[test]
fn a_callback_from_another_attempt_is_refused() {
    let (_handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::StartLogin);
    assert!(matches!(*app.login.phase(), Phase::Waiting));
    drop(effects);
    let effects = reduce(
        &mut app,
        Action::LoginRedirect(format!("{REDIRECT_URL}?code=code-1&state=other")),
    );
    assert!(
        jobs_of(&effects).is_empty(),
        "a foreign state must never reach the token exchange"
    );
    assert_eq!(*app.login.phase(), Phase::Failed(Failure::Invalid));
    assert!(
        matches!(app.modal, ModalKind::Login),
        "the failure offers a retry"
    );
}

#[test]
fn a_denied_authorization_offers_retry_and_a_way_out() {
    let (_handle, mut app) = service_with(false);
    let _ = reduce(&mut app, Action::StartLogin);
    let effects = reduce(
        &mut app,
        Action::LoginRedirect(format!("{REDIRECT_URL}?error=access_denied")),
    );
    assert!(jobs_of(&effects).is_empty());
    assert_eq!(*app.login.phase(), Phase::Failed(Failure::Denied));
    assert!(matches!(app.modal, ModalKind::Login));

    let effects = reduce(&mut app, Action::LoginCancel);
    assert_eq!(*app.login.phase(), Phase::Idle);
    assert_eq!(app.modal, ModalKind::None);
    assert!(effects.iter().all(|e| !matches!(e, Effect::Run(_))));
}

#[test]
fn a_failed_exchange_keeps_the_dialog_in_retry() {
    let (_handle, mut app) = service_with(false);
    let _ = reduce(&mut app, Action::StartLogin);
    let _ = reduce(
        &mut app,
        Action::LoginRedirect(format!("{REDIRECT_URL}?code=code-1")),
    );
    let effects = apply_result(&mut app, JobResult::LoginFailed("无法登录。占位".into()));
    assert_eq!(*app.login.phase(), Phase::Failed(Failure::Exchange));
    assert!(matches!(app.modal, ModalKind::Login));
    assert!(effects.iter().any(|e| matches!(e, Effect::Toast(..))));
}

#[test]
fn a_mid_session_callback_warns_instead_of_switching_accounts() {
    // Switching accounts requires logout before another code exchange.
    let mut app = demo_app();
    let effects = reduce(
        &mut app,
        Action::LoginRedirect(format!("{REDIRECT_URL}?code=code-1&state=n")),
    );
    assert!(jobs_of(&effects).is_empty());
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Toast(_, bangumi_native::state::NotifyType::Warn)))
    );
}

#[test]
fn demo_login_poses_the_wait_without_opening_a_browser() {
    let mut app = demo_app();
    let effects = reduce(&mut app, Action::StartLogin);
    assert!(
        effects.iter().all(|e| !matches!(e, Effect::OpenUrl(_))),
        "demo stays offline: no browser"
    );
    assert_eq!(*app.login.phase(), Phase::Waiting);
    assert!(matches!(app.modal, ModalKind::Login));
}

// The Windows delivery path: the browser starts the scheme handler as a fresh
// process with an empty LoginFlow, so the attempt's CSRF state is parked on
// disk and restored there before the redirect is folded.

fn authorization_url(effects: &[Effect]) -> String {
    effects
        .iter()
        .find_map(|e| match e {
            Effect::OpenUrl(url) => Some(url.clone()),
            _ => None,
        })
        .expect("StartLogin opens the authorization page")
}

#[test]
fn a_callback_in_a_fresh_process_is_checked_against_the_parked_attempt() {
    let (handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::StartLogin);
    let url = authorization_url(&effects);
    let redirect = format!("{REDIRECT_URL}?code=code-1&state={}", state_of(&url));
    assert!(
        handle
            .read(|s| bangumi_app::protocol::pending_login(s.store().dir()))
            .is_some(),
        "StartLogin parks the CSRF state for the callback process"
    );

    // A fresh process on the same data directory: no in-memory attempt.
    let mut fresh = App::new(handle.clone());
    assert_eq!(*fresh.login.phase(), Phase::Idle);
    let effects = reduce(&mut fresh, Action::LoginRedirect(redirect));
    assert_eq!(jobs_of(&effects), vec![Job::LoginCode("code-1".into())]);
    assert_eq!(*fresh.login.phase(), Phase::Exchanging);
    assert!(
        handle
            .read(|s| bangumi_app::protocol::pending_login(s.store().dir()))
            .is_none(),
        "the parked attempt is spent once its code is on the way"
    );
}

#[test]
fn a_forged_callback_in_a_fresh_process_is_refused() {
    let (handle, mut app) = service_with(false);
    let _ = reduce(&mut app, Action::StartLogin);

    let mut fresh = App::new(handle.clone());
    let effects = reduce(
        &mut fresh,
        Action::LoginRedirect(format!("{REDIRECT_URL}?code=code-1&state=not-the-attempt")),
    );
    assert!(
        jobs_of(&effects).is_empty(),
        "a state no attempt asked for must never reach the exchange"
    );
    assert_eq!(*fresh.login.phase(), Phase::Failed(Failure::Invalid));
    assert!(matches!(fresh.modal, ModalKind::Login));
}

#[test]
fn a_refused_callback_does_not_destroy_the_attempt() {
    let (handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::StartLogin);
    let url = authorization_url(&effects);
    let genuine = format!("{REDIRECT_URL}?code=code-1&state={}", state_of(&url));
    let _ = reduce(
        &mut app,
        Action::LoginRedirect(format!("{REDIRECT_URL}?code=bad&state=forged")),
    );
    assert_eq!(*app.login.phase(), Phase::Failed(Failure::Invalid));
    assert!(
        handle
            .read(|s| bangumi_app::protocol::pending_login(s.store().dir()))
            .is_some(),
        "a refused redirect leaves the parked attempt in place"
    );
    // The callback the browser was actually sent still completes the login.
    let effects = reduce(&mut app, Action::LoginRedirect(genuine));
    assert_eq!(jobs_of(&effects), vec![Job::LoginCode("code-1".into())]);
}

#[test]
fn a_callback_without_any_attempt_is_refused() {
    let (_handle, mut app) = service_with(false);
    let effects = reduce(
        &mut app,
        Action::LoginRedirect(format!("{REDIRECT_URL}?code=code-1&state=n1")),
    );
    assert!(
        jobs_of(&effects).is_empty(),
        "nothing asked for this code, so it is not exchanged"
    );
    assert_eq!(*app.login.phase(), Phase::Failed(Failure::Invalid));
}

// Page loads and canonical subject IDs.

#[test]
fn a_page_pulls_only_on_its_first_open_and_back_never_pulls() {
    // Revisiting a populated calendar reuses its data.
    let (handle, mut app) = demo_service();
    // The boot landing pulls the schedule…
    let effects = reduce(&mut app, Action::Navigate(Page::Calendar));
    assert!(
        jobs_of(&effects).contains(&Job::LoadCalendar),
        "the first open pulls the schedule"
    );
    drain(&handle, &mut app, effects);
    // …a step away and a Back return without touching the network.
    reduce(&mut app, Action::OpenSearch);
    let effects = reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Calendar);
    assert!(
        jobs_of(&effects).is_empty(),
        "Back re-opens the pulled schedule without a load"
    );
    // A fresh step onto the pulled page re-opens it just the same.
    reduce(&mut app, Action::OpenSearch);
    let effects = reduce(&mut app, Action::Navigate(Page::Calendar));
    assert!(
        jobs_of(&effects).is_empty(),
        "the pulled schedule needs no reload on a fresh step"
    );
}

#[test]
fn a_back_step_never_pulls_not_even_before_the_first_load_landed() {
    // Recovery is explicit through refresh. Back does not start another calendar request.
    let (handle, mut app) = demo_service();
    let effects = reduce(&mut app, Action::Navigate(Page::Calendar));
    let pending: Vec<Effect> = jobs_of(&effects).into_iter().map(Effect::Run).collect();
    reduce(&mut app, Action::OpenSearch);
    let effects = reduce(&mut app, Action::Back);
    assert!(jobs_of(&effects).is_empty(), "Back pulls nothing");
    // The pending load lands and marks the set pulled for good.
    drain(&handle, &mut app, pending);
    reduce(&mut app, Action::OpenSearch);
    let effects = reduce(&mut app, Action::Navigate(Page::Calendar));
    assert!(jobs_of(&effects).is_empty());
}

#[test]
fn a_manual_refresh_still_pulls() {
    // The refresh button is unconditional.
    let (handle, mut app) = demo_service();
    let effects = reduce(&mut app, Action::Navigate(Page::Calendar));
    drain(&handle, &mut app, effects);
    let effects = reduce(&mut app, Action::Refresh);
    assert!(jobs_of(&effects).contains(&Job::LoadCalendar));
}

#[test]
fn copy_and_share_quote_the_canonical_id_of_a_redirected_subject() {
    // Links must use the canonical ID returned after a merge redirect.
    let (handle, mut app) = demo_service();
    reduce(&mut app, Action::OpenSubject(9));
    let result = run_job(&handle.service(), Job::LoadSubject(1));
    let JobResult::Subject(_, mut record, progress) = result else {
        panic!("the demo serves a subject record");
    };
    // As a 301-redirected response would carry (the transport follows).
    record.base.id = 1000;
    apply_result(&mut app, JobResult::Subject(9, record, progress));
    assert_eq!(
        app.episode.subject_id, 9,
        "the instance keeps its requested id"
    );
    assert_eq!(
        app.episode.canonical_id, 1000,
        "the page state records the canonical id"
    );
    for (action, want) in [
        (Action::CopySubjectId, "1000".to_string()),
        (Action::ShareLink, "https://bgm.tv/subject/1000".to_string()),
        (
            Action::OpenSubjectWeb,
            "https://bgm.tv/subject/1000".to_string(),
        ),
    ] {
        let quoted = reduce(&mut app, action.clone())
            .into_iter()
            .find_map(|e| match e {
                Effect::Copy(text) => Some(text),
                Effect::OpenUrl(url) => Some(url),
                _ => None,
            });
        assert_eq!(
            quoted,
            Some(want.clone()),
            "{action:?} quotes the canonical id"
        );
    }
}

#[test]
fn copy_falls_back_to_the_requested_id_before_the_record_lands() {
    let mut app = demo_app();
    reduce(&mut app, Action::OpenSubject(9));
    // Before resolution, sharing stays disabled and the requested ID is retained.
    let effects = reduce(&mut app, Action::CopySubjectId);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Copy(text) if text == "9"))
    );
}

// ---------------------------------------------------------------------------
// Toast lifetime (an Error toast never expires)
// ---------------------------------------------------------------------------

#[test]
fn an_error_toast_waits_for_the_user() {
    use bangumi_native::state::NotifyType;
    let mut app = demo_app();
    app.toasts.clear();
    app.notify("boom", NotifyType::Error);
    app.notify("heads-up", NotifyType::Warn);
    let error_id = app
        .toasts
        .iter()
        .find(|t| t.kind == NotifyType::Error)
        .unwrap()
        .id;
    let warn_id = app
        .toasts
        .iter()
        .find(|t| t.kind == NotifyType::Warn)
        .unwrap()
        .id;
    // The warn carries its 2.5 s deadline; the error holds none at all.
    assert!(
        app.toasts
            .iter()
            .find(|t| t.id == warn_id)
            .unwrap()
            .expires
            .is_some(),
        "a warn must leave on its own 2.5 s"
    );
    assert!(
        app.toasts
            .iter()
            .find(|t| t.id == error_id)
            .unwrap()
            .expires
            .is_none(),
        "an error must not carry an auto-expiry"
    );
    // Time is up for the warn; the clock cannot touch the error.
    let past = std::time::Instant::now() - std::time::Duration::from_millis(1);
    for toast in &mut app.toasts {
        if toast.id == warn_id {
            toast.expires = Some(past);
        }
    }
    app.tick_toasts();
    assert!(
        app.toasts
            .iter()
            .find(|t| t.id == warn_id)
            .unwrap()
            .leaving
            .is_some(),
        "a warn must leave once its deadline passes"
    );
    assert!(
        app.toasts
            .iter()
            .find(|t| t.id == error_id)
            .unwrap()
            .leaving
            .is_none(),
        "an error must stay until the user closes it"
    );
    // Only the close button ends it (Argus `toasts.rs:361-368`), and the
    // element is dropped 170 ms into its exit fade.
    app.dismiss_toast(error_id);
    let past = std::time::Instant::now() - std::time::Duration::from_millis(200);
    for toast in &mut app.toasts {
        if toast.id == error_id {
            toast.leaving = Some(past);
        }
    }
    app.tick_toasts();
    assert!(
        app.toasts.iter().all(|t| t.id != error_id),
        "the dismissed error must clear after its exit"
    );
}

#[test]
fn the_toast_cap_evicts_a_notice_before_an_error() {
    use bangumi_native::state::NotifyType;
    let mut app = demo_app();
    app.toasts.clear();
    for i in 0..3 {
        app.notify(format!("e{i}"), NotifyType::Error);
    }
    app.notify("warn", NotifyType::Warn);
    app.notify("next", NotifyType::Message);
    // Five came and four stay (Argus `toasts.rs:135-155`); the warn goes
    // first — an error waits for its close button.
    let live: Vec<_> = app.toasts.iter().filter(|t| t.leaving.is_none()).collect();
    assert_eq!(live.len(), 4);
    assert_eq!(
        live.iter().filter(|t| t.kind == NotifyType::Error).count(),
        3
    );
    assert!(
        app.toasts
            .iter()
            .find(|t| t.message == "warn")
            .unwrap()
            .leaving
            .is_some(),
        "the cap must evict a self-leaving notice before an error"
    );
}

#[test]
fn the_toast_cap_still_trims_when_only_errors_remain() {
    use bangumi_native::state::NotifyType;
    let mut app = demo_app();
    app.toasts.clear();
    for i in 0..4 {
        app.notify(format!("e{i}"), NotifyType::Error);
    }
    app.notify("next", NotifyType::Message);
    // With nothing but errors to spare the cap still holds at four.
    let live: Vec<_> = app.toasts.iter().filter(|t| t.leaving.is_none()).collect();
    assert_eq!(live.len(), 4);
    assert!(
        app.toasts
            .iter()
            .find(|t| t.message == "e0")
            .unwrap()
            .leaving
            .is_some(),
        "the cap must hold even when the oldest is an error"
    );
}

// ---------------------------------------------------------------------------
// Refresh re-entrancy (repeat refresh presses fanned out concurrent loads)
// ---------------------------------------------------------------------------

#[test]
fn a_refresh_in_flight_swallows_the_repeat_press() {
    let (handle, mut app) = demo_app_with_service();
    let effects = reduce(&mut app, Action::Refresh);
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::RefreshProgress))
    );
    assert!(app.progress.loading);
    // The load is still running: the repeat press dispatches nothing.
    let repeat = reduce(&mut app, Action::Refresh);
    assert!(jobs_of(&repeat).is_empty(), "a second load raced the first");
    drain(&handle, &mut app, effects);
    assert!(!app.progress.loading);
    // Landed: the button refreshes again.
    let later = reduce(&mut app, Action::Refresh);
    assert!(
        jobs_of(&later)
            .iter()
            .any(|j| matches!(j, Job::RefreshProgress))
    );
}

#[test]
fn the_restore_load_and_the_first_open_share_one_pull() {
    let (handle, mut app) = demo_service();
    let mut effects = apply_result(&mut app, run_job(&handle.service(), Job::Session));
    effects.extend(reduce(&mut app, Action::Navigate(Page::Progress)));
    // The restore's pull is still in flight: neither the page's first open
    // nor the refresh button may start a second one — two loads could land
    // out of order and the older result would overwrite the newer.
    assert!(app.progress.loading);
    assert_eq!(
        jobs_of(&effects).len(),
        1,
        "the startup paths started duplicate loads"
    );
    let repeat = reduce(&mut app, Action::Refresh);
    assert!(jobs_of(&repeat).is_empty());
    assert!(
        !app.manual_refresh,
        "a dropped press must not claim completion feedback"
    );
    drain(&handle, &mut app, effects);
    assert!(!app.progress.loading);
    assert!(!app.progress.items.is_empty());
}

#[test]
fn a_late_startup_profile_reuses_the_first_progress_request() {
    for cached in [false, true] {
        let (handle, mut app) = demo_service();
        if cached {
            // Simulate a previous launch without landing a pull in this app.
            run_job(&handle.service(), Job::RefreshProgress);
        }
        let profile = run_job(&handle.service(), Job::Session);
        let opening = reduce(&mut app, Action::Navigate(Page::Progress));
        assert_eq!(!app.progress.items.is_empty(), cached);
        assert_eq!(jobs_of(&opening), [Job::RefreshProgress]);
        drain(&handle, &mut app, opening);
        assert!(app.pulled.pulled(Pull::Progress));
        assert!(app.user.is_none());

        let restored = apply_result(&mut app, profile);
        assert!(jobs_of(&restored).is_empty());
        assert!(app.user.is_some());
        assert!(!app.progress.loading);
        assert_eq!(
            jobs_of(&reduce(&mut app, Action::Refresh)),
            [Job::RefreshProgress]
        );
    }
}

#[test]
fn a_late_profile_does_not_retry_a_failed_progress_request() {
    let (handle, mut app) = demo_service();
    let profile = run_job(&handle.service(), Job::Session);
    let opening = reduce(&mut app, Action::Navigate(Page::Progress));
    assert_eq!(jobs_of(&opening), [Job::RefreshProgress]);
    apply_result(&mut app, JobResult::Failed("offline".into()));
    assert!(jobs_of(&apply_result(&mut app, profile)).is_empty());
    assert!(!app.pulled.pulled(Pull::Progress));
    reduce(&mut app, Action::Navigate(Page::Search));
    let retry = reduce(&mut app, Action::Navigate(Page::Progress));
    assert_eq!(jobs_of(&retry), [Job::RefreshProgress]);
}

#[test]
fn a_restored_profile_prefetches_once_without_changing_the_start_page() {
    let (handle, mut app) = demo_service();
    reduce(&mut app, Action::Navigate(Page::Search));
    let other = User {
        id: 42,
        ..Default::default()
    };
    assert!(apply_result(&mut app, JobResult::Session(other)).is_empty());
    assert!(app.user.is_none());
    let profile = run_job(&handle.service(), Job::Session);
    let restored = apply_result(&mut app, profile.clone());
    assert_eq!(jobs_of(&restored), [Job::RefreshProgress]);
    drain(&handle, &mut app, restored);
    assert_eq!(app.page, Page::Search);
    let opening = reduce(&mut app, Action::Navigate(Page::Progress));
    assert!(jobs_of(&opening).is_empty());

    let late = run_job(&handle.service(), Job::RefreshProgress);
    apply_result(&mut app, run_job(&handle.service(), Job::Logout));
    assert!(apply_result(&mut app, profile).is_empty());
    assert!(apply_result(&mut app, late).is_empty());
    assert!(app.progress.items.is_empty());
    assert!(app.user.is_none());
    let login = run_job(&handle.service(), Job::LoginCode("demo-code".into()));
    assert_eq!(
        jobs_of(&apply_result(&mut app, login)),
        [Job::RefreshProgress]
    );
}

#[test]
fn a_page_load_in_flight_blocks_the_refresh_button() {
    let (handle, mut app) = demo_app_with_service();
    // Reject repeat refreshes during the initial collection load.
    let opening = reduce(&mut app, Action::Navigate(Page::Collection));
    assert!(app.collection.loading);
    let repeat = reduce(&mut app, Action::Refresh);
    assert!(
        jobs_of(&repeat).is_empty(),
        "the refresh joined the in-flight load"
    );
    drain(&handle, &mut app, opening);
    assert!(!app.collection.loading);
    let later = reduce(&mut app, Action::Refresh);
    assert!(
        jobs_of(&later)
            .iter()
            .any(|j| matches!(j, Job::LoadCollections(_)))
    );
}

// ---------------------------------------------------------------------------
// 时间表收藏标记的页面往返、收藏分类切换的落地竞态
// ---------------------------------------------------------------------------

/// The (subject id, collection mark) pairs the schedule cards carry.
fn calendar_marks(app: &App) -> Vec<(i64, Option<CollectionStatusType>)> {
    app.calendar
        .groups
        .iter()
        .flat_map(|g| g.items.iter().map(|i| (i.base.id, i.status)))
        .collect()
}

/// A demo app landed on `landing`, with the live-schedule probe pointed at a
/// dead proxy: `BgmService::calendar` tries the real schedule first even in
/// demo mode, and only the demo week's subjects are the ones the demo status
/// map can mark (the live ids answer "no entry" for every card).
fn offline_demo_app_landing(landing: Page) -> App {
    let (handle, mut app) = demo_service();
    let mut settings = handle.service().load_settings();
    settings.proxy_mode = "custom".to_string();
    settings.proxy_url = "http://127.0.0.1:1".to_string();
    handle.service().save_settings(&settings);
    let user = run_job(&handle.service(), Job::Session);
    let mut effects = apply_result(&mut app, user);
    effects.extend(reduce(&mut app, Action::Navigate(landing)));
    drain(&handle, &mut app, effects);
    app
}

/// The subject ids the collection grid currently shows.
fn collection_ids(app: &App) -> Vec<i64> {
    app.collection
        .groups
        .iter()
        .flat_map(|g| g.items.iter().map(|i| i.subject_id))
        .collect()
}

#[test]
fn schedule_distinguishes_missing_marks_from_uncollected_items() {
    use bangumi_view_logic::calendar::CalendarOrder;
    let mut app = offline_demo_app_landing(Page::Calendar);
    let day = &mut app.calendar.groups[0];
    day.items[0].status = None;
    let tail = |known| {
        CalendarOrder::Collection
            .sections(std::slice::from_ref(day), &[], known)
            .pop()
            .unwrap()
            .heading
            .unwrap()
    };
    assert_eq!(tail(false), "收藏状态未知");
    assert_eq!(tail(true), "未收藏");
}

#[test]
fn schedule_order_menu_skips_group_headings_and_preserves_the_selection() {
    use bangumi_view_logic::calendar::CalendarOrder;
    let mut app = offline_demo_app_landing(Page::Calendar);
    let week = app.calendar.groups.clone();
    reduce(&mut app, Action::OpenCalendarOrderMenu(100., 100.));
    let items = &app.menu.as_ref().unwrap().items;
    assert_eq!(
        items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        [
            "分组",
            "星期",
            "收藏状态",
            "",
            "排序",
            "评分",
            "在看人数",
            "排名"
        ]
    );
    assert!(items[0].is_heading() && items[4].is_heading());
    assert!(items[1].checked && items[3].separator);
    assert!(items.iter().all(|item| item.children.is_empty()));
    for key in ["down", "down"] {
        reduce(&mut app, Action::MenuKey(key));
    }
    let effects = reduce(&mut app, Action::MenuKey("enter"));
    assert!(jobs_of(&effects).is_empty());
    assert!(app.menu.is_none());
    assert_eq!(app.calendar.order, CalendarOrder::ScoreDesc);
    assert_eq!(app.calendar.order.title(), "评分");
    assert_eq!(
        app.calendar.sorted.len(),
        week.iter().map(|g| g.items.len()).sum::<usize>()
    );
    let order = app.calendar.sorted.clone();
    assert!(!order.is_empty());
    reduce(&mut app, Action::Navigate(Page::Search));
    reduce(&mut app, Action::Back);
    assert_eq!(app.calendar.sorted, order);
    reduce(&mut app, Action::OpenMoreMenu(100., 100., true));
    let items = &app.menu.as_ref().unwrap().items;
    assert!(items[0].is_heading() && items[5].checked && items[8].separator);
    assert_eq!(items[9].label, bangumi_core::tr!("shell.nav.positionMenu"));
    reduce(&mut app, Action::MenuClick(vec![6]));
    assert_eq!(app.calendar.order, CalendarOrder::WatchingDesc);
    assert!(app.menu.is_none());
    reduce(&mut app, Action::OpenCalendarOrderMenu(100., 100.));
    reduce(&mut app, Action::MenuClick(vec![2]));
    assert_eq!(app.calendar.order, CalendarOrder::Collection);
    reduce(&mut app, Action::OpenCalendarOrderMenu(100., 100.));
    assert_eq!(app.menu.as_ref().unwrap().focus_index(), Some(2));
    reduce(&mut app, Action::MenuHover(vec![6]));
    let menu = app.menu.as_ref().unwrap();
    assert_eq!(menu.focus_index(), Some(6));
    assert!(menu.items[2].checked && !menu.items[6].checked);
    reduce(&mut app, Action::MenuKey("up"));
    let menu = app.menu.as_ref().unwrap();
    assert_eq!(menu.focus_index(), Some(5));
    assert!(menu.hover.is_empty() && menu.items[2].checked);
    reduce(&mut app, Action::MenuClick(vec![1]));
    assert_eq!(app.calendar.order, CalendarOrder::Weekday);
    assert!(app.calendar.sorted.is_empty());
    assert_eq!(app.calendar.groups, week);
}

#[test]
fn the_schedule_marks_survive_a_page_round_trip() {
    // The cached calendar is public. Restore private collection marks on return.
    let mut app = offline_demo_app_landing(Page::Calendar);
    let handle = app.service.clone();
    let loaded = calendar_marks(&app);
    assert!(!loaded.is_empty(), "the demo week has cards");
    assert!(
        loaded.iter().all(|(_, mark)| mark.is_some()),
        "the first load fills every demo card's mark"
    );
    // Step away and come back (a fresh step onto the pulled set).
    let effects = reduce(&mut app, Action::Navigate(Page::Progress));
    drain(&handle, &mut app, effects);
    let effects = reduce(&mut app, Action::Navigate(Page::Calendar));
    assert!(
        jobs_of(&effects).is_empty(),
        "the return re-opens the cached schedule only"
    );
    drain(&handle, &mut app, effects);
    assert_eq!(
        calendar_marks(&app),
        loaded,
        "the collection marks must survive leaving and returning"
    );
}

#[test]
fn a_late_result_of_the_previous_type_must_not_overwrite_the_switch() {
    // Switching the collection type while the old type's load
    // is still in flight — the late result lands after the switch and must
    // be dropped, or the screen shows the pre-switch set under the new tab.
    let mut app = demo_app();
    let handle = app.service.clone();
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    // Run the first-open load but hold its result back, as a slow network
    // would; everything else lands at once.
    let mut held = None;
    let mut rest = Vec::new();
    for effect in effects {
        let Effect::Run(job) = effect else { continue };
        let result = run_job(&handle.service(), job.clone());
        if matches!(job, Job::LoadCollections(_)) {
            held = Some(result);
        } else {
            rest.extend(apply_result(&mut app, result));
        }
    }
    drain(&handle, &mut app, rest);
    assert!(
        collection_ids(&app).is_empty(),
        "the held load has not landed"
    );
    // The user switches to 书籍 while the previous load is still out.
    let switch = reduce(&mut app, Action::CollectionType(1));
    // The pre-switch result lands late, while the book load still runs.
    let effects = apply_result(&mut app, held.unwrap());
    assert!(
        collection_ids(&app).is_empty(),
        "the stale pre-switch result must not paint the old type"
    );
    assert!(
        app.collection.loading,
        "the switch load stays busy; a stale result must not clear its flag"
    );
    assert!(effects.is_empty(), "a stale result must change nothing");
    // The book load lands and shows the book set.
    drain(&handle, &mut app, switch);
    assert!(!app.collection.loading);
    assert_eq!(
        collection_ids(&app),
        vec![4],
        "the switch shows the book set"
    );
    // A switch off a settled page is itself a load in flight.
    let back = reduce(&mut app, Action::CollectionType(0));
    assert!(app.collection.loading, "the switch starts a load in flight");
    drain(&handle, &mut app, back);
    assert!(!app.collection.loading);
    // Keep groups in server order.
    assert_eq!(
        collection_ids(&app),
        vec![1, 2, 3, 6],
        "switching back shows the anime set"
    );
}

// ---------------------------------------------------------------------------
// 从缓存加载的数据仍是切换前的分类（中毒缓存与切换重绘）
// ---------------------------------------------------------------------------

/// Simulate a book cache key paired with an anime payload.
fn poisoned_book_entry() -> CollectionE {
    CollectionE {
        kind: 2,
        name: "book?app_id=demo&max_results=25".into(),
        groups: vec![CollectionGroup {
            status: CollectionStatus {
                id: 3,
                api_type: "do".into(),
                name: "在看".into(),
            },
            count: 2,
            items: vec![
                SubjectBaseE {
                    subject_id: 1,
                    ..Default::default()
                },
                SubjectBaseE {
                    subject_id: 2,
                    ..Default::default()
                },
            ],
        }],
        ..Default::default()
    }
}

#[test]
fn a_poisoned_cache_entry_never_repaints_the_previous_category() {
    // The cache-first paint trusted whatever sat under
    // the category's key. With the poisoned `book` entry in place, switching
    // to 书籍 and returning to the page painted the 动画 list "from cache" —
    // 从缓存加载的数据仍是切换前的分类 — and no load came to correct it.
    let mut app = demo_app();
    let handle = app.service.clone();
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    drain(&handle, &mut app, effects);
    assert_eq!(collection_ids(&app), vec![1, 2, 3, 6]);

    // Insert directly to exercise validation on read.
    handle.read(|s| {
        s.cache
            .lock()
            .unwrap()
            .collections
            .insert("book".into(), poisoned_book_entry());
    });

    // Switch to 书籍; the switch's own load fails (its effects are dropped
    // and the failure lands as a failed job).
    let _ = reduce(&mut app, Action::CollectionType(1));
    let _ = apply_result(&mut app, JobResult::Failed("模拟网络失败".into())); // i18n-ignore
    // Leave and come back: the re-entry paints the cache first.
    let effects = reduce(&mut app, Action::Navigate(Page::Progress));
    drain(&handle, &mut app, effects);
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    assert!(
        collection_ids(&app).is_empty(),
        "a poisoned cache entry must never repaint the previous category"
    );
    // Retry the category whose load did not finish.
    let jobs = jobs_of(&effects);
    assert!(
        jobs.iter()
            .any(|j| matches!(j, Job::LoadCollections(SubjectType::Book))),
        "a category whose load never landed is retried on its next open: {jobs:?}"
    );
}

#[test]
fn a_switch_repaints_the_new_category_from_cache_at_once() {
    // Show the newly selected category's cached list before the network responds.
    let mut app = demo_app();
    let handle = app.service.clone();
    let mut effects = reduce(&mut app, Action::Navigate(Page::Collection));
    drain(&handle, &mut app, effects);
    effects = reduce(&mut app, Action::CollectionType(1));
    drain(&handle, &mut app, effects);
    assert_eq!(
        collection_ids(&app),
        vec![4],
        "the book set landed and cached"
    );

    // Back to 动画, then switch to 书籍 again — this time holding the load
    // back: the cached book set must be on screen before it lands.
    effects = reduce(&mut app, Action::CollectionType(0));
    drain(&handle, &mut app, effects);
    let _held = reduce(&mut app, Action::CollectionType(1));
    assert!(
        app.collection.loading,
        "the switch's own load runs in the background"
    );
    assert_eq!(
        collection_ids(&app),
        vec![4],
        "the switch repaints the new category from cache before the network answers"
    );
}

#[test]
fn a_switch_whose_cache_misses_clears_the_stale_set() {
    // A category never cached before shows its loading state — never the
    // previous category's cards pretending to be the new one.
    let mut app = demo_app();
    let handle = app.service.clone();
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    drain(&handle, &mut app, effects);
    assert_eq!(collection_ids(&app), vec![1, 2, 3, 6]);

    let _held = reduce(&mut app, Action::CollectionType(3)); // 音乐 — never loaded
    assert!(
        collection_ids(&app).is_empty(),
        "a cache miss must not leave the previous category on screen"
    );
    assert!(
        app.collection.loading,
        "the busy flag's loading hint takes the empty page"
    );
}

#[test]
fn the_cover_shape_switch_applies_at_once_and_persists() {
    // The default is square. The reducer applies shape changes in the same tick.
    let (_handle, mut app) = demo_service();
    assert!(!app.prefs.cover_shape_portrait());
    let effects = reduce(&mut app, Action::CoverShape("portrait"));
    assert!(app.prefs.cover_shape_portrait());
    assert!(effects.iter().any(|e| matches!(e, Effect::Notify)));
    // The `values` bag carries the switch (`coverShape`), non-default
    // only — the square writes nothing again.
    let values = app.prefs.values();
    assert_eq!(
        values.get("coverShape").map(|v| v.as_str()),
        Some(Some("portrait"))
    );
    reduce(&mut app, Action::CoverShape("square"));
    assert!(!app.prefs.cover_shape_portrait());
    assert!(app.prefs.values().get("coverShape").is_none());
    // An unknown value falls back to the square rather than sticking.
    reduce(&mut app, Action::CoverShape("banana"));
    assert!(!app.prefs.cover_shape_portrait());
}

// ---------------------------------------------------------------------------
// 登录引导页 (the full-window login guide)
// ---------------------------------------------------------------------------

#[test]
fn a_guests_collection_edit_opens_the_login_guide() {
    // Guest edits open the login guide.
    let (_handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::EditCollectionOpen(42));
    assert_eq!(app.page, Page::Login);
    assert_eq!(app.modal, ModalKind::None);
    assert!(
        jobs_of(&effects).is_empty(),
        "the gate stops before any job"
    );
    // Arriving marks the first-launch ledger (at most one guide ever).
    assert!(app.settings.login_guide_seen);
}

#[test]
fn every_collection_status_entry_shares_the_gate() {
    // 条目卡右键: the status menu never opens for a guest.
    let (_handle, mut app) = service_with(false);
    reduce(&mut app, Action::OpenCollectionMenu(10., 10., 42));
    assert_eq!(app.page, Page::Login);
    assert!(app.menu.is_none());

    // The quick entry of a menu that was open anyway is gated too.
    let (_handle, mut app) = service_with(false);
    let effects = reduce(
        &mut app,
        Action::QuickCollectionStatus(42, CollectionStatusType::Wish),
    );
    assert_eq!(app.page, Page::Login);
    assert!(
        jobs_of(&effects).is_empty(),
        "no update job leaves the gate"
    );
}

#[test]
fn a_signed_in_session_still_gets_the_editor() {
    // The gate is a guest-only door.
    let mut app = demo_app();
    let effects = reduce(&mut app, Action::EditCollectionOpen(42));
    assert!(matches!(app.modal, ModalKind::CollectionEdit(_)));
    assert_ne!(app.page, Page::Login);
    assert!(!jobs_of(&effects).is_empty());
}

#[test]
fn the_guide_is_not_a_back_target() {
    // The guide exits through its own actions.
    let (_handle, mut app) = service_with(false);
    reduce(&mut app, Action::OpenLoginGuide);
    assert!(
        reduce(&mut app, Action::Back)
            .iter()
            .all(|e| !matches!(e, Effect::Run(_)))
    );
    assert_eq!(app.page, Page::Login);
    reduce(&mut app, Action::Forward);
    assert_eq!(app.page, Page::Login);
}

#[test]
fn opening_the_guide_persists_the_first_launch_flag() {
    let (handle, mut app) = service_with(false);
    assert!(!app.settings.login_guide_seen);
    reduce(&mut app, Action::OpenLoginGuide);
    assert!(handle.read(|s| s.load_settings()).login_guide_seen);
}

#[test]
fn guide_exits_route_by_session_state() {
    // Successful login opens progress. First-launch guest access opens the calendar.
    let (handle, mut app) = service_with(false);
    reduce(&mut app, Action::OpenLoginGuide);
    reduce(&mut app, Action::GuestAccess);
    assert_eq!(app.page, Page::Calendar);

    let (handle2, mut app2) = service_with(false);
    reduce(&mut app2, Action::OpenLoginGuide);
    let result = run_job(&handle2.service(), Job::LoginCode("demo-code".into()));
    let effects = apply_result(&mut app2, result);
    drain(&handle2, &mut app2, effects);
    assert_eq!(app2.page, Page::Progress);
    let _ = handle;
}

// -- 游客出口恢复路径 (restore the source page, not the fixed timetable jump) --

#[test]
fn guest_access_restores_the_page_the_guide_was_entered_from() {
    // 游客出口恢复（来源详情页→回详情页同 subject）: 点收藏 (the nav
    // rail's 收藏) meets the 进门门控, which refuses the step **without
    // recording it** — the detail page the user was on stays the guide's
    // source, and 游客访问 re-opens it on the same subject.
    let (handle, mut app) = service_with(false);
    let mut effects = reduce(&mut app, Action::OpenSubject(1));
    effects.extend(reduce(&mut app, Action::OpenDetail));
    drain(&handle, &mut app, effects);
    assert_eq!(app.page, Page::Detail);

    effects = reduce(&mut app, Action::Navigate(Page::Collection));
    assert_eq!(app.page, Page::Login);
    assert!(
        jobs_of(&effects).is_empty(),
        "the refused step records no load"
    );
    assert_eq!(
        app.login_guide_origin
            .map(|entry| (entry.page, entry.subject)),
        Some((Page::Detail, 1)),
        "the page that refused entry is not the source"
    );

    let effects = reduce(&mut app, Action::GuestAccess);
    assert_eq!(app.page, Page::Detail, "游客访问 returns to 详情页");
    assert_eq!(app.episode.subject_id, 1, "…on the same subject");
    assert!(app.episode.subject.is_some(), "…with its state standing");
    assert!(
        !jobs_of(&effects).contains(&Job::LoadSubject(1)),
        "the restore needs no reload (the local sites stream may start)"
    );
}

#[test]
fn guest_access_restores_the_subject_page_it_was_entered_from() {
    // The 收藏 gate on a subject page records that page as the guide's
    // entry source; 游客访问 re-opens it on the same subject instead of the
    // fixed 时间表 landing — and the state behind the guide stands (保持原
    // 页面状态: the loaded record is still there, no refetch).
    for (open, page) in [
        (
            vec![Action::OpenSubject(1), Action::OpenDetail],
            Page::Detail,
        ),
        (vec![Action::OpenSubject(1)], Page::Episode),
    ] {
        let (handle, mut app) = service_with(false);
        let mut effects = Vec::new();
        for action in open {
            effects.extend(reduce(&mut app, action));
        }
        drain(&handle, &mut app, effects);
        assert_eq!(app.page, page);
        assert!(app.episode.subject.is_some(), "the record loaded");

        reduce(&mut app, Action::EditCollectionOpen(1));
        assert_eq!(app.page, Page::Login);
        assert_eq!(
            app.login_guide_origin
                .map(|entry| (entry.page, entry.subject)),
            Some((page, 1)),
            "the gate records the source page and its subject"
        );

        let effects = reduce(&mut app, Action::GuestAccess);
        assert_eq!(app.page, page, "游客访问 restores the source page");
        assert_eq!(app.episode.subject_id, 1, "…on the same subject");
        assert!(app.episode.subject.is_some(), "…with its state standing");
        assert!(
            !jobs_of(&effects).contains(&Job::LoadSubject(1)),
            "the restore needs no reload (the local sites stream may start)"
        );
    }
}

#[test]
fn a_gated_source_falls_back_to_the_calendar() {
    // Guests cannot return to a private page after logout.
    for page in [Page::Collection, Page::User, Page::Progress] {
        let (handle, mut app) = demo_app_with_service();
        let effects = reduce(&mut app, Action::Navigate(page));
        drain(&handle, &mut app, effects);
        assert_eq!(app.page, page, "{page:?} holds the signed-in session");
        let effects = apply_result(&mut app, run_job(&handle.service(), Job::Logout));
        drain(&handle, &mut app, effects);
        assert_eq!(app.page, Page::Login);
        assert_eq!(app.login_guide_origin.map(|entry| entry.page), Some(page));

        let effects = reduce(&mut app, Action::GuestAccess);
        assert_eq!(app.page, Page::Calendar, "{page:?} falls back to 时间表");
        assert!(
            jobs_of(&effects)
                .iter()
                .any(|j| matches!(j, Job::LoadCalendar)),
            "the fixed landing loads the schedule"
        );
    }
}

#[test]
fn the_door_gate_with_no_page_behind_falls_back_to_the_calendar() {
    // 收藏页门控→游客→时间表回落: the start page can name a gated page
    // (`--page collection` / `startPage`), so the door fires before any
    // page was shown — no source, and 游客访问 keeps the fixed 时间表
    // landing.
    let (_handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    assert_eq!(app.page, Page::Login);
    assert!(
        jobs_of(&effects).is_empty(),
        "the gate stops before any load"
    );
    assert_eq!(app.login_guide_origin, None, "no page behind the door");

    let effects = reduce(&mut app, Action::GuestAccess);
    assert_eq!(app.page, Page::Calendar);
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::LoadCalendar)),
        "the fixed landing loads the schedule"
    );
}

#[test]
fn the_first_launch_guide_has_no_source_and_falls_back() {
    // 首启回落时间表: the boot placeholder is not a page the user saw —
    // no source is recorded, and 游客访问 keeps the fixed 时间表 landing.
    let (_handle, mut app) = service_with(false);
    reduce(&mut app, Action::OpenLoginGuide);
    assert_eq!(
        app.login_guide_origin, None,
        "no page behind the first guide"
    );
    let effects = reduce(&mut app, Action::GuestAccess);
    assert_eq!(app.page, Page::Calendar);
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::LoadCalendar)),
        "the fixed landing loads the schedule"
    );
}

#[test]
fn guest_access_without_a_recorded_source_falls_back() {
    // With no saved destination, guest access opens the calendar.
    let (_handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::GuestAccess);
    assert_eq!(app.page, Page::Calendar);
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::LoadCalendar))
    );
}

#[test]
fn re_entering_the_guide_keeps_the_source_first_recorded() {
    // The guide's own page is never a source: a second entry over the guide
    // keeps the page the first one was entered from.
    let (handle, mut app) = service_with(false);
    let mut effects = reduce(&mut app, Action::OpenSubject(1));
    effects.extend(reduce(&mut app, Action::OpenDetail));
    drain(&handle, &mut app, effects);
    reduce(&mut app, Action::EditCollectionOpen(1));
    assert_eq!(
        app.login_guide_origin
            .map(|entry| (entry.page, entry.subject)),
        Some((Page::Detail, 1))
    );
    reduce(&mut app, Action::OpenLoginGuide);
    assert_eq!(
        app.login_guide_origin
            .map(|entry| (entry.page, entry.subject)),
        Some((Page::Detail, 1)),
        "re-entry over the guide keeps the first source"
    );
    reduce(&mut app, Action::GuestAccess);
    assert_eq!(app.page, Page::Detail);
    assert_eq!(app.episode.subject_id, 1);
}

#[test]
fn the_logout_landing_records_where_the_guide_was_entered_from() {
    // 登出落地 records its source like every guide entry: a logout from a
    // guest-readable page returns there on 游客访问 (a gated page falls
    // back — `logging_out_from_a_gated_page_leaves_it_for_the_guide`).
    let (handle, mut app) = demo_app_with_service();
    let effects = reduce(&mut app, Action::Navigate(Page::Search));
    drain(&handle, &mut app, effects);
    let effects = apply_result(&mut app, run_job(&handle.service(), Job::Logout));
    drain(&handle, &mut app, effects);
    assert_eq!(app.page, Page::Login);
    assert_eq!(
        app.login_guide_origin.map(|entry| entry.page),
        Some(Page::Search)
    );

    let effects = reduce(&mut app, Action::GuestAccess);
    assert_eq!(app.page, Page::Search, "游客访问 restores the search page");
    assert!(jobs_of(&effects).is_empty(), "its state stands — no reload");
}

#[test]
fn a_guest_meets_the_guide_at_the_collection_door() {
    // A restricted destination opens the guide without scheduling a page load.
    let (_handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    assert_eq!(app.page, Page::Login);
    assert!(
        jobs_of(&effects).is_empty(),
        "the gate stops before any load"
    );
    // Arriving marks the first-launch ledger like every guide entry.
    assert!(app.settings.login_guide_seen);
}

#[test]
fn a_guest_meets_the_guide_at_the_user_door() {
    // 用户页同门: the same door as the collection page.
    let (_handle, mut app) = service_with(false);
    let effects = reduce(&mut app, Action::Navigate(Page::User));
    assert_eq!(app.page, Page::Login);
    assert!(
        jobs_of(&effects).is_empty(),
        "the gate stops before any load"
    );
    // The guide is a session entry: the path behind is cleared, and Back
    // on it stands still.
    reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Login);
}

#[test]
fn the_door_gate_is_guest_only() {
    let mut app = demo_app();
    reduce(&mut app, Action::Navigate(Page::Collection));
    assert_eq!(app.page, Page::Collection);
    reduce(&mut app, Action::Navigate(Page::User));
    assert_eq!(app.page, Page::User);
}

#[test]
fn logging_out_from_a_gated_page_leaves_it_for_the_guide() {
    // Logout clears private navigation history.
    for page in [Page::Collection, Page::User] {
        let (handle, mut app) = demo_app_with_service();
        let effects = reduce(&mut app, Action::Navigate(page));
        drain(&handle, &mut app, effects);
        assert_eq!(app.page, page);
        let effects = apply_result(&mut app, run_job(&handle.service(), Job::Logout));
        assert_eq!(app.page, Page::Login, "{page:?} must give way to the guide");
        assert!(
            jobs_of(&effects).is_empty(),
            "the landing runs no page load"
        );
    }
}

// -- 登出清理 (the account's data leaves with the account) ----------------

#[test]
fn logging_out_clears_the_account_data_but_keeps_the_public_pages() {
    // 登出清理 (clear the account's own cached data, keep the
    // user-independent data): the lists, the marks
    // and the pull ledger go with the account, while the public pages keep
    // their data — the schedule stays, only its collection marks leave.
    let (handle, mut app) = demo_app_with_service();
    // Point the live-schedule probe at a dead proxy, like
    // `offline_demo_app_landing`: only the demo week's subjects are the
    // ones the demo status map can mark.
    let mut settings = handle.service().load_settings();
    settings.proxy_mode = "custom".to_string();
    settings.proxy_url = "http://127.0.0.1:1".to_string();
    handle.service().save_settings(&settings);
    for page in [Page::Collection, Page::Calendar] {
        let effects = reduce(&mut app, Action::Navigate(page));
        drain(&handle, &mut app, effects);
    }
    // The user's own marks on the public pages (search result, subject page).
    app.search.pages[0].items.push(SubjectForSearch {
        status: Some(CollectionStatusType::Do),
        ..Default::default()
    });
    app.episode.collection_status = Some(CollectionStatusE::default());
    app.episode.progress = Progress {
        subject_id: 7,
        ..Default::default()
    };
    assert_eq!(app.progress.items.len(), 3);
    assert!(!app.collection.groups.is_empty());
    assert!(calendar_marks(&app).iter().any(|(_, s)| s.is_some()));

    let effects = apply_result(&mut app, run_job(&handle.service(), Job::Logout));
    drain(&handle, &mut app, effects);

    // The account's data is gone from memory…
    assert!(!app.is_login());
    assert!(app.progress.items.is_empty());
    assert!(app.collection.groups.is_empty());
    assert!(app.episode.collection_status.is_none());
    assert_eq!(app.episode.progress, Progress::default());
    assert!(app.search.pages[0].items[0].status.is_none());
    assert!(calendar_marks(&app).iter().all(|(_, s)| s.is_none()));
    // …and from the service cache (the file layer's own test pins the disk).
    handle.read(|s| {
        let cache = s.cache.lock().unwrap();
        assert!(cache.watching.is_empty());
        assert!(cache.collections.is_empty());
        assert!(cache.status.is_empty());
        assert!(cache.progress.is_empty());
    });
    // The pull ledger went too: every page is a first open again.
    assert!(!app.pulled.pulled(Pull::Progress));
    assert!(!app.pulled.pulled(Pull::Collection(SubjectType::ALL[0])));
    assert!(!app.pulled.pulled(Pull::Calendar));
    // The public data stays: the schedule still paints (guest-readable).
    assert!(!app.calendar.groups.is_empty());
}

#[test]
fn a_sign_in_after_signing_out_never_shows_the_previous_account() {
    // 换账号重登 (door-gap fix): the account switch starts with a logout,
    // and nothing of the account before it survives — the collection page
    // opens empty at the door and its first open pulls fresh (the ledger
    // reset), instead of painting the previous account's groups.
    let (handle, mut app) = demo_app_with_service();
    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    drain(&handle, &mut app, effects);
    let old_ids = collection_ids(&app);
    assert!(!old_ids.is_empty());

    let effects = apply_result(&mut app, run_job(&handle.service(), Job::Logout));
    drain(&handle, &mut app, effects);
    assert!(
        collection_ids(&app).is_empty(),
        "the old account's groups go at logout"
    );

    // Signing in again opens progress.
    let effects = apply_result(
        &mut app,
        run_job(&handle.service(), Job::LoginCode("demo-code".into())),
    );
    drain(&handle, &mut app, effects);
    assert!(app.is_login());

    let effects = reduce(&mut app, Action::Navigate(Page::Collection));
    assert!(
        collection_ids(&app).is_empty(),
        "nothing of the old account shows at the door"
    );
    assert!(
        jobs_of(&effects)
            .iter()
            .any(|j| matches!(j, Job::LoadCollections(_))),
        "the first open pulls fresh — the ledger went with the account"
    );
    drain(&handle, &mut app, effects);
    assert_eq!(
        collection_ids(&app),
        old_ids,
        "the fresh pull repaints the list"
    );
}

#[test]
fn air_sites_land_local_first_and_never_cross_instances() {
    // Local links appear before season ID resolution. Discard responses for subjects that
    // are no longer visible.
    let (handle, mut app) = demo_service();
    reduce(&mut app, Action::OpenSubject(1));
    let result = run_job(&handle.service(), Job::AirSitesLocal(1));
    let effects = apply_result(&mut app, result);
    assert!(
        app.episode
            .sites
            .iter()
            .any(|(title, _)| title == "哔哩哔哩"),
        "the local pass shows the dataset's site at once: {:?}",
        app.episode.sites
    );
    assert!(
        jobs_of(&effects).contains(&Job::AirSiteSeasons(1)),
        "the season-id increment is queued after the local links"
    );

    // Another instance: the stale answer must not repaint it.
    reduce(&mut app, Action::OpenSubject(2));
    let stale = JobResult::AirSites(
        1,
        vec![("stale".into(), "https://example.com".into())],
        true,
    );
    apply_result(&mut app, stale);
    assert!(
        app.episode.sites.iter().all(|(title, _)| title != "stale"),
        "a late answer for another instance is dropped"
    );
}

#[test]
fn the_sites_row_paints_with_the_page_entry_itself() {
    // 首帧即显: the local links come from the service's memoized dataset
    // synchronously at the page entry (`reduce::air_sites_refresh`'s warm
    // probe), so the page's own first frame draws the row — no job
    // round-trip stands between the entry and the sites.
    let (_handle, mut app) = demo_service();
    let effects = reduce(&mut app, Action::OpenSubject(1));
    assert!(
        app.episode
            .sites
            .iter()
            .any(|(title, _)| title == "哔哩哔哩"),
        "the entry itself paints the sites: {:?}",
        app.episode.sites
    );
    assert!(
        !jobs_of(&effects).contains(&Job::AirSitesLocal(1)),
        "the warm memo leaves only the season-id increment to the jobs"
    );
}

#[test]
fn the_book_count_drafts_belong_to_the_navigation_instance() {
    // The counter fields' drafts live on the navigation *instance* — the
    // nav-history slot — not on the page kind (`frontend::View::
    // sync_book_count_drafts`). Another subject's chapter page is a fresh
    // instance with its own slot, and Back lands on the instance it left:
    // the cleanup cannot key off `Page` alone without leaving that instance's
    // drafts behind.
    let mut app = demo_app();
    let progress = app.nav.current_slot();
    let _ = reduce(&mut app, Action::OpenSubject(4));
    let first = app.nav.current_slot();
    assert_ne!(first, progress, "opening a subject is a new page instance");
    let _ = reduce(&mut app, Action::OpenSubject(5));
    let second = app.nav.current_slot();
    assert_ne!(
        second, first,
        "the same page kind on another subject is still a page switch"
    );
    let _ = reduce(&mut app, Action::Back);
    assert_eq!(app.page, Page::Episode);
    assert_eq!(
        app.nav.current_slot(),
        first,
        "Back lands on the slot it left"
    );
    let _ = reduce(&mut app, Action::Forward);
    assert_eq!(app.nav.current_slot(), second);
    let _ = reduce(&mut app, Action::Navigate(Page::Progress));
    assert_eq!(app.nav.current_slot(), progress);
}

#[test]
fn progress_reentry_keeps_the_dataset_air_time() {
    // The first open pulls the cards with the dataset's air-time inference.
    let (handle, mut app) = demo_service();
    let user = run_job(&handle.service(), Job::Session);
    let effects = apply_result(&mut app, user);
    drain(&handle, &mut app, effects);
    let effects = reduce(&mut app, Action::Navigate(Page::Progress));
    drain(&handle, &mut app, effects);
    assert!(
        app.progress
            .items
            .iter()
            .any(|item| item.air_time.contains(' ')),
        "the first pull brings the inferred clock: {:?}",
        app.progress
            .items
            .iter()
            .map(|item| &item.air_time)
            .collect::<Vec<_>>()
    );
    // Leaving and coming back is a cache-first paint — it must not drop the
    // inferred air time (the cache half alone has no dataset inference).
    let effects = reduce(&mut app, Action::Navigate(Page::Calendar));
    drain(&handle, &mut app, effects);
    let effects = reduce(&mut app, Action::Navigate(Page::Progress));
    drain(&handle, &mut app, effects);
    assert!(
        app.progress
            .items
            .iter()
            .any(|item| item.air_time.contains(' ')),
        "re-entering the page keeps the clock: {:?}",
        app.progress
            .items
            .iter()
            .map(|item| &item.air_time)
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_air_time_switch_rederives_the_progress_cards() {
    // On: the cards carry the dataset's inferred clock. Off: the same
    // refresh re-assembles them from the airdate alone.
    let mut app = demo_app();
    let handle = app.service.clone();
    assert!(
        app.progress
            .items
            .iter()
            .any(|item| item.air_time.contains(' '))
    );
    let effects = reduce(&mut app, Action::ToggleAirTime);
    assert!(!app.settings.use_bangumi_data_air_time);
    drain(&handle, &mut app, effects);
    assert!(
        app.progress
            .items
            .iter()
            .all(|item| !item.air_time.contains(' ')),
        "switching it off drops the clock: {:?}",
        app.progress
            .items
            .iter()
            .map(|item| &item.air_time)
            .collect::<Vec<_>>()
    );
    let effects = reduce(&mut app, Action::ToggleAirTime);
    drain(&handle, &mut app, effects);
    assert!(app.settings.use_bangumi_data_air_time);
    assert!(
        app.progress
            .items
            .iter()
            .any(|item| item.air_time.contains(' ')),
        "switching it on brings the clock back: {:?}",
        app.progress
            .items
            .iter()
            .map(|item| &item.air_time)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_dataset_update_recomputes_the_progress_cards() {
    let mut app = demo_app();
    let mut version = app.data_version.clone();
    version.version = "v0.3.241".into();
    version.has_data = true;
    let effects = apply_result(&mut app, JobResult::BangumiData("updated".into(), version));
    assert!(matches!(&jobs_of(&effects)[..], [Job::ProgressAirTimes(_)]));
    assert!(app.pulled.pulled(Pull::Progress));
    assert!(!app.progress.loading);
}

#[test]
fn the_auto_data_pass_stays_silent_when_it_has_nothing_to_say() {
    let mut app = demo_app();
    app.data_version.has_data = true;
    app.data_version.version = "v0.3.240".into();
    let before = app.data_version.clone();
    // A skipped pass is a no-op: no toast, no state move.
    let effects = apply_result(&mut app, JobResult::BangumiDataAutoSkipped);
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(app.data_version, before);

    // Up to date (or a quiet check failure): the row refreshes from the
    // run's record but nothing is said out loud.
    let mut version = before.clone();
    version.last_update = Some("2026-12-26".into());
    let effects = apply_result(&mut app, JobResult::BangumiDataAuto(None, version.clone()));
    assert!(jobs_of(&effects).is_empty());
    assert!(
        effects.iter().all(|e| !matches!(e, Effect::Toast(..))),
        "the quiet pass never toasts: {effects:?}"
    );
    assert_eq!(app.data_version, version);
    version.latest = Some("v0.3.241".into());
    let pending = apply_result(&mut app, JobResult::BangumiDataAuto(None, version));
    assert!(jobs_of(&pending).is_empty());
}

#[test]
fn an_auto_download_toasts_and_recomputes_like_the_manual_run() {
    let mut app = demo_app();
    let mut version = app.data_version.clone();
    version.version = "v0.3.241".into();
    version.has_data = true;
    let effects = apply_result(
        &mut app,
        JobResult::BangumiDataAuto(Some("updated".into()), version),
    );
    assert!(
        effects.iter().any(|e| matches!(e, Effect::Toast(..))),
        "a landed download says so: {effects:?}"
    );
    assert!(matches!(&jobs_of(&effects)[..], [Job::ProgressAirTimes(_)]));
}

#[test]
fn progress_clock_updates_are_local_and_preserve_edits_during_refresh() {
    let (handle, mut app) = demo_app_with_service();
    let refresh = reduce(&mut app, Action::Refresh);
    let snapshot = run_job(&handle.service(), jobs_of(&refresh).remove(0));
    let changed = reduce(&mut app, Action::ToggleAirTime);
    assert!(jobs_of(&changed).is_empty());
    let landed = apply_result(&mut app, snapshot);
    let mut jobs = jobs_of(&landed);
    assert!(matches!(&jobs[..], [Job::ProgressAirTimes(_)]));
    let local = jobs.remove(0);
    assert_eq!(local.offline_skip(), None);
    let result = run_job(&handle.service(), local);
    let edited = &mut app.progress.items[0];
    let id = edited.subject_id;
    edited.is_updating = true;
    apply_result(&mut app, result);
    assert!(
        app.progress
            .items
            .iter()
            .all(|card| !card.air_time.contains(' '))
    );
    assert!(
        app.progress
            .items
            .iter()
            .any(|card| card.subject_id == id && card.is_updating)
    );
    assert!(app.pulled.pulled(Pull::Progress));

    let first = reduce(&mut app, Action::ToggleAirTime);
    let stale = run_job(&handle.service(), jobs_of(&first).remove(0));
    let second = reduce(&mut app, Action::ToggleAirTime);
    drain(&handle, &mut app, second);
    assert!(apply_result(&mut app, stale).is_empty());
    assert!(
        app.progress
            .items
            .iter()
            .all(|card| !card.air_time.contains(' '))
    );
}

#[test]
fn an_expired_session_opens_the_guide_with_the_expired_figure() {
    let mut app = demo_app();
    assert!(app.is_login());
    let effects = apply_result(&mut app, JobResult::AuthExpired("登录已过期".into()));
    // Expired sessions use dedicated artwork.
    assert_eq!(app.page, Page::Login);
    assert_eq!(
        app.login_guide_image,
        bangumi_native::state::GuideImage::Unauthorized
    );
    assert!(!app.is_login(), "the landing drops the token");
    assert!(app.user.is_none());
    // The account's data goes with the session, like a logout's landing.
    assert!(app.progress.items.is_empty());
    assert!(
        effects.iter().any(|e| matches!(e, Effect::Toast(..))),
        "the expiry still says why: {effects:?}"
    );
}

#[test]
fn an_ordinary_guide_entry_shows_the_welcome_figure() {
    let mut app = demo_app();
    // An expired figure left over from a previous presentation must not
    // bleed into an ordinary entry (door gate / first launch).
    app.login_guide_image = bangumi_native::state::GuideImage::Unauthorized;
    reduce(&mut app, Action::OpenLoginGuide);
    assert_eq!(
        app.login_guide_image,
        bangumi_native::state::GuideImage::Welcome
    );
    // The guide's 游客出口 still lands on the schedule.
    reduce(&mut app, Action::GuestAccess);
    assert_eq!(app.page, Page::Calendar, "游客访问 restores 时间表");
}

#[test]
fn the_network_indicator_follows_the_probe_reading() {
    let mut app = demo_app();
    assert!(!app.offline);
    let effects = reduce(&mut app, Action::NetworkStatus(true));
    assert!(app.offline, "an offline reading raises the indicator");
    assert!(!effects.is_empty(), "the flip repaints: {effects:?}");
    // An unchanged reading is a no-op (the sampler dispatches on move).
    let effects = reduce(&mut app, Action::NetworkStatus(true));
    assert!(effects.is_empty(), "{effects:?}");
    reduce(&mut app, Action::NetworkStatus(false));
    assert!(!app.offline, "back online clears it");
}

#[test]
fn the_offline_gate_skips_reads_and_warns_writes() {
    use bangumi_native::actions::OfflineSkip;
    // Skip offline reads, warn on writes and allow local work.
    assert_eq!(
        Job::RefreshProgress.offline_skip(),
        Some(OfflineSkip::Silently)
    );
    assert_eq!(
        Job::RenewSession.offline_skip(),
        Some(OfflineSkip::Silently)
    );
    assert_eq!(
        Job::UpdateBook(1, 1, 0).offline_skip(),
        Some(OfflineSkip::WithWarning)
    );
    assert_eq!(Job::ClearCache.offline_skip(), None);

    let mut app = demo_app();
    // A skipped read clears the busy flags but says nothing (the cache on
    // screen stands).
    let effects = apply_result(&mut app, JobResult::OfflineSkipped);
    assert!(
        effects.iter().all(|e| !matches!(e, Effect::Toast(..))),
        "{effects:?}"
    );
    let effects = apply_result(&mut app, JobResult::OfflineBlocked);
    assert!(
        matches!(
            effects.first(),
            Some(Effect::Toast(_, bangumi_native::state::NotifyType::Warn))
        ),
        "{effects:?}"
    );
    // The daily renewal lands silently.
    assert!(apply_result(&mut app, JobResult::SessionRenewed).is_empty());
}
