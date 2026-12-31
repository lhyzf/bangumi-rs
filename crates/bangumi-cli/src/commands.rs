//! The command surface of `bangumi-cli`: parsing, execution and the stable
//! output shapes.
//!
//! Subcommands (the whole table; `--demo` answers from sample data):
//!
//! | command | arguments | output |
//! |---|---|---|
//! | `whoami` | — | the current user |
//! | `progress` | — | the watching list as progress cards |
//! | `collections` | `<anime\|book\|music\|game\|real>` | collection groups |
//! | `calendar` | — | the weekly schedule |
//! | `search` | `<query…> [--type kind]` | matching subjects |
//! | `subject` | `<id> [--include-air-sites]` | details, episodes and optional streaming links |
//! | `air-sites` | `<id>` | enabled bangumi-data links in preference order |
//! | `ep-set` | `<subject> <ep> <watched\|queue\|drop\|remove>` | the updated episode |
//! | `ep-seen-through` | `<subject> <sort\|--episode-id id>` | the target and newly watched episodes |
//! | `collection-set` | `<subject> <wish\|collect\|do\|on_hold\|dropped> [--rating N] [--comment text…]` | the updated entry |
//! | `cache-size` | — | the user cache size |
//! | `help` | — | the usage text (plain, stdout) |
//!
//! Every data command prints one JSON value to stdout; failures print
//! `{"error": …}` to stderr and exit non-zero. The output types below are
//! ours, not the API models: their field names stay stable across releases
//! and they never contain tokens. `<ep>` of `ep-set` matches the episode's
//! sort number first and its id second.

mod air_sites;
mod seen;
pub use seen::EpisodeTarget;

use self::air_sites::AirSitesOut;
use bangumi_app::assemble_watch_progress;
use bangumi_app::protocol::{AccountChange, Change};
use bangumi_app::service::BgmService;
use bangumi_core::models::*;
use serde::Serialize;

/// The usage text printed by `help` and on parse errors.
pub const USAGE: &str = "[--demo] <命令> [参数...]
  whoami                            当前登录用户
  progress                          收视进度
  collections <类目>                收藏列表（anime|book|music|game|real）
  calendar                          时间表
  search <关键词> [--type 类目]     搜索条目
  subject <id> [--include-air-sites] 条目详情（含章节，可附带放送站点）
  air-sites <id>                    查询 bangumi-data 放送站点
  ep-set <条目> <集数> <状态>       设置章节状态（watched|queue|drop|remove）
  ep-seen-through <条目> <集数>     看到此处（也可用 --episode-id <章节 ID> 指定终点）
  collection-set <条目> <状态> [--rating N] [--comment 文本]
                                    设置收藏状态（wish|collect|do|on_hold|dropped）
  cache-size                        用户缓存大小
  mcp                               以 MCP 服务器运行（JSON-RPC over stdio，需在设置中启用）
  help                              显示本帮助
个人数据和写操作需要先在同一数据目录的桌面端登录。--demo 使用独立的演示数据。";

/// One parsed subcommand.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Help,
    Whoami,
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
    /// Serve MCP on stdio (`mcp::run_stdio`), not answered by `execute`.
    Mcp,
}

/// Parse the command line (without the program name): the `--demo` flag may
/// appear anywhere, the rest is the subcommand table above.
pub fn parse(args: &[String]) -> Result<(bool, Command), String> {
    parse_for(args, "bangumi-cli")
}

