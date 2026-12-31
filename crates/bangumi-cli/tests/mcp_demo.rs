//! A whole MCP conversation over the stdio transport: initialize, list,
//! call, and the settings gates — against the demo service and a throwaway
//! store, so nothing here touches the network or the user's data directory.

use bangumi_app::demo::DemoTransport;
use bangumi_app::service::BgmService;
use bangumi_app::store::Store;
use bangumi_cli::mcp::{ServiceBackend, Session};
use bangumi_view_logic::prefs::Settings;
use serde_json::{Value, json};

/// A session against a demo service whose settings live in `dir`.
fn make_backend(dir: &std::path::Path) -> ServiceBackend {
    let store = Store::open(dir.to_path_buf()).unwrap();
    ServiceBackend::new(
        BgmService::new(Box::new(DemoTransport), store.clone(), true),
        store,
    )
}

/// Serve `lines` through one session and read back the replies.
fn exchange(backend: &mut ServiceBackend, lines: &[Value]) -> Vec<Value> {
    let input: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let mut output = Vec::new();
    bangumi_cli::mcp::serve(input.as_bytes(), &mut output, backend).unwrap();
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn only_confirmed_writes_reach_the_running_gui_even_without_logging() {
    use bangumi_app::protocol::{Change, RedirectInbox, RedirectServer};
    use bangumi_core::models::{CollectionStatusType, EpStatusType};
    let dir = std::env::temp_dir().join(format!("bangumi-mcp-sync-{}", std::process::id()));
    let store = Store::open(dir.clone()).unwrap();
    let inbox = RedirectInbox::default();
    let owner = RedirectServer::start(&dir, inbox.clone()).unwrap().unwrap();
    let mut backend = make_backend(&dir);
    let calls = [
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"set_collection_status","arguments":{"subject":3,"status":"do","comment":"private"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"set_episode_status","arguments":{"subject":1,"episode":5,"status":"watched"}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"set_episode_status","arguments":{"subject":1,"episode":999999,"status":"watched"}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"mark_episodes_watched_through","arguments":{"subject":6,"episode":3}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"mark_episodes_watched_through","arguments":{"subject":6,"episode_id":6003}}}),
    ];
    for enabled in [false, true] {
        store
            .save_json(
                "settings.json",
                &Settings {
                    mcp_enabled: true,
                    mcp_write_enabled: enabled,
                    mcp_log: false,
                    ..Default::default()
                },
            )
            .unwrap();
        let replies = exchange(&mut backend, &calls);
        assert_eq!(replies.len(), calls.len());
        if !enabled {
            assert_eq!(replies[3]["result"]["isError"], true);
            assert!(inbox.take_changes().is_empty());
        } else {
            let body = |i: usize| {
                serde_json::from_str::<Value>(
                    replies[i]["result"]["content"][0]["text"].as_str().unwrap(),
                )
                .unwrap()
            };
            assert_eq!(body(3)["ep_ids"], json!([6001, 6002, 6003]));
            assert_eq!(body(4)["updated"], 0);
        }
    }
    let changes = inbox.take_changes();
    assert_eq!(changes.len(), 5);
    for (event, id) in changes[2..].iter().zip(6001..=6003) {
        assert_eq!(event.subject_id, 6);
        assert_eq!(
            event.change,
            Change::Episode {
                id,
                status: EpStatusType::Watched
            }
        );
    }
    assert_eq!((changes[0].user_id, changes[0].subject_id), (1, 3));
    assert!(matches!(
        changes[0].change,
        Change::Collection {
            status: CollectionStatusType::Do,
            ..
        }
    ));
    assert_eq!(
        changes[1].change,
        Change::Episode {
            id: 1005,
            status: EpStatusType::Watched
        }
    );
    assert!(!inbox.take_activation());
    assert!(inbox.drain().is_empty());
    assert!(!store.mcp_log_path().exists());
    drop(owner);
    drop(backend);
    assert!(!store.path("cache/user.json").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_full_session_reads_the_demo_service() {
    let dir = std::env::temp_dir().join("bangumi-mcp-demo-full");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Store::open(dir.clone())
        .unwrap()
        .save_json(
            "settings.json",
            &Settings {
                mcp_enabled: true,
                ..Settings::default()
            },
        )
        .unwrap();
    let mut backend = make_backend(&dir);
    let replies = exchange(
        &mut backend,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "get_calendar", "arguments": {}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "get_overview", "arguments": {}}}),
        ],
    );
    assert_eq!(replies.len(), 4);
    // tools/list includes both read and write tools.
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 11);
    assert!(
        tools
            .iter()
            .any(|t| t["name"] == "mark_episodes_watched_through")
    );
    for name in ["get_air_sites", "get_subject"] {
        let tool = tools.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["inputSchema"]["required"], json!(["id"]));
    }
    assert!(tools.iter().any(|t| t["name"] == "set_episode_status"));
    // get_calendar answers a readable JSON body from the demo data.
    let text = replies[2]["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(replies[2]["result"]["isError"], false);
    assert!(
        serde_json::from_str::<Value>(text).unwrap()["days"]
            .as_array()
            .is_some()
    );
    // The overview carries the account but never the token.
    let text = replies[3]["result"]["content"][0]["text"].as_str().unwrap();
    let overview: Value = serde_json::from_str(text).unwrap();
    assert_eq!(overview["logged_in"], true);
    assert!(!text.contains("token"));
}

