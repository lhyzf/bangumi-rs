//! MCP tool names, input schemas and validated tasks. Adapted from Argus
//! `automation/tools.rs`. The session checks permissions before dispatch.

use bangumi_core::models::{CollectionStatusType, EpStatusType, SubjectType};
use bangumi_view_logic::ai_access::audit::Tool;
use serde_json::{Value, json};

/// One validated tool call.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    Overview,
    Progress,
    Collections {
        kind: SubjectType,
    },
    Calendar,
    Search {
        query: String,
        kind: Option<SubjectType>,
    },
    Subject {
        id: i64,
        include_air_sites: bool,
    },
    AirSites {
        id: i64,
    },
    EpSet {
        subject: i64,
        ep: f64,
        status: EpStatusType,
    },
    SeenThrough {
        subject: i64,
        target: EpisodeTarget,
    },
    CollectionSet {
        subject: i64,
        status: CollectionStatusType,
        rating: Option<i64>,
        comment: Option<String>,
    },
    CacheSize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EpisodeTarget {
    Number(f64),
    Id(i64),
}

impl EpisodeTarget {
    pub(crate) fn number(value: Option<f64>) -> Result<Self, String> {
        value
            .filter(|n| n.is_finite() && *n >= 0.)
            .map(Self::Number)
            .ok_or_else(|| "集数需要非负数字".into())
    }

    pub(crate) fn id(value: Option<i64>) -> Result<Self, String> {
        value
            .filter(|id| *id > 0)
            .map(Self::Id)
            .ok_or_else(|| "章节 ID 需要正整数".into())
    }
}

/// `anime|book|music|game|real` → the subject type.
fn parse_kind(value: &str) -> Result<SubjectType, String> {
    match value {
        "anime" => Ok(SubjectType::Anime),
        "book" => Ok(SubjectType::Book),
        "music" => Ok(SubjectType::Music),
        "game" => Ok(SubjectType::Game),
        "real" => Ok(SubjectType::Real),
        _ => Err("未知类目（anime|book|music|game|real）".into()),
    }
}

fn parse_ep_status(value: &str) -> Result<EpStatusType, String> {
    match value {
        "watched" => Ok(EpStatusType::Watched),
        "queue" => Ok(EpStatusType::Queue),
        "drop" => Ok(EpStatusType::Drop),
        "remove" => Ok(EpStatusType::Remove),
        _ => Err("未知章节状态（watched|queue|drop|remove）".into()),
    }
}

fn parse_collection_status(value: &str) -> Result<CollectionStatusType, String> {
    match value {
        "wish" => Ok(CollectionStatusType::Wish),
        "collect" => Ok(CollectionStatusType::Collect),
        "do" => Ok(CollectionStatusType::Do),
        "on_hold" => Ok(CollectionStatusType::OnHold),
        "dropped" => Ok(CollectionStatusType::Dropped),
        _ => Err("未知收藏状态（wish|collect|do|on_hold|dropped）".into()),
    }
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
        Task::EpSet { .. } | Task::SeenThrough { .. } | Task::CollectionSet { .. }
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
        Tool::GetProgress => Task::Progress,
        Tool::GetCalendar => Task::Calendar,
        Tool::GetCacheSize => Task::CacheSize,
        Tool::ListCollections => Task::Collections {
            kind: parse_kind(&string("kind")?).map_err(CallError::Arguments)?,
        },
        Tool::SearchSubjects => Task::Search {
            query: string("query")?,
            kind: match arg("type") {
                Some(value) => Some(
                    parse_kind(value.as_str().unwrap_or_default()).map_err(CallError::Arguments)?,
                ),
                None => None,
            },
        },
        Tool::GetSubject => Task::Subject {
            id: subject_id("id")?,
            include_air_sites: match arg("include_air_sites") {
                None => false,
                Some(Value::Bool(value)) => *value,
                Some(_) => return Err(CallError::Arguments("include_air_sites 需要布尔值".into())),
            },
        },
        Tool::GetAirSites => Task::AirSites {
            id: subject_id("id")?,
        },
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
            Task::SeenThrough { subject, target }
        }
        Tool::SetEpisodeStatus => Task::EpSet {
            subject: number("subject")? as i64,
            ep: number("episode")?,
            status: parse_ep_status(&string("status")?).map_err(CallError::Arguments)?,
        },
        Tool::SetCollectionStatus => Task::CollectionSet {
            subject: number("subject")? as i64,
            status: parse_collection_status(&string("status")?).map_err(CallError::Arguments)?,
            rating: match arg("rating") {
                Some(value) => Some(value.as_f64().ok_or_else(|| not_a_number("rating"))? as i64),
                None => None,
            },
            comment: arg("comment").and_then(Value::as_str).map(str::to_string),
        },
    };
    Ok(task)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            Task::AirSites { id: 42 }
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
    fn tool_arguments_map_to_typed_tasks() {
        assert_eq!(
            query(
                "set_episode_status",
                &json!({"subject": 1, "episode": 5.0, "status": "watched"})
            )
            .unwrap(),
            Task::EpSet {
                subject: 1,
                ep: 5.0,
                status: EpStatusType::Watched,
            }
        );
        assert_eq!(
            query("list_collections", &json!({"kind": "book"})).unwrap(),
            Task::Collections {
                kind: SubjectType::Book,
            }
        );
        assert_eq!(
            query(
                "set_collection_status",
                &json!({"subject": 2, "status": "on_hold", "rating": 7})
            )
            .unwrap(),
            Task::CollectionSet {
                subject: 2,
                status: CollectionStatusType::OnHold,
                rating: Some(7),
                comment: None,
            }
        );
    }
}