pub(crate) fn parse_for(args: &[String], invocation: &str) -> Result<(bool, Command), String> {
    let demo = args.iter().any(|a| a == "--demo");
    let rest: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--demo")
        .collect();
    let (name, params) = match rest.split_first() {
        Some((name, params)) => (*name, params),
        None => return Ok((demo, Command::Help)),
    };
    let cmd = match name {
        "help" | "--help" | "-h" => Command::Help,
        "whoami" => Command::Whoami,
        "progress" => Command::Progress,
        "collections" => Command::Collections {
            kind: parse_kind(one(params, "collections <类目>")?)?,
        },
        "calendar" => Command::Calendar,
        "search" => {
            let mut query: Vec<&str> = vec![];
            let mut kind = None;
            let mut i = 0;
            while i < params.len() {
                if params[i] == "--type" {
                    let value = *params
                        .get(i + 1)
                        .ok_or_else(|| "search 需要 --type 的取值".to_string())?;
                    kind = Some(parse_kind(value)?);
                    i += 2;
                } else {
                    query.push(params[i]);
                    i += 1;
                }
            }
            let query = query.join(" ");
            if query.trim().is_empty() {
                return Err("search <关键词> [--type 类目]".to_string());
            }
            Command::Search { query, kind }
        }
        "subject" => {
            let (id, include_air_sites) = match params {
                [id] => (*id, false),
                [id, "--include-air-sites"] | ["--include-air-sites", id] => (*id, true),
                _ => return Err("subject <id> [--include-air-sites]".into()),
            };
            Command::Subject {
                id: subject_id(id)?,
                include_air_sites,
            }
        }
        "air-sites" => Command::AirSites {
            id: subject_id(one(params, "air-sites <id>")?)?,
        },
        "ep-set" => {
            let [subject, ep, status] = exactly3(params, "ep-set <条目> <集数> <状态>")?;
            Command::EpSet {
                subject: subject
                    .parse()
                    .map_err(|_| "ep-set 的条目需要数字 id".to_string())?,
                ep: ep
                    .parse()
                    .map_err(|_| "ep-set 的集数需要数字".to_string())?,
                status: parse_ep_status(status)?,
            }
        }
        "ep-seen-through" => {
            let (subject, target) = match params {
                [id, n] => (*id, EpisodeTarget::number(n.parse().ok())?),
                [id, "--episode-id", ep] => (*id, EpisodeTarget::id(ep.parse().ok())?),
                _ => return Err("ep-seen-through <条目> <集数 | --episode-id 章节ID>".into()),
            };
            Command::SeenThrough {
                subject: subject_id(subject)?,
                target,
            }
        }
        "collection-set" => {
            let mut positional: Vec<&str> = vec![];
            let mut rating = None;
            let mut comment = None;
            let mut i = 0;
            while i < params.len() {
                match params[i] {
                    "--rating" => {
                        let value = *params
                            .get(i + 1)
                            .ok_or_else(|| "collection-set 需要 --rating 的取值".to_string())?;
                        rating = Some(value.parse().map_err(|_| "--rating 需要数字".to_string())?);
                        i += 2;
                    }
                    "--comment" => {
                        comment = Some(params[i + 1..].join(" "));
                        i = params.len();
                    }
                    other => {
                        positional.push(other);
                        i += 1;
                    }
                }
            }
            let [subject, status] = exactly2(
                &positional,
                "collection-set <条目> <状态> [--rating N] [--comment 文本]",
            )?;
            Command::CollectionSet {
                subject: subject
                    .parse()
                    .map_err(|_| "collection-set 的条目需要数字 id".to_string())?,
                status: parse_collection_status(status)?,
                rating,
                comment,
            }
        }
        "cache-size" => Command::CacheSize,
        "mcp" => Command::Mcp,
        _ => return Err(format!("未知命令\n{invocation} {USAGE}")),
    };
    Ok((demo, cmd))
}

fn one<'a>(params: &[&'a str], usage: &str) -> Result<&'a str, String> {
    match params {
        [value] => Ok(value),
        _ => Err(usage.to_string()),
    }
}

fn subject_id(text: &str) -> Result<i64, String> {
    text.parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| "条目 id 需要正整数".into())
}

fn exactly2<'a>(params: &[&'a str], usage: &str) -> Result<[&'a str; 2], String> {
    match params {
        [a, b] => Ok([*a, *b]),
        _ => Err(usage.to_string()),
    }
}

fn exactly3<'a>(params: &[&'a str], usage: &str) -> Result<[&'a str; 3], String> {
    match params {
        [a, b, c] => Ok([*a, *b, *c]),
        _ => Err(usage.to_string()),
    }
}

/// `anime|book|music|game|real` → the subject type.
pub fn parse_kind(value: &str) -> Result<SubjectType, String> {
    match value {
        "anime" => Ok(SubjectType::Anime),
        "book" => Ok(SubjectType::Book),
        "music" => Ok(SubjectType::Music),
        "game" => Ok(SubjectType::Game),
        "real" => Ok(SubjectType::Real),
        _ => Err("未知类目（anime|book|music|game|real）".into()),
    }
}

