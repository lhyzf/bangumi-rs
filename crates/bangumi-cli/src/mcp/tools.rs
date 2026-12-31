//! The tool surface: names, descriptions, argument schemas, and the mapping
//! from a call's arguments to one [`Command`] of the CLI table (the two
//! entry points share one implementation). Adapted in shape from Argus
//! `automation/tools.rs`; sizes and dates follow the API, and `null` in an
//! answer means not measured or not applicable.

use bangumi_view_logic::ai_access::audit::Tool;
use serde_json::{Value, json};

use crate::commands::{
    Command, EpisodeTarget, parse_collection_status, parse_ep_status, parse_kind,
};

/// What one tool call becomes.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    /// One command of the CLI table.
    Cmd(Command),
    /// `get_overview`: the account, the cache and the clock together.
    Overview,
}

/// A call that cannot be dispatched.
#[derive(Debug)]
pub enum CallError {
    /// No such tool.
    Unknown,
    /// The tool exists but the arguments do not fit.
    Arguments(String),
}

/// Whether the task changes the account's data (gated by `mcp_write_enabled`).
pub fn is_write(task: &Task) -> bool {
    matches!(
        task,
        Task::Cmd(
            Command::EpSet { .. } | Command::SeenThrough { .. } | Command::CollectionSet { .. }
        )
    )
}

/// The tools this server answers.
pub fn list() -> Value {
    json!({
        "tools": [
            {
                "name": Tool::GetOverview,
                "description": "The account, the cache size and the computer's current time. logged_in tells whether the session token is present.",
                "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            },
            {
                "name": Tool::GetProgress,
                "description": "The watching list: per subject the watched episode count (epsWatched of epsTotal) and the book chapter/volume counters (chap of chapTotal).",
                "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            },
            {
                "name": Tool::ListCollections,
                "description": "The collection list of one kind, grouped by the collection status (wish/collect/do/on_hold/dropped).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "kind": {"type": "string", "enum": ["anime", "book", "music", "game", "real"]}
                    },
                    "required": ["kind"],
                    "additionalProperties": false,
                },
            },
            {
                "name": Tool::GetCalendar,
                "description": "The weekly air schedule, grouped by weekday, with each subject's rating score and collection counts.",
                "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            },
            {
                "name": Tool::SearchSubjects,
                "description": "Search subjects by keyword, optionally limited to one kind.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "type": {"type": "string", "enum": ["anime", "book", "music", "game", "real"]}
                    },
                    "required": ["query"],
                    "additionalProperties": false,
                },
            },
            {
                "name": Tool::GetSubject,
                "description": "Subject details, score, collection counts and episodes. Set include_air_sites to true to also return the same air_sites and air_sites_status as get_air_sites.",
                "annotations": {"readOnlyHint": true},
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "integer", "minimum": 1},
                        "include_air_sites": {"type": "boolean", "default": false}
                    },
                    "required": ["id"],
                    "additionalProperties": false,
                },
            },
            {
                "name": Tool::GetAirSites,
                "description": "Find where to watch a Bangumi subject by ID. Returns enabled bangumi-data site names and URLs in the user's order, without fetching subject details. Resource links (is_resource) are searches, not confirmed streams. Check air_sites_status for disabled, dataset_unavailable, unmatched, no_links or ok. Availability is not verified.",
                "annotations": {"readOnlyHint": true},
                "inputSchema": {
                    "type": "object",
                    "properties": {"id": {"type": "integer", "minimum": 1}},
                    "required": ["id"],
                    "additionalProperties": false,
                },
            },
            {
                "name": Tool::GetCacheSize,
                "description": "The size of the local user cache in bytes (cacheBytes).",
                "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            },
            {
                "name": Tool::SetEpisodeStatus,
                "description": "Set one episode's status. Requires user-granted write access.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "subject": {"type": "number"},
                        "episode": {"type": "number"},
                        "status": {"type": "string", "enum": ["watched", "queue", "drop", "remove"]}
                    },
                    "required": ["subject", "episode", "status"],
                    "additionalProperties": false,
                },
            },
            {
                "name": Tool::MarkEpisodesWatchedThrough,
                "description": "Mark unmarked episodes of the same type watched through the target (inclusive). Keeps existing marks. Supply either episode (sort number) or episode_id from get_subject. Requires user-granted write access.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "subject": {"type": "integer", "minimum": 1},
                        "episode": {"type": "number", "minimum": 0},
                        "episode_id": {"type": "integer", "minimum": 1}
                    },
                    "required": ["subject"],
                    "oneOf": [{"required":["episode"]}, {"required":["episode_id"]}],
                    "additionalProperties": false
                },
            },
            {
                "name": Tool::SetCollectionStatus,
                "description": "Set collection status, optionally with a rating (0-10) and comment. Requires user-granted write access.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "subject": {"type": "number"},
                        "status": {"type": "string", "enum": ["wish", "collect", "do", "on_hold", "dropped"]},
                        "rating": {"type": "number"},
                        "comment": {"type": "string"}
                    },
                    "required": ["subject", "status"],
                    "additionalProperties": false,
                },
            },
        ]
    })
}