#[test]
fn site_tools_share_the_ordered_links_and_follow_live_settings() {
    let dir = std::env::temp_dir().join(format!("bangumi-mcp-sites-{}", std::process::id()));
    let store = Store::open(dir.clone()).unwrap();
    let mut settings = Settings {
        mcp_enabled: true,
        mcp_write_enabled: false,
        ..Default::default()
    };
    store.save_json("settings.json", &settings).unwrap();
    let mut backend = make_backend(&dir);
    let mut session = Session::default();
    let mut call = |name: &str, arguments: Value| -> Value {
        let message = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{ "name":name, "arguments":arguments }});
        let reply = session
            .handle(&serde_json::to_vec(&message).unwrap(), &mut backend)
            .unwrap();
        assert_eq!(reply["result"]["isError"], false);
        serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let plain = call("get_subject", json!({"id":1}));
    assert!(plain.get("air_sites").is_none() && plain.get("air_sites_status").is_none());
    assert_eq!(
        plain,
        call("get_subject", json!({"id":1,"include_air_sites":false}))
    );
    let sites = call("get_air_sites", json!({"id":1}));
    assert_eq!(sites["subject_id"], 1);
    assert_eq!(sites["air_sites_status"], "ok");
    assert_eq!(
        sites["air_sites"],
        json!([{
            "key":"bilibili", "name":"哔哩哔哩",
            "url":"https://bangumi.bilibili.com/anime/41022", "is_resource":false
        }])
    );
    let enriched = call("get_subject", json!({"id":1,"include_air_sites":true}));
    assert_eq!(enriched["air_sites"], sites["air_sites"]);
    assert_eq!(enriched["air_sites_status"], "ok");
    assert_eq!(enriched["episodes"], plain["episodes"]);
    assert_eq!(
        call("get_air_sites", json!({"id":999}))["air_sites_status"],
        "unmatched"
    );

    let write_order = |keys: &[&str]| {
        std::fs::create_dir_all(store.dir().join("bangumi-data")).unwrap();
        store
            .save_json(
                "bangumi-data/config.json",
                &json!({"sites_enabled_order":keys}),
            )
            .unwrap();
    };
    write_order(&["mcbbs", "bilibili"]);
    let ordered = call("get_air_sites", json!({"id":1}));
    assert_eq!(ordered["air_sites"][0]["is_resource"], true);
    assert_eq!(ordered["air_sites"][1], sites["air_sites"][0]);
    write_order(&["netflix"]);
    let empty = call("get_air_sites", json!({"id":1}));
    assert_eq!(empty["air_sites_status"], "no_links");
    assert_eq!(empty["air_sites"], json!([]));

    write_order(&["bilibili"]);
    settings.use_bangumi_data_air_sites = false;
    store.save_json("settings.json", &settings).unwrap();
    let disabled = call("get_subject", json!({"id":1, "include_air_sites":true}));
    assert_eq!(disabled["air_sites_status"], "disabled");
    assert_eq!(disabled["air_sites"], json!([]));
    settings.use_bangumi_data_air_sites = true;
    settings.use_bangumi_data = false;
    store.save_json("settings.json", &settings).unwrap();
    assert_eq!(
        call("get_air_sites", json!({"id":1}))["air_sites_status"],
        "disabled"
    );
}