pub fn parse_ep_status(value: &str) -> Result<EpStatusType, String> {
    match value {
        "watched" => Ok(EpStatusType::Watched),
        "queue" => Ok(EpStatusType::Queue),
        "drop" => Ok(EpStatusType::Drop),
        "remove" => Ok(EpStatusType::Remove),
        _ => Err("未知章节状态（watched|queue|drop|remove）".into()),
    }
}

pub fn parse_collection_status(value: &str) -> Result<CollectionStatusType, String> {
    match value {
        "wish" => Ok(CollectionStatusType::Wish),
        "collect" => Ok(CollectionStatusType::Collect),
        "do" => Ok(CollectionStatusType::Do),
        "on_hold" => Ok(CollectionStatusType::OnHold),
        "dropped" => Ok(CollectionStatusType::Dropped),
        _ => Err("未知收藏状态（wish|collect|do|on_hold|dropped）".into()),
    }
}

// ---------------------------------------------------------------------------
// Output shapes (ours, not the API models)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct UserOut {
    id: i64,
    username: String,
    nickname: String,
    avatar: String,
    url: String,
}

#[derive(Serialize)]
struct ItemOut {
    subject_id: i64,
    name: String,
    name_cn: String,
    kind: String,
    url: String,
}

#[derive(Serialize)]
struct ProgressItemOut {
    subject_id: i64,
    name: String,
    name_cn: String,
    kind: String,
    url: String,
    air_time: String,
    eps_watched: i64,
    eps_total: Option<i64>,
    chap: i64,
    vol: i64,
    chap_total: Option<i64>,
    vol_total: Option<i64>,
    next_ep: Option<String>,
}

#[derive(Serialize)]
struct GroupOut {
    status: String,
    status_name: String,
    count: i64,
    items: Vec<ItemOut>,
}

#[derive(Serialize)]
struct CalendarItemOut {
    subject_id: i64,
    name: String,
    name_cn: String,
    air_date: String,
    rating: Option<f64>,
    rating_total: Option<i64>,
    rank: Option<i64>,
    doing: i64,
    status: Option<String>,
}

#[derive(Serialize)]
struct CalendarDayOut {
    weekday_id: i64,
    weekday: String,
    items: Vec<CalendarItemOut>,
}

#[derive(Serialize)]
struct EpisodeOut {
    id: i64,
    sort: f64,
    name: String,
    name_cn: String,
    airdate: String,
    duration: String,
    comments: i64,
}

#[derive(Serialize)]
struct CountsOut {
    wish: i64,
    collect: i64,
    doing: i64,
    on_hold: i64,
    dropped: i64,
}

#[derive(Serialize)]
struct SubjectSitesOut {
    subject_id: i64,
    #[serde(flatten)]
    sites: AirSitesOut,
}

#[derive(Serialize)]
struct SubjectOut {
    id: i64,
    name: String,
    name_cn: String,
    kind: String,
    url: String,
    summary: String,
    air_date: String,
    rank: i64,
    rating: Option<f64>,
    rating_total: i64,
    collection: CountsOut,
    episodes: Vec<EpisodeOut>,
    #[serde(flatten)]
    sites: Option<AirSitesOut>,
}

#[derive(Serialize)]
struct CollectionStatusOut {
    subject_id: i64,
    status: String,
    status_name: String,
    rating: i64,
    comment: String,
    ep_status: i64,
    vol_status: i64,
    private: bool,
}

fn kind_name(kind: SubjectType) -> &'static str {
    match kind {
        SubjectType::Book => "book",
        SubjectType::Anime => "anime",
        SubjectType::Music => "music",
        SubjectType::Game => "game",
        SubjectType::Real => "real",
    }
}

fn status_name(status: CollectionStatusType) -> &'static str {
    match status {
        CollectionStatusType::Wish => "wish",
        CollectionStatusType::Collect => "collect",
        CollectionStatusType::Do => "do",
        CollectionStatusType::OnHold => "on_hold",
        CollectionStatusType::Dropped => "dropped",
    }
}

fn user_out(user: &User) -> UserOut {
    UserOut {
        id: user.id,
        username: user.username.clone(),
        nickname: user.nickname.clone(),
        avatar: user.avatar.large.clone(),
        url: user.url.clone(),
    }
}

