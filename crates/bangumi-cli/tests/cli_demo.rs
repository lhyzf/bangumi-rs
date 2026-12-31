//! Integration tests of the CLI surface against the demo dataset: no
//! network, no account, and the parse layer is exercised along the way.

use std::sync::atomic::{AtomicUsize, Ordering};

use bangumi_app::demo::DemoTransport;
use bangumi_app::service::BgmService;
use bangumi_app::store::Store;
use bangumi_cli::commands::{self, Command};
use bangumi_core::models::{CollectionStatusType, EpStatusType, SubjectType};

/// A demo-backed service with its own throwaway data directory.
fn demo_service() -> BgmService {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "bangumi-cli-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let store = Store::open(dir).expect("temporary store");
    BgmService::new(Box::new(DemoTransport), store, true)
}

#[test]
fn private_commands_direct_guests_to_desktop_authorization() {
    let service = demo_service();
    service.logout();
    for args in [
        &["whoami"][..],
        &["progress"],
        &["collections", "anime"],
        &["ep-set", "1", "2", "watched"],
        &["ep-seen-through", "1", "2"],
        &["collection-set", "1", "do"],
    ] {
        let input = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (_, command) = commands::parse(&input).unwrap();
        let message = commands::execute(&service, command).unwrap_err();
        assert!(message.contains("桌面端"));
    }
    assert!(commands::execute(&service, Command::CacheSize).is_ok());
}

#[test]
fn standalone_sites_work_without_login_or_subject_request() {
    use bangumi_app::{Transport, TransportError};
    use bangumi_core::api::Request;
    use serde_json::json;

    struct Offline;
    impl Transport for Offline {
        fn send(&self, _: &Request, _: Option<&str>) -> Result<String, TransportError> {
            panic!("local site lookup with a cached season must not use the network")
        }
    }

    let dir = std::env::temp_dir().join(format!("bangumi-cli-sites-{}", std::process::id()));
    let store = Store::open(dir).unwrap();
    let service = BgmService::new(Box::new(Offline), store.clone(), false);
    let lookup = || commands::execute(&service, Command::AirSites { id: 9 }).unwrap();
    assert_eq!(lookup()["air_sites_status"], "dataset_unavailable");
    std::fs::create_dir_all(store.dir().join("bangumi-data")).unwrap();
    store.save_json("bangumi-data/data.json", &json!({
        "siteMeta":{
            "bilibili":{"title":"Video","type":"onair","urlTemplate":"https://example.com/{{id}}"},
            "invalid":{"title":"Invalid","type":"onair"}
        },
        "items":[{"title":"Sample","sites":[
            {"site":"bangumi","id":"10"},
            {"site":"bilibili","id":"42"},
            {"site":"invalid","url":"file:///private"}
        ]}]
    })).unwrap();
    store
        .save_json("bangumi-data/map.json", &json!({"42":"88"}))
        .unwrap();
    service
        .cache
        .lock()
        .unwrap()
        .note_alias(9, 10, bangumi_app::service::now_seconds());
    let result = lookup();
    assert_eq!(result["subject_id"], 10);
    assert_eq!(
        result["air_sites"],
        json!([{
            "key":"bilibili","name":"Video","url":"bilibili://bangumi/season/88","is_resource":false
        }])
    );
    let mut settings = service.load_settings();
    settings.use_bili_app = false;
    service.save_settings(&settings);
    assert_eq!(lookup()["air_sites"][0]["url"], "https://example.com/42");
}

#[test]
fn demo_answers_progress_and_collections() {
    let service = demo_service();
    let progress = commands::execute(&service, Command::Progress).unwrap();
    let items = progress["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert!(items[0]["subject_id"].as_i64().unwrap() > 0);
    assert!(items[0]["eps_watched"].as_i64().is_some());

    let collections = commands::execute(
        &service,
        Command::Collections {
            kind: SubjectType::Anime,
        },
    )
    .unwrap();
    let groups = collections["groups"].as_array().unwrap();
    assert!(!groups.is_empty());
    let known = ["wish", "collect", "do", "on_hold", "dropped"];
    for group in groups {
        assert!(known.contains(&group["status"].as_str().unwrap()));
        assert!(group["items"].as_array().is_some());
    }
    assert!(
        groups
            .iter()
            .any(|g| !g["items"].as_array().unwrap().is_empty())
    );
}

#[test]
fn demo_ep_set_marks_an_episode() {
    let service = demo_service();
    let value = commands::execute(
        &service,
        Command::EpSet {
            subject: 1,
            ep: 3.0,
            status: EpStatusType::Watched,
        },
    )
    .unwrap();
    assert_eq!(value["subject_id"].as_i64().unwrap(), 1);
    assert_eq!(value["status"].as_str().unwrap(), "watched");
    assert!(value["ep_id"].as_i64().unwrap() > 0);

    // An episode the subject does not have is an error, not a panic.
    let missing = commands::execute(
        &service,
        Command::EpSet {
            subject: 1,
            ep: 999.0,
            status: EpStatusType::Watched,
        },
    );
    assert!(missing.is_err());
}

#[test]
fn seen_through_keeps_existing_marks_and_separates_specials() {
    let service = demo_service();
    let run = |args: &str| {
        let args = args
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        commands::execute(&service, commands::parse(&args).unwrap().1).unwrap()
    };
    assert_eq!(
        run("ep-seen-through 1 24")["ep_ids"],
        serde_json::json!([1024])
    );
    assert_eq!(
        run("ep-seen-through 6 --episode-id 6901")["ep_ids"],
        serde_json::json!([6901])
    );
    run("ep-set 6 2 queue");
    run("ep-set 6 3 drop");
    assert_eq!(
        run("ep-seen-through 6 4")["ep_ids"],
        serde_json::json!([6001, 6004])
    );
    assert_eq!(run("ep-seen-through 6 4")["updated"], 0);
}

#[test]
fn demo_collection_set_reports_the_entry() {
    let service = demo_service();
    let value = commands::execute(
        &service,
        Command::CollectionSet {
            subject: 2,
            status: CollectionStatusType::Do,
            rating: Some(8),
            comment: Some("不错".to_string()),
        },
    )
    .unwrap();
    assert_eq!(value["subject_id"].as_i64().unwrap(), 2);
    assert_eq!(value["rating"].as_i64().unwrap(), 8);
    assert_eq!(value["comment"].as_str().unwrap(), "不错");
}