#[test]
fn the_settings_gate_the_calls() {
    let dir = std::env::temp_dir().join("bangumi-mcp-demo-gates");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(dir.clone()).unwrap();

    // Off entirely: every call tells the model where to switch it on.
    store
        .save_json(
            "settings.json",
            &Settings {
                mcp_enabled: false,
                ..Settings::default()
            },
        )
        .unwrap();
    let mut backend = make_backend(&dir);
    let replies = exchange(
        &mut backend,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "get_calendar"}}),
        ],
    );
    assert_eq!(replies[0]["result"]["isError"], true);
    let denied = replies[0]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(denied.contains("MCP 接口未启用") && denied.contains("禁止修改"));

    // On, but writes off: reads run, writes are refused readably.
    store
        .save_json(
            "settings.json",
            &Settings {
                mcp_enabled: true,
                mcp_write_enabled: false,
                ..Settings::default()
            },
        )
        .unwrap();
    let mut backend = make_backend(&dir);
    let replies = exchange(
        &mut backend,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "get_cache_size"}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "set_episode_status", "arguments": {"subject": 1, "episode": 5, "status": "watched"}}}),
        ],
    );
    assert_eq!(replies[0]["result"]["isError"], false);
    assert_eq!(replies[1]["result"]["isError"], true);
    let denied = replies[1]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(denied.contains("写操作未启用") && denied.contains("禁止修改"));
    assert!(denied.contains("手动开启「允许写操作」"));
}

#[test]
fn calls_are_audit_logged_when_logging_is_on() {
    let dir = std::env::temp_dir().join("bangumi-mcp-demo-log");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(dir.clone()).unwrap();
    store
        .save_json(
            "settings.json",
            &Settings {
                mcp_enabled: true,
                mcp_log: true,
                ..Settings::default()
            },
        )
        .unwrap();
    let mut backend = make_backend(&dir);
    let replies = exchange(
        &mut backend,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"示例  Client","version":"private","title":"private"}}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_cache_size"}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"set_collection_status","arguments":{"subject":1,"status":"wish","comment":"private"}}}),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"private\nforged"}}),
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"get_subject"}}),
            json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{}}),
        ],
    );
    let instructions = replies[0]["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("user-granted write access"));
    assert!(!instructions.contains("Never edit Bangumi settings"));
    store
        .save_json(
            "settings.json",
            &Settings {
                mcp_log: true,
                ..Default::default()
            },
        )
        .unwrap();
    let _ = Session::default().handle(
        br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"get_progress"}}"#,
        &mut backend,
    );
    let log = std::fs::read_to_string(dir.join("logs/mcp.jsonl")).unwrap();
    assert!(!log.contains("private") && !log.contains("forged"));
    let entries: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let expected = [
        ("initialize", None, None),
        ("tools/call", Some("get_cache_size"), None),
        (
            "tools/call",
            Some("set_collection_status"),
            Some("write_disabled"),
        ),
        ("tools/call", None, Some("unknown_tool")),
        ("tools/call", Some("get_subject"), Some("invalid_arguments")),
        ("tools/call", None, Some("missing_name")),
        ("tools/call", Some("get_progress"), Some("disabled")),
    ];
    assert_eq!(entries.len(), expected.len());
    for (record, (operation, tool, error)) in entries.iter().zip(expected) {
        assert!(record["time_ms"].as_i64().is_some_and(|time| time > 0));
        assert!(record["duration_ms"].is_u64());
        assert_eq!(
            record,
            &json!({
                "time_ms": record["time_ms"],
                "duration_ms": record["duration_ms"],
                "client": (error != Some("disabled")).then_some("示例 Client"),
                "operation": operation,
                "tool": tool,
                "decision": if error.is_none() { "allowed" } else { "denied" },
                "result": if error.is_none() { "ok" } else { "not_run" },
                "error": error,
            })
        );
    }
    let mut records = log.split_inclusive('\n');
    let last = records.next_back().unwrap();
    assert_eq!(
        bangumi_view_logic::ai_access::last_activity(last)
            .unwrap()
            .client,
        None
    );
    let previous = records.next_back().unwrap();
    let activity = bangumi_view_logic::ai_access::last_activity(previous).unwrap();
    assert_eq!(activity.client.as_deref(), Some("示例 Client"));
    assert_eq!(
        activity.outcome,
        bangumi_view_logic::ai_access::Outcome::Denied
    );
    store
        .save_json("settings.json", &Settings::default())
        .unwrap();
    let _ = Session::default().handle(
        br#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"get_progress"}}"#,
        &mut backend,
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("logs/mcp.jsonl")).unwrap(),
        log
    );
}