fn item_out(base: &SubjectBase) -> ItemOut {
    ItemOut {
        subject_id: base.id,
        name: base.name.clone(),
        name_cn: base.name_cn.clone(),
        kind: kind_name(base.subject_type()).to_string(),
        url: base.url.clone(),
    }
}

// ---------------------------------------------------------------------------
// Execution
// ---------------------------------------------------------------------------

/// Run one command against the service and produce its JSON value.
pub fn execute(service: &BgmService, cmd: Command) -> Result<serde_json::Value, String> {
    let err = |e: bangumi_core::CoreError| e.to_string();
    match cmd {
        Command::Mcp => Err("mcp 由 stdio 服务运行（见 mcp::run_stdio）".to_string()),
        Command::Help => Ok(serde_json::Value::String(format!("bangumi-cli {USAGE}"))),
        Command::Whoami => {
            require_login(service)?;
            let user = match service.me() {
                Ok(user) => user,
                Err(_) => service
                    .current_user()
                    .ok_or_else(|| "无法获取当前用户".to_string())?,
            };
            Ok(serde_json::to_value(user_out(&user)).unwrap())
        }
        Command::Progress => {
            require_login(service)?;
            let list = service
                .refresh_progress_data(bangumi_app::service::now_seconds())
                .map_err(err)?;
            let items: Vec<ProgressItemOut> = assemble_watch_progress(service, &list)
                .iter()
                .map(|wp| ProgressItemOut {
                    subject_id: wp.subject_id,
                    name: wp.name.clone(),
                    name_cn: wp.name_cn.clone(),
                    kind: kind_name(wp.kind).to_string(),
                    url: wp.url.clone(),
                    air_time: wp.air_time.clone(),
                    eps_watched: wp.watched_eps_count(),
                    eps_total: (wp.eps_count() >= 0).then_some(wp.eps_count()),
                    chap: wp.chap_status,
                    vol: wp.vol_status,
                    chap_total: wp.chap_count,
                    vol_total: wp.vol_count,
                    next_ep: wp.next_ep().map(|ep| ep.display_name()),
                })
                .collect();
            Ok(serde_json::json!({ "items": items }))
        }
        Command::Collections { kind } => {
            require_login(service)?;
            let collection = service.collections(kind).map_err(err)?;
            let groups: Vec<GroupOut> = collection
                .groups
                .iter()
                .map(|g| GroupOut {
                    status: g.status.api_type.clone(),
                    status_name: g.status.name.clone(),
                    count: g.count,
                    items: g.items.iter().map(|i| item_out(&i.subject)).collect(),
                })
                .collect();
            Ok(serde_json::json!({
                "kind": kind_name(kind),
                "name": collection.name_cn,
                "groups": groups,
            }))
        }
        Command::Calendar => {
            let days: Vec<CalendarDayOut> = service
                .calendar()
                .map_err(err)?
                .iter()
                .map(|day| CalendarDayOut {
                    weekday_id: day.weekday.id,
                    weekday: day.weekday.cn.clone(),
                    items: day
                        .items
                        .iter()
                        .map(|item| CalendarItemOut {
                            subject_id: item.base.id,
                            name: item.base.name.clone(),
                            name_cn: item.base.name_cn.clone(),
                            air_date: item.base.air_date.clone(),
                            rating: (item.rating.total > 0).then_some(item.rating.score),
                            rating_total: (item.rating.total > 0).then_some(item.rating.total),
                            rank: (item.rank != 0).then_some(item.rank),
                            doing: item.collection.doing,
                            status: item.status.map(|s| status_name(s).to_string()),
                        })
                        .collect(),
                })
                .collect();
            Ok(serde_json::json!({ "days": days }))
        }
        Command::Search { query, kind } => {
            let result = service.search(&query, kind, 0, 25).map_err(err)?;
            let results: Vec<ItemOut> = result.results.iter().map(|r| item_out(&r.base)).collect();
            Ok(serde_json::json!({
                "total": result.result_count,
                "results": results,
            }))
        }
        Command::AirSites { id } => {
            // Follow known merges without a subject detail request.
            let id = service.resolve_subject_id(id);
            Ok(serde_json::json!(SubjectSitesOut {
                subject_id: id,
                sites: AirSitesOut::lookup(service, id),
            }))
        }
        Command::Subject {
            id,
            include_air_sites,
        } => {
            let subject = service.subject(id).map_err(err)?;
            let episodes: Vec<EpisodeOut> = subject
                .eps
                .as_deref()
                .unwrap_or_default()
                .iter()
                .map(|ep| EpisodeOut {
                    id: ep.id,
                    sort: ep.sort,
                    name: ep.name.clone(),
                    name_cn: ep.name_cn.clone(),
                    airdate: ep.airdate.clone(),
                    duration: ep.duration.clone(),
                    comments: ep.comment,
                })
                .collect();
            let counts = &subject.collection;
            let out = SubjectOut {
                id: subject.base.id,
                name: subject.base.name.clone(),
                name_cn: subject.base.name_cn.clone(),
                kind: kind_name(subject.base.subject_type()).to_string(),
                url: subject.base.url.clone(),
                summary: subject.base.summary.clone(),
                air_date: subject.base.air_date.clone(),
                rank: subject.rank,
                rating: (subject.rating.total > 0).then_some(subject.rating.score),
                rating_total: subject.rating.total,
                collection: CountsOut {
                    wish: counts.wish,
                    collect: counts.collect,
                    doing: counts.doing,
                    on_hold: counts.on_hold,
                    dropped: counts.dropped,
                },
                episodes,
                sites: include_air_sites.then(|| AirSitesOut::lookup(service, subject.base.id)),
            };
            Ok(serde_json::to_value(out).unwrap())
        }
        Command::SeenThrough { subject, target } => seen::mark(service, subject, target),
        Command::EpSet {
            subject,
            ep,
            status,
        } => {
            require_login(service)?;
            let subject_large = service.subject_ep(subject).map_err(err)?;
            let episodes = subject_large.eps.unwrap_or_default();
            let target = episodes
                .iter()
                .find(|e| (e.sort - ep).abs() < 0.001)
                .or_else(|| episodes.iter().find(|e| e.id as f64 == ep))
                .ok_or_else(|| format!("条目 {subject} 没有集数为 {ep} 的章节"))?;
            let (id, sort) = (target.id, target.sort);
            service.set_ep_status(id, status).map_err(err)?;
            notify_gui(service, subject, Change::Episode { id, status });
            Ok(serde_json::json!({
                "subject_id": subject,
                "ep_id": id,
                "ep_sort": sort,
                "status": match status {
                    EpStatusType::Watched => "watched",
                    EpStatusType::Queue => "queue",
                    EpStatusType::Drop => "drop",
                    EpStatusType::Remove => "remove",
                },
            }))
        }
        Command::CollectionSet {
            subject,
            status,
            rating,
            comment,
        } => {
            require_login(service)?;
            let entry = service
                .update_collection(
                    subject,
                    status,
                    comment.as_deref().unwrap_or(""),
                    rating.unwrap_or(0),
                    false,
                )
                .map_err(err)?;
            if let Some(record) = service.cached_subject(subject).subject {
                notify_gui(
                    service,
                    subject,
                    Change::Collection {
                        kind: record.base.subject_type(),
                        status,
                        rating: entry.rating,
                        chapters: entry.ep_status,
                        volumes: entry.vol_status,
                    },
                );
            }
            Ok(serde_json::to_value(CollectionStatusOut {
                subject_id: subject,
                status: entry.status.api_type.clone(),
                status_name: entry.status.name.clone(),
                rating: entry.rating,
                comment: entry.comment.clone(),
                ep_status: entry.ep_status,
                vol_status: entry.vol_status,
                private: entry.private != 0,
            })
            .unwrap())
        }
        Command::CacheSize => Ok(serde_json::json!({ "cache_bytes": service.cache_file_len() })),
    }
}