/// Map one `tools/call` to its task. Unknown names are protocol errors;
/// unfit arguments are tool results the model can read and correct.
pub fn query(name: &str, arguments: &Value) -> Result<Task, CallError> {
    query_tool(Tool::named(name), arguments)
}

pub(super) fn query_tool(tool: Option<Tool>, arguments: &Value) -> Result<Task, CallError> {
    let arg = |key: &str| arguments.get(key);
    let missing = |key: &str| CallError::Arguments(format!("请提供参数：{key}"));
    let not_a_number = |key: &str| CallError::Arguments(format!("{key} 需要数字"));
    let number = |key: &str| -> Result<f64, CallError> {
        arg(key).and_then(Value::as_f64).ok_or_else(|| missing(key))
    };
    let subject_id = |key: &str| {
        arg(key)
            .ok_or_else(|| missing(key))?
            .as_i64()
            .filter(|id| *id > 0)
            .ok_or_else(|| CallError::Arguments("条目 id 需要正整数".into()))
    };
    let string = |key: &str| -> Result<String, CallError> {
        arg(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| missing(key))
    };
    let task = match tool.ok_or(CallError::Unknown)? {
        Tool::GetOverview => Task::Overview,
        Tool::GetProgress => Task::Cmd(Command::Progress),
        Tool::GetCalendar => Task::Cmd(Command::Calendar),
        Tool::GetCacheSize => Task::Cmd(Command::CacheSize),
        Tool::ListCollections => Task::Cmd(Command::Collections {
            kind: parse_kind(&string("kind")?).map_err(CallError::Arguments)?,
        }),
        Tool::SearchSubjects => Task::Cmd(Command::Search {
            query: string("query")?,
            kind: match arg("type") {
                Some(value) => Some(
                    parse_kind(value.as_str().unwrap_or_default()).map_err(CallError::Arguments)?,
                ),
                None => None,
            },
        }),
        Tool::GetSubject => Task::Cmd(Command::Subject {
            id: subject_id("id")?,
            include_air_sites: match arg("include_air_sites") {
                None => false,
                Some(Value::Bool(value)) => *value,
                Some(_) => return Err(CallError::Arguments("include_air_sites 需要布尔值".into())),
            },
        }),
        Tool::GetAirSites => Task::Cmd(Command::AirSites {
            id: subject_id("id")?,
        }),
        Tool::MarkEpisodesWatchedThrough => {
            let subject = subject_id("subject")?;
            if arguments.as_object().is_some_and(|args| {
                args.keys()
                    .any(|key| !matches!(key.as_str(), "subject" | "episode" | "episode_id"))
            }) {
                return Err(CallError::Arguments(
                    "批量标记仅支持 subject、episode 和 episode_id".into(),
                ));
            }
            let target = match (arg("episode"), arg("episode_id")) {
                (Some(n), None) => EpisodeTarget::number(n.as_f64()),
                (None, Some(id)) => EpisodeTarget::id(id.as_i64()),
                _ => Err("请仅指定 episode 或 episode_id 之一".into()),
            }
            .map_err(CallError::Arguments)?;
            Task::Cmd(Command::SeenThrough { subject, target })
        }
        Tool::SetEpisodeStatus => Task::Cmd(Command::EpSet {
            subject: number("subject")? as i64,
            ep: number("episode")?,
            status: parse_ep_status(&string("status")?).map_err(CallError::Arguments)?,
        }),
        Tool::SetCollectionStatus => Task::Cmd(Command::CollectionSet {
            subject: number("subject")? as i64,
            status: parse_collection_status(&string("status")?).map_err(CallError::Arguments)?,
            rating: match arg("rating") {
                Some(value) => Some(value.as_f64().ok_or_else(|| not_a_number("rating"))? as i64),
                None => None,
            },
            comment: arg("comment").and_then(Value::as_str).map(str::to_string),
        }),
    };
    Ok(task)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangumi_core::models::{CollectionStatusType, EpStatusType, SubjectType};

    #[test]
    fn every_tool_dispatches_and_writes_are_marked() {
        // One representative call per tool, including its permission class.
        let cases: Vec<(&str, Value, bool)> = vec![
            ("get_overview", json!({}), false),
            ("get_progress", json!({}), false),
            ("list_collections", json!({"kind": "anime"}), false),
            ("get_calendar", json!({}), false),
            (
                "search_subjects",
                json!({"query": "孤独摇滚", "type": "anime"}),
                false,
            ),
            ("get_subject", json!({"id": 1}), false),
            ("get_air_sites", json!({"id": 1}), false),
            ("get_cache_size", json!({}), false),
            (
                "mark_episodes_watched_through",
                json!({"subject":1,"episode":5}),
                true,
            ),
            (
                "set_episode_status",
                json!({"subject": 1, "episode": 5, "status": "watched"}),
                true,
            ),
            (
                "set_collection_status",
                json!({"subject": 1, "status": "do", "rating": 8, "comment": "好"}),
                true,
            ),
        ];
        for (name, arguments, write) in cases {
            let task =
                query(name, &arguments).unwrap_or_else(|_| panic!("{name} does not dispatch"));
            assert_eq!(is_write(&task), write, "{name} write flag");
        }
    }

    #[test]
    fn batch_requires_one_explicit_target() {
        for args in [
            json!({"subject": 6}),
            json!({"subject": 6, "episode": 4, "episode_id": 6004}),
            json!({"subject": 6, "episode_id": 1.5}),
            json!({"subject": 6, "episode": -1}),
            json!({"subject": 6, "episode": 4, "status":"drop"}),
            json!({"subject": 0, "episode": 4}),
        ] {
            assert!(matches!(
                query("mark_episodes_watched_through", &args),
                Err(CallError::Arguments(_))
            ));
        }
    }

    #[test]
    fn site_lookups_require_a_positive_id_and_a_boolean_opt_in() {
        for name in ["get_subject", "get_air_sites"] {
            for id in [json!(null), json!(0), json!(-1), json!(1.5), json!("1")] {
                assert!(matches!(
                    query(name, &json!({"id": id})),
                    Err(CallError::Arguments(_))
                ));
            }
        }
        for flag in [json!(null), json!("true"), json!(1)] {
            assert!(matches!(
                query("get_subject", &json!({"id": 1, "include_air_sites": flag})),
                Err(CallError::Arguments(_))
            ));
        }
        assert_eq!(
            query("get_air_sites", &json!({"id": 42})).unwrap(),
            Task::Cmd(Command::AirSites { id: 42 })
        );
    }

    #[test]
    fn unknown_names_and_unfit_arguments_are_told_apart() {
        assert!(matches!(
            query("end_process", &json!({})),
            Err(CallError::Unknown)
        ));
        assert!(matches!(
            query("set_episode_status", &json!({"subject": 1})),
            Err(CallError::Arguments(_))
        ));
        assert!(matches!(
            query("list_collections", &json!({"kind": "cartoon"})),
            Err(CallError::Arguments(_))
        ));
    }

    #[test]
    fn arguments_map_to_the_cli_table() {
        assert_eq!(
            query(
                "set_episode_status",
                &json!({"subject": 1, "episode": 5.0, "status": "watched"})
            )
            .unwrap(),
            Task::Cmd(Command::EpSet {
                subject: 1,
                ep: 5.0,
                status: EpStatusType::Watched,
            })
        );
        assert_eq!(
            query("list_collections", &json!({"kind": "book"})).unwrap(),
            Task::Cmd(Command::Collections {
                kind: SubjectType::Book,
            })
        );
        assert_eq!(
            query(
                "set_collection_status",
                &json!({"subject": 2, "status": "on_hold", "rating": 7})
            )
            .unwrap(),
            Task::Cmd(Command::CollectionSet {
                subject: 2,
                status: CollectionStatusType::OnHold,
                rating: Some(7),
                comment: None,
            })
        );
    }
}
