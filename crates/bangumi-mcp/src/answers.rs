//! Stable tool output types keep API model changes out of MCP responses.
//! Adapted in role from Argus `automation/answers.rs`.

mod air_sites;
mod seen;

use self::air_sites::AirSitesOut;
use crate::tools::{EpisodeTarget, Task};
use bangumi_app::assemble_watch_progress;
use bangumi_app::protocol::{AccountChange, Change};
use bangumi_app::service::BgmService;
use bangumi_core::models::*;
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
struct Overview {
    user: Option<UserOut>,
    logged_in: bool,
    cache_bytes: u64,
    now_ms: i64,
    offset_seconds: i32,
}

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

fn current_user(service: &BgmService) -> Option<UserOut> {
    if !service.is_login() {
        return None;
    }
    let user = service.me().ok().or_else(|| service.current_user())?;
    Some(user_out(&user))
}

pub(super) fn answer(
    service: &BgmService,
    task: Task,
    now_ms: i64,
    offset_seconds: i32,
) -> Result<Value, String> {
    let err = |e: bangumi_core::CoreError| e.to_string();
    match task {
        Task::Overview => Ok(serde_json::json!(Overview {
            user: current_user(service),
            logged_in: service.is_login(),
            cache_bytes: service.cache_file_len(),
            now_ms,
            offset_seconds,
        })),
        Task::Progress => {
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
        Task::Collections { kind } => {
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
        Task::Calendar => {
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
        Task::Search { query, kind } => {
            let result = service.search(&query, kind, 0, 25).map_err(err)?;
            let results: Vec<ItemOut> = result.results.iter().map(|r| item_out(&r.base)).collect();
            Ok(serde_json::json!({
                "total": result.result_count,
                "results": results,
            }))
        }
        Task::AirSites { id } => {
            // Follow known merges without a subject detail request.
            let id = service.resolve_subject_id(id);
            Ok(serde_json::json!(SubjectSitesOut {
                subject_id: id,
                sites: AirSitesOut::lookup(service, id),
            }))
        }
        Task::Subject {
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
        Task::SeenThrough { subject, target } => seen::mark(service, subject, target),
        Task::EpSet {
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
        Task::CollectionSet {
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
        Task::CacheSize => Ok(serde_json::json!({ "cache_bytes": service.cache_file_len() })),
    }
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
mod tests;