/// The service of both entry points: one data directory, one cache, one
/// session, shared with the GUI in the same mode. `--demo` answers from
/// sample data and opens the isolated sibling demo profile.
pub fn build_service(demo: bool) -> Result<(BgmService, bangumi_app::store::Store), String> {
    let store = bangumi_app::store::Store::open_default_for(demo)
        .map_err(|_| "cannot open the data directory".to_string())?;
    let settings = store
        .load_json::<bangumi_view_logic::prefs::Settings>("settings.json")
        .unwrap_or_default();
    let transport: Box<dyn bangumi_app::Transport> = if demo {
        Box::new(bangumi_app::demo::DemoTransport)
    } else {
        Box::new(bangumi_app::UreqTransport::with_proxy(
            &settings.proxy_mode,
            &settings.proxy_url,
        ))
    };
    let service = BgmService::with_deferred_session(transport, store.clone(), demo);
    service.defer_cache_to_gui();
    Ok((service, store))
}

fn notify_gui(service: &BgmService, subject_id: i64, change: Change) {
    if let Some(user_id) = service.user_id() {
        let event = AccountChange {
            user_id,
            subject_id,
            change,
        };
        if event.send(service.store().dir()) {
            service.defer_cache_to_gui();
        }
    }
}

fn require_login(service: &BgmService) -> Result<(), String> {
    if !service.is_login() {
        return Err("未登录，请在使用同一数据目录的桌面端完成浏览器授权。".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn desktop_cli_usage_names_the_packaged_entry_point() {
        let error = parse_for(&args(&["unknown"]), "bangumi --cli").unwrap_err();
        assert!(error.contains("bangumi --cli [--demo]"));
        assert!(!error.contains("bangumi-cli"));
        assert_eq!(
            parse_for(&args(&["--demo", "cache-size"]), "bangumi --cli").unwrap(),
            (true, Command::CacheSize)
        );
    }

    #[test]
    fn only_the_desktop_starts_authorization() {
        assert!(!USAGE.contains("login"));
        assert!(parse(&args(&["login"])).is_err());
    }

    #[test]
    fn rejected_arguments_stay_out_of_errors() {
        let marker = "private-fixture";
        for input in [
            vec![marker],
            vec!["collections", marker],
            vec!["ep-set", "1", "2", marker],
            vec!["collection-set", "1", marker],
        ] {
            let message = parse(&args(&input)).unwrap_err();
            assert!(!message.contains(marker));
        }
    }

    #[test]
    fn parse_reads_the_command_table() {
        assert_eq!(parse(&[]).unwrap(), (false, Command::Help));
        assert_eq!(
            parse(&args(&["--demo", "collections", "anime"])).unwrap(),
            (
                true,
                Command::Collections {
                    kind: SubjectType::Anime
                }
            )
        );
        assert_eq!(
            parse(&args(&["ep-set", "12", "3", "watched"])).unwrap(),
            (
                false,
                Command::EpSet {
                    subject: 12,
                    ep: 3.0,
                    status: EpStatusType::Watched
                }
            )
        );
        assert_eq!(
            parse(&args(&[
                "collection-set",
                "12",
                "do",
                "--rating",
                "8",
                "--comment",
                "很",
                "好看"
            ]))
            .unwrap(),
            (
                false,
                Command::CollectionSet {
                    subject: 12,
                    status: CollectionStatusType::Do,
                    rating: Some(8),
                    comment: Some("很 好看".to_string()),
                }
            )
        );
    }

    #[test]
    fn subject_sites_are_opt_in_or_standalone() {
        assert_eq!(
            parse(&args(&["air-sites", "42"])).unwrap().1,
            Command::AirSites { id: 42 }
        );
        for (params, include_air_sites) in [
            (vec!["subject", "42"], false),
            (vec!["subject", "42", "--include-air-sites"], true),
            (vec!["subject", "--include-air-sites", "42"], true),
        ] {
            assert_eq!(
                parse(&args(&params)).unwrap().1,
                Command::Subject {
                    id: 42,
                    include_air_sites
                }
            );
        }
        for params in [
            vec!["air-sites"],
            vec!["air-sites", "0"],
            vec!["air-sites", "1.5"],
            vec!["air-sites", "1", "2"],
            vec!["subject", "1", "--unknown"],
        ] {
            assert!(parse(&args(&params)).is_err());
        }
    }

    #[test]
    fn parse_rejects_bad_input() {
        assert!(parse(&args(&["collections", "tv"])).is_err());
        assert!(parse(&args(&["ep-set", "1", "2", "seen"])).is_err());
        assert!(parse(&args(&["search"])).is_err());
        assert!(parse(&args(&["nope"])).is_err());
    }
}
