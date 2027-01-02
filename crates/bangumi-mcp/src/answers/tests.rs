//! Exercise the MCP result shapes against an isolated demo profile.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

use bangumi_app::demo::DemoTransport;
use bangumi_app::store::Store;
use serde_json::json;

fn execute(service: &BgmService, task: Task) -> Result<Value, String> {
    answer(service, task, 0, 0)
}

/// A demo-backed service with its own throwaway data directory.
fn demo_service() -> BgmService {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "bangumi-mcp-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let store = Store::open(dir).expect("temporary store");
    BgmService::new(Box::new(DemoTransport), store, true)
}

#[test]
fn private_tools_direct_guests_to_desktop_authorization() {
    let service = demo_service();
    service.logout();
    let overview = execute(&service, Task::Overview).unwrap();
    assert!(overview["user"].is_null());
    assert_eq!(overview["logged_in"], false);
    for (name, args) in [
        ("get_progress", json!({})),
        ("list_collections", json!({"kind":"anime"})),
        (
            "set_episode_status",
            json!({"subject":1,"episode":2,"status":"watched"}),
        ),
        (
            "mark_episodes_watched_through",
            json!({"subject":1,"episode":2}),
        ),
        ("set_collection_status", json!({"subject":1,"status":"do"})),
    ] {
        let task = crate::tools::query(name, &args).unwrap();
        let message = execute(&service, task).unwrap_err();
        assert!(message.contains("桌面端"));
    }
    assert!(execute(&service, Task::CacheSize).is_ok());
}

#[test]
fn standalone_sites_work_without_login_or_subject_request() {
    use bangumi_app::{Transport, TransportError};
    use bangumi_core::api::Request;

    struct Offline;
    impl Transport for Offline {
        fn send(&self, _: &Request, _: Option<&str>) -> Result<String, TransportError> {
            panic!("local site lookup with a cached season must not use the network")
        }
    }

    let dir = std::env::temp_dir().join(format!("bangumi-mcp-sites-{}", std::process::id()));
    let store = Store::open(dir).unwrap();
    let service = BgmService::new(Box::new(Offline), store.clone(), false);
    let lookup = || execute(&service, Task::AirSites { id: 9 }).unwrap();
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
    let progress = execute(&service, Task::Progress).unwrap();
    let items = progress["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert!(items[0]["subject_id"].as_i64().unwrap() > 0);
    assert!(items[0]["eps_watched"].as_i64().is_some());

    let collections = execute(
        &service,
        Task::Collections {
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
    let value = execute(
        &service,
        Task::EpSet {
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
    let missing = execute(
        &service,
        Task::EpSet {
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
    let run = |name, args| execute(&service, crate::tools::query(name, &args).unwrap()).unwrap();
    let seen = |args| run("mark_episodes_watched_through", args);
    assert_eq!(
        seen(json!({"subject":1,"episode":24}))["ep_ids"],
        json!([1024])
    );
    assert_eq!(
        seen(json!({"subject":6,"episode_id":6901}))["ep_ids"],
        json!([6901])
    );
    run(
        "set_episode_status",
        json!({"subject":6,"episode":2,"status":"queue"}),
    );
    run(
        "set_episode_status",
        json!({"subject":6,"episode":3,"status":"drop"}),
    );
    assert_eq!(
        seen(json!({"subject":6,"episode":4}))["ep_ids"],
        json!([6001, 6004])
    );
    assert_eq!(seen(json!({"subject":6,"episode":4}))["updated"], 0);
}

#[test]
fn demo_collection_set_reports_the_entry() {
    let service = demo_service();
    let value = execute(
        &service,
        Task::CollectionSet {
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

#[test]
fn the_overview_carries_no_token() {
    let overview = Overview {
        user: None,
        logged_in: true,
        cache_bytes: 12,
        now_ms: 0,
        offset_seconds: 8 * 3600,
    };
    let text = serde_json::to_string(&overview).unwrap();
    for forbidden in ["token", "refresh", "secret", "authorization"] {
        assert!(!text.contains(forbidden), "{forbidden} leaked: {text}");
    }
}
