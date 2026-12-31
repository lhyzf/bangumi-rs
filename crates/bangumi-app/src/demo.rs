//! Synthetic accounts and progress for isolated demos and tests. Subject
//! covers are public CDN references. The service tries the public calendar
//! before falling back to this transport's sample week.

use crate::transport::{Transport, TransportError};
use bangumi_core::api::Request;
use bangumi_core::data::{DataSet, Item, Site, SiteMeta};
use serde_json::{Value, json};

pub struct DemoTransport;

impl Transport for DemoTransport {
    fn send(&self, req: &Request, _bearer: Option<&str>) -> Result<String, TransportError> {
        #[cfg(debug_assertions)]
        let mut trace = crate::network_debug::Trace::demo(req);
        // Smoke hook: hold the synthetic response so loading states can be
        // observed and screenshotted (`BANGUMI_DEMO_LATENCY_MS` = a delay in
        // milliseconds). Off by default; tests and demo runs are unaffected.
        if let Ok(ms) = std::env::var("BANGUMI_DEMO_LATENCY_MS")
            && let Ok(ms) = ms.parse::<u64>()
        {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        let url = req.url.as_str();
        // A directly navigable debug fixture for the response viewer.
        // Keep the response viewer fixture available offline.
        #[cfg(debug_assertions)]
        if url.starts_with("https://api.bgm.tv/subject/90005?") {
            for (url, bytes) in [
                (
                    "https://example.invalid/sample.bin",
                    b"\x00\xff\x80\x01".as_slice(),
                ),
                (
                    "https://lain.bgm.tv/pic/cover/l/demo.png",
                    include_bytes!("../../../resources/err_404.png").as_slice(),
                ),
            ] {
                let mut file = crate::network_debug::Trace::demo(&Request {
                    method: bangumi_core::api::Method::Get,
                    url: url.into(),
                    form: None,
                });
                file.body(bytes);
            }
        }
        let body = route(req, url).to_string();
        #[cfg(debug_assertions)]
        trace.body(body.as_bytes());
        Ok(body)
    }
}

fn route(req: &Request, url: &str) -> Value {
    // OAuth
    if url.contains("/oauth/access_token") {
        return token_json();
    }
    if url.contains("/oauth/token_status") {
        return token_json();
    }
    // Episode status writes
    if url.contains("/status/") || url.contains("/update/watched_eps") {
        return json!({"error": if url.contains("watched_eps") { "Accepted" } else { "OK" }});
    }
    if url.contains("/collection/") && url.contains("/update") {
        let id: i64 = url
            .split("/collection/")
            .nth(1)
            .and_then(|s| s.split('/').next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        let form = req.form.clone().unwrap_or_default();
        let status = form
            .iter()
            .find(|(k, _)| k == "status")
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| "do".into());
        // Echo what the caller sent so updates read back consistently.
        let rating = form
            .iter()
            .find(|(k, _)| k == "rating")
            .and_then(|(_, v)| v.parse::<i64>().ok())
            .unwrap_or(8);
        let comment = form
            .iter()
            .find(|(k, _)| k == "comment")
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| "演示短评".into());
        return collection_status_e(id, &status, rating, &comment);
    }
    if url.contains("/search/subject/") {
        let rest = url.split("/search/subject/").nth(1).unwrap_or("");
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        // `start`/`max_results` page the matches like the API does (the
        // fetch side paginates by request stride; a demo that re-delivered
        // the whole set on every page made 加载更多 re-append it).
        let param = |name: &str| -> Option<i64> {
            query.split('&').find_map(|pair| {
                let (k, v) = pair.split_once('=')?;
                (k == name).then(|| v.parse().ok()).flatten()
            })
        };
        return search_results(
            &percent_decode(path),
            param("start").unwrap_or(0),
            param("max_results").unwrap_or(20),
        );
    }
    if url.contains("/calendar") {
        // The live schedule is tried by `BgmService::calendar` first (with
        // the configured proxy); the sample week is its offline fallback.
        return calendar_json();
    }
    if let Some(rest) = url.split("/subject/").nth(1) {
        let id: i64 = rest
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        if id == 90003 {
            return json!({"code": 404, "error": "Not Found"});
        }
        if url.contains("/ep") && !url.contains("/update") {
            return subject_json(id, true);
        }
        return subject_json(id, false);
    }
    if url.contains("/progress") {
        let id: i64 = url
            .split("subject_id=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        return progress_json(id);
    }
    if url.contains("/collections?") {
        let param = |key: &str| {
            url.split_once('?')?.1.split('&').find_map(|pair| {
                let (k, v) = pair.split_once('=')?;
                (k == key).then(|| v.parse::<i64>().ok()).flatten()
            })
        };
        let kind = param("subject_type")
            .and_then(bangumi_core::models::SubjectType::from_value)
            .unwrap_or(bangumi_core::models::SubjectType::Anime);
        let status = param("type").unwrap_or(0);
        let grouped = collections_json(kind.api_value());
        if let Some(groups) = grouped[0]["collects"].as_array()
            && let Some(group) = groups.iter().find(|g| g["status"]["id"] == status)
        {
            let mut data = group["list"].clone();
            for entry in data.as_array_mut().into_iter().flatten() {
                entry["type"] = json!(status);
                entry["subject_type"] = json!(kind as i64);
                entry["updated_at"] = json!(format!("2024-01-0{status}T00:00:00Z"));
                entry["subject"]["date"] = entry["subject"]["air_date"].clone();
                entry["subject"]["short_summary"] = entry["subject"]["summary"].clone();
            }
            return json!({"data":data,"total":group["count"]});
        }
        return json!({"data":[],"total":0});
    }
    if url.contains("/collections/") {
        // The type is the path segment after `/collections/`; the request's
        // query (`?app_id=…`) must not ride along or every type falls back
        // to the anime set (a category switch still showed the
        // previous category's cache).
        let kind = url
            .split("/collections/")
            .nth(1)
            .and_then(|s| s.split('?').next())
            .unwrap_or("anime");
        return collections_json(kind);
    }
    if url.contains("cat=all_watching") {
        return watching_json();
    }
    if url.contains("/collection?ids=") {
        return status_map_json();
    }
    if url.contains("/collection/") {
        let id: i64 = url
            .split("/collection/")
            .nth(1)
            .and_then(|s| s.split('/').next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        return collection_status_e(id, "do", 8, "演示短评");
    }
    if url.contains("/user/") {
        return user_json();
    }
    if url.contains("jsdelivr") {
        return demo_dataset_json();
    }
    if url.contains("github.com") {
        return json!([{"name": "v0.3.100"}]);
    }
    json!({})
}

/// Decode `%XX` sequences in a path segment.
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(byte) = u8::from_str_radix(&input[i + 1..i + 3], 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// Sample content
// ---------------------------------------------------------------------------

fn token_json() -> Value {
    json!({
        "access_token": "demo-token",
        "expires_in": 604800,
        "expires": 9999999999i64,
        "token_type": "Bearer",
        "scope": "",
        "refresh_token": "demo-refresh",
        "user_id": 1
    })
}

fn user_json() -> Value {
    json!({
        "id": 1, "url": "https://bgm.tv/user/demo", "username": "demo",
        "nickname": "演示用户",
        "avatar": {},
        "sign": "这是演示账号", "usergroup": 10
    })
}

/// (id, 中文名, 原名, type, air_date, eps, aired, score, rank, doing)
fn subjects() -> Vec<SubjectRow> {
    vec![
        (
            1,
            "迷宫饭",
            "ダンジョン飯",
            2,
            "2024-01-04",
            24,
            24,
            8.6,
            42,
            12034,
        ),
        (
            2,
            "葬送的芙莉莲",
            "葬送のフリーレン",
            2,
            "2023-09-29",
            28,
            28,
            8.9,
            12,
            20315,
        ),
        (
            3,
            "孤独摇滚！",
            "ぼっち・ざ・ろっく！",
            2,
            "2022-10-08",
            12,
            12,
            8.7,
            25,
            9812,
        ),
        (4, "三体", "三体", 1, "2008-01-01", 30, 30, 8.8, 31, 0),
        (
            5,
            "最终幻想 XVI",
            "ファイナルファンタジーXVI",
            4,
            "2023-06-22",
            0,
            0,
            7.9,
            0,
            0,
        ),
        (
            6,
            "赛博朋克：边缘行者",
            "Cyberpunk: Edgerunners",
            2,
            "2022-09-13",
            10,
            10,
            8.5,
            66,
            5210,
        ),
    ]
}

/// Public images.common paths for the six works above. Keep local IDs and
/// simulated progress independent of the catalog. Never reuse a subject
/// picture for an unrelated user, person or an unknown ID.
fn subject_images(id: i64) -> Value {
    let path = match id {
        1 => "c5/88/395378_jztpO.jpg",
        2 => "13/c5/400602_ZI8Y9.jpg",
        3 => "e2/e7/328609_2EHLJ.jpg",
        4 => "da/52/9585_ZhcrW.jpg",
        5 => "ec/55/254463_U01uJ.jpg",
        6 => "39/83/309311_dJU58.jpg",
        _ => return json!({}),
    };
    json!({
        "large": format!("https://lain.bgm.tv/pic/cover/l/{path}"),
        "common": format!("https://lain.bgm.tv/r/400/pic/cover/l/{path}")
    })
}

/// A fixture row: `(id, name_cn, name, type, air_date, eps, aired, score, rank, doing)`.
type SubjectRow = (
    i64,
    &'static str,
    &'static str,
    i64,
    &'static str,
    i64,
    i64,
    f64,
    i64,
    i64,
);

/// The fixture for `id`, synthesised for unknown ids.
///
/// The demo schedule comes from the real API even in demo mode, so pages can
/// ask for subject ids the canned fixtures never heard of; every lookup must
/// fall back instead of panicking (a panic on a background thread aborts the
/// whole process).
fn fixture(id: i64) -> SubjectRow {
    // Direct navigation fixtures, kept out of the ordinary demo lists.
    match id {
        90001 => {
            return (
                id,
                "星海邮局",
                "星の海を旅する小さな郵便局の配達員が、遠い未来から届いた手紙を抱えて銀河の果てにある最後の島を目指す物語",
                2,
                "2024-01-01",
                12,
                12,
                7.0,
                0,
                100,
            );
        }
        90002 => return (id, "", "月下航路", 1, "2024-01-01", 0, 0, 7.0, 0, 100),
        // Fits beside the cover at desktop width only if the title can span the histogram.
        90007 => {
            return (
                id,
                "星海邮局的见习邮差今天也在寻找最后一座岛",
                "星海郵便局の見習い配達員",
                2,
                "2024-01-01",
                12,
                12,
                6.9,
                0,
                100,
            );
        }
        // A multi-page redacted episode preview with public comment counts.
        #[cfg(debug_assertions)]
        90006 => {
            return (
                id,
                "星海航线",
                "Star Routes",
                2,
                "2024-01-01",
                120,
                120,
                7.0,
                0,
                100,
            );
        }
        _ => {}
    }
    subjects().into_iter().find(|s| s.0 == id).unwrap_or((
        id,
        "演示条目",
        "Demo Subject",
        2,
        "2024-01-01",
        12,
        12,
        7.0,
        0,
        100,
    ))
}

fn base_subject(id: i64) -> Value {
    let s = fixture(id);
    // Subject 5 is the demo's empty-summary fixture: its detail page must
    // collapse the whole 简介 section (heading included).
    let summary = if id == 5 {
        String::new()
    } else {
        let title = if s.1.is_empty() { s.2 } else { s.1 };
        format!("{title}：这是演示用的条目简介。")
    };
    json!({
        "id": s.0, "url": format!("https://bgm.tv/subject/{}", s.0),
        "type": s.3, "name": s.2, "name_cn": s.1, "summary": summary,
        "air_date": s.4, "air_weekday": 4, "images": subject_images(s.0)
    })
}

fn rating_json(id: i64) -> Value {
    let s = fixture(id);
    json!({
        "total": 12345, "score": s.7,
        "count": {"10": 3210, "9": 4120, "8": 2890, "7": 1320, "6": 520, "5": 180, "4": 60, "3": 25, "2": 12, "1": 8}
    })
}

fn collection_counts(id: i64) -> Value {
    let s = fixture(id);
    json!({"wish": 5120, "collect": 23456, "doing": s.9, "on_hold": 890, "dropped": 321})
}

fn eps_json(id: i64) -> Value {
    let s = fixture(id);
    let mut eps = Vec::new();
    for i in 1..=s.5.max(0) {
        let aired = i <= s.6;
        eps.push(json!({
            "id": id * 1000 + i, "url": format!("https://bgm.tv/ep/{}", id * 1000 + i),
            "type": 0,
            "sort": i, "name": format!("第{i}话"), "name_cn": format!("第{i}话"),
            "duration": "24m", "airdate": format!("2024-01-{:02}", (i % 28) + 1),
            "comment": 120 + i,
            "desc": "演示章节", "status": if aired { "Air" } else { "NA" }
        }));
    }
    // A couple of specials so the grouping shows more than 本篇.
    if s.3 == 2 {
        eps.push(json!({
            "id": id * 1000 + 901, "url": format!("https://bgm.tv/ep/{}", id * 1000 + 901),
            "type": 1, "sort": 901, "name": "特别篇", "name_cn": "特别篇",
            "duration": "24m", "airdate": "2024-02-01", "comment": 12,
            "desc": "", "status": "Air"
        }));
    }
    json!(eps)
}

fn subject_json(id: i64, eps_only: bool) -> Value {
    let s = fixture(id);
    let mut v = base_subject(id);
    if eps_only {
        v["eps"] = eps_json(id);
        return v;
    }
    v["eps_count"] = if s.5 > 0 { json!(s.5) } else { Value::Null };
    v["vols_count"] = Value::Null;
    v["rank"] = json!(s.8);
    v["rating"] = rating_json(id);
    v["collection"] = collection_counts(id);
    v["eps"] = eps_json(id);
    v["crt"] = json!([
        {"id": 11, "url": "https://bgm.tv/character/11", "name": "芙莉莲", "name_cn": "芙莉莲",
         "images": {}, "role_name": "主角", "comment": 0, "collects": 3000,
         "actors": [{"id": 12, "url": "https://bgm.tv/person/12", "name": "种崎敦美", "images": {}}]},
        {"id": 13, "url": "https://bgm.tv/character/13", "name": "费伦", "name_cn": "费伦",
         "images": {}, "role_name": "主角", "comment": 0, "collects": 2000,
         "actors": [{"id": 14, "url": "https://bgm.tv/person/14", "name": "市之濑加那", "images": {}}]},
        // Fictional layout fixtures: a character with no credited actor (no
        // CV line may be drawn) and an original name long enough to wrap in
        // a 260 px column.
        {"id": 15, "url": "https://bgm.tv/character/15", "name": "スカーレット", "name_cn": "斯卡雷特",
         "images": {}, "role_name": "配角", "comment": 0, "collects": 100,
         "actors": []},
        {"id": 16, "url": "https://bgm.tv/character/16",
         "name": "シャーロット・有坂・アンダーソン", "name_cn": "夏洛特·有坂·安德森",
         "images": {}, "role_name": "配角", "comment": 0, "collects": 80,
         "actors": [{"id": 17, "url": "https://bgm.tv/person/17", "name": "架空声優A", "images": {}}]},
        // Fictional fixture for bracket kinsoku: the parenthetical Chinese
        // name is long enough to wrap inside it, and the closing bracket must
        // travel with its previous grapheme.
        {"id": 18, "url": "https://bgm.tv/character/18",
         "name": "ミナセ・ソラ", "name_cn": "水无濑空（架空演出、作画总监修、制作进行等职）",
         "images": {}, "role_name": "配角", "comment": 0, "collects": 60,
         "actors": [{"id": 19, "url": "https://bgm.tv/person/19", "name": "架空声優B", "images": {}}]}
    ]);
    v["staff"] = json!([
        {"id": 21, "url": "https://bgm.tv/person/21", "name": "斋藤圭一郎", "name_cn": "斋藤圭一郎",
         "images": {}, "role_name": "", "comment": 0, "collects": 500, "jobs": ["导演", "演出"]},
        // The same long-name fixture for the staff card's name row.
        {"id": 22, "url": "https://bgm.tv/person/22",
         "name": "シャルロッテ・フォン・アンダーソン・ベルガー", "name_cn": "夏洛特·冯·安德森·贝尔格",
         "images": {}, "role_name": "", "comment": 0, "collects": 120, "jobs": ["导演"]}
    ]);
    v["topic"] = json!([
        {"id": 31, "url": "https://bgm.tv/topic/31", "title": "讨论：这部作品为什么好看",
         "main_id": 0, "timestamp": 1717200000, "lastpost": 1717300000, "replies": 42,
         "user": {"id": 2, "url": "https://bgm.tv/user/2", "username": "otaku", "nickname": "阿宅",
                  "avatar": {}, "sign": "", "usergroup": 10}}
    ]);
    v["blog"] = json!([
        {"id": 41, "url": "https://bgm.tv/blog/41", "title": "感想：一口气看完",
         "summary": "非常精彩的改编……\r\n推荐给所有人。", "image": "", "replies": 8,
         "timestamp": 1717200000, "dateline": "2024-6-1 16:41",
         "user": {"id": 2, "url": "https://bgm.tv/user/2", "username": "otaku", "nickname": "阿宅",
                  "avatar": {}, "sign": "", "usergroup": 10}}
    ]);
    // Direct navigation fixture for inspecting a multi-page JSON body.
    // The client ignores this extra field, but the HTTP inspector sees it.
    #[cfg(debug_assertions)]
    if id == 90004 {
        v["zz_inspector"] = json!({
            "samples": vec!["网络调试演示数据 · A fictional record with Unicode text 📚"; 20_000],
            "tail": "end-of-document"
        });
    }
    v
}

fn progress_json(id: i64) -> Value {
    let s = subjects().into_iter().find(|s| s.0 == id);
    let watched = match id {
        1 => 23,
        2 => 28,
        3 => 12,
        _ => 0,
    };
    let mut eps = Vec::new();
    if let Some(s) = s {
        for i in 1..=watched.min(s.5) {
            eps.push(json!({
                "id": id * 1000 + i,
                "status": {"id": 2, "css_name": "Watched", "url_name": "watched", "cn_name": "看过"}
            }));
        }
    }
    json!({"subject_id": id, "eps": eps})
}

fn collection_status_e(_id: i64, status: &str, rating: i64, comment: &str) -> Value {
    let (id_num, name) = match status {
        "wish" => (1, "想看"),
        "collect" => (2, "看过"),
        "do" => (3, "在看"),
        "on_hold" => (4, "搁置"),
        _ => (5, "抛弃"),
    };
    json!({
        "status": {"id": id_num, "type": status, "name": name},
        "rating": rating, "comment": comment, "tag": ["演示"],
        "ep_status": 12, "vol_status": 0, "lasttouch": 1717200000i64, "private": 0,
        "user": user_json()
    })
}

fn status_map_json() -> Value {
    let mut map = serde_json::Map::new();
    for (id, ..) in subjects() {
        let status = match id {
            1 | 2 | 4 => "do",
            3 | 6 => "collect",
            _ => "wish",
        };
        let (id_num, name) = match status {
            "wish" => (1, "想看"),
            "collect" => (2, "看过"),
            _ => (3, "在看"),
        };
        map.insert(
            id.to_string(),
            json!({"id": id_num, "type": status, "name": name}),
        );
    }
    Value::Object(map)
}

fn watching_json() -> Value {
    let mut list = Vec::new();
    for (id, watched, lasttouch) in [
        (1i64, 23i64, 1717200000i64),
        (2, 28, 1717100000),
        (4, 12, 1717000000),
    ] {
        let s = fixture(id);
        let mut subj = base_subject(id);
        subj["eps_count"] = if s.5 > 0 { json!(s.5) } else { Value::Null };
        subj["vols_count"] = if id == 4 { json!(1) } else { Value::Null };
        subj["collection"] = collection_counts(id);
        list.push(json!({
            "name": s.1, "subject_id": id, "ep_status": watched, "vol_status": 0,
            "lasttouch": lasttouch,
            "subject": subj
        }));
    }
    json!(list)
}

fn collections_json(kind: &str) -> Value {
    let kind_ids: Vec<i64> = subjects()
        .into_iter()
        .filter(|s| {
            s.3 == match kind {
                "book" => 1,
                "music" => 3,
                "game" => 4,
                "real" => 6,
                _ => 2,
            }
        })
        .map(|s| s.0)
        .collect();
    let mut groups = Vec::new();
    // Distinct subjects per status group, like a real collection.
    let (do_ids, rest) = kind_ids.split_at(kind_ids.len().min(2));
    let (collect_ids, wish_ids) = rest.split_at(rest.len().min(2));
    for (status, name, ids) in [
        ("do", "在看", do_ids),
        ("collect", "看过", collect_ids),
        ("wish", "想看", wish_ids),
    ] {
        let items: Vec<Value> = ids
            .iter()
            .map(|id| json!({"subject_id": id, "subject": base_subject(*id)}))
            .collect();
        if items.is_empty() {
            continue;
        }
        // `count` is the status' whole collection while `list` holds at most
        // one page of it (the endpoint's `max_results=25`; verified against
        // the live API — e.g. one account's 在看 answered count 30, list 25).
        // The fixture mirrors that shape so the group headers' server-count
        // rule is what the demo screens show.
        let count = match status {
            "do" => 24,
            "collect" => 137,
            _ => 8,
        };
        groups.push(json!({
            "status": {"id": match status { "do" => 3, "collect" => 2, _ => 1 }, "type": status, "name": name},
            "count": count, "list": items
        }));
    }
    json!([{
        "type": match kind { "book" => 1, "music" => 3, "game" => 4, "real" => 6, _ => 2 },
        "name": kind, "name_cn": kind, "collects": groups
    }])
}

fn calendar_json() -> Value {
    let all = subjects();
    let mut out = Vec::new();
    for day in 1..=7i64 {
        // Every day gets one or two works so the week looks alive.
        let picks: Vec<i64> = all
            .iter()
            .enumerate()
            .filter(|(i, _)| (*i as i64) % 7 == day - 1)
            .map(|(_, s)| s.0)
            .chain(if day == 3 { Some(5) } else { None })
            .chain(if day == 6 { Some(1) } else { None })
            .collect();
        let items: Vec<Value> = picks
            .into_iter()
            .map(|id| {
                let mut v = base_subject(id);
                v["rank"] = json!(fixture(id).8);
                v["rating"] = rating_json(id);
                v["collection"] = collection_counts(id);
                v
            })
            .collect();
        out.push(json!({
            "weekday": {"en": format!("Day{day}"), "cn": format!("星期{day}"), "ja": "", "id": day},
            "items": items
        }));
    }
    json!(out)
}

/// The demo search, paged like the API: `results` stays the total match
/// count while `list` carries only the `start`..`start + max_results`
/// slice, so incremental loading pages through it exactly as it would
/// through the live endpoint.
fn search_results(keyword: &str, start: i64, max_results: i64) -> Value {
    let kw = keyword.to_lowercase();
    let matches: Vec<Value> = subjects()
        .into_iter()
        .filter(|s| {
            kw.is_empty() || s.1.to_lowercase().contains(&kw) || s.2.to_lowercase().contains(&kw)
        })
        .map(|s| {
            let mut v = base_subject(s.0);
            v["status"] = status_map_json()[s.0.to_string()].clone();
            v
        })
        .collect();
    let total = matches.len();
    let start = start.max(0) as usize;
    let end = start.saturating_add(max_results.max(0) as usize).min(total);
    let page = if start < total {
        matches[start..end].to_vec()
    } else {
        Vec::new()
    };
    json!({"results": total, "list": page})
}

// ---------------------------------------------------------------------------
// Demo bangumi-data dataset
// ---------------------------------------------------------------------------

fn demo_dataset_json() -> Value {
    json!({
        "siteMeta": {
            "bangumi": {"title": "Bangumi", "urlTemplate": "https://bgm.tv/subject/{{id}}", "type": "info"},
            "bilibili": {"title": "哔哩哔哩", "urlTemplate": "https://bangumi.bilibili.com/anime/{{id}}", "type": "onair"},
            "netflix": {"title": "Netflix", "urlTemplate": "https://www.netflix.com/title/{{id}}", "type": "onair"},
            "mcbbs": {"title": "搜索站点", "urlTemplate": "https://example.com/search?q={{id}}", "type": "resource"},
            "contoso": {"title": "Contoso 动画", "urlTemplate": "https://example.com/contoso/{{id}}", "type": "onair"},
            "contoso-hk": {"title": "Contoso 动画（港澳台）", "urlTemplate": "https://example.com/contoso-hk/{{id}}", "type": "onair"},
            "contoso-channel": {"title": "Contoso中文官方動畫頻道", "urlTemplate": "https://example.com/contoso-channel/{{id}}", "type": "onair"},
            "fabrikam": {"title": "Fabrikam Anime", "urlTemplate": "https://example.com/fabrikam/{{id}}", "type": "onair"},
            "northwind": {"title": "Northwind 放送", "urlTemplate": "https://example.com/northwind/{{id}}", "type": "onair"},
            "tailspin": {"title": "Tailspin Toons", "urlTemplate": "https://example.com/tailspin/{{id}}", "type": "onair"},
            "wingtip": {"title": "Wingtip Animation", "urlTemplate": "https://example.com/wingtip/{{id}}", "type": "onair"},
            "proseware": {"title": "Proseware番剧", "urlTemplate": "https://example.com/proseware/{{id}}", "type": "onair"},
            "adatum": {"title": "Adatum Anime", "urlTemplate": "https://example.com/adatum/{{id}}", "type": "onair"},
            "litware": {"title": "Litware 首映", "urlTemplate": "https://example.com/litware/{{id}}", "type": "onair"},
            "blue-yonder": {"title": "Blue Yonder动画台", "urlTemplate": "https://example.com/blue-yonder/{{id}}", "type": "onair"},
            "wide-world": {"title": "Wide World Importers 动画频道", "urlTemplate": "https://example.com/wide-world/{{id}}", "type": "onair"}
        },
        "items": [
            {
                "title": "迷宫饭", "titleTranslate": {"zh-Hans": ["迷宫饭"], "zh-Hant": [], "en": [], "ja": []},
                "type": "tv", "lang": "ja", "officialSite": "",
                "begin": "2024-01-04T00:00:00Z", "end": "2024-06-13T00:00:00Z",
                "broadcast": "R/2024-01-04T12:00:00Z/P7D", "comment": "",
                "sites": [
                    {"site": "bangumi", "id": "1"},
                    {"site": "bilibili", "id": "41022", "broadcast": "R/2024-01-04T12:00:00Z/P7D"}
                ]
            },
            {
                "title": "葬送的フリーレン", "titleTranslate": {"zh-Hans": ["葬送的芙莉莲"], "zh-Hant": [], "en": [], "ja": []},
                "type": "tv", "lang": "ja", "officialSite": "",
                "begin": "2023-09-29T00:00:00Z", "end": "2024-03-22T00:00:00Z",
                "broadcast": "R/2023-09-29T12:00:00Z/P7D", "comment": "",
                "sites": [
                    {"site": "bangumi", "id": "2"},
                    {"site": "bilibili", "id": "35421", "broadcast": "R/2023-09-29T12:00:00Z/P7D"}
                ]
            }
        ]
    })
}

/// The embedded demo dataset as typed data.
pub fn demo_dataset() -> DataSet {
    let value = demo_dataset_json();
    let mut set: DataSet = serde_json::from_value(value).unwrap_or_default();
    // Fallbacks keep the demo links usable even when a site template is odd.
    for item in &mut set.items {
        for site in &mut item.sites {
            if site.url.is_none() {
                site.url = Some(format!("https://example.com/{}", site.id));
            }
        }
    }
    let _ = (Item::default(), Site::default(), SiteMeta::default());
    set
}

/// A subject link for the demo dataset lookup.
pub fn demo_air_sites(subject_id: i64) -> Vec<(String, String)> {
    let set = demo_dataset();
    let order: Vec<String> = set.site_meta.keys().cloned().collect();
    if let Some(item) = set.item_by_bangumi_id(subject_id) {
        set.air_sites(item, &order)
            .into_iter()
            .map(|s| (s.title, s.url))
            .collect()
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangumi_core::api::Method;

    #[test]
    fn public_covers_are_limited_to_their_demo_subjects() {
        for (id, ..) in subjects() {
            let subject = base_subject(id);
            assert!(
                subject["images"]["common"]
                    .as_str()
                    .is_some_and(|url| url.starts_with("https://lain.bgm.tv/r/400/pic/cover/l/"))
            );
            assert_eq!(subject["id"], id);
        }
        assert_eq!(base_subject(90001)["images"], json!({}));
        assert_eq!(user_json()["avatar"], json!({}));
        let subject = subject_json(2, false);
        assert_eq!(subject["crt"][0]["images"], json!({}));
        assert_eq!(subject["blog"][0]["user"]["avatar"], json!({}));
    }

    #[test]
    fn routes_every_endpoint() {
        let t = DemoTransport;
        for url in [
            "https://api.bgm.tv/user/1",
            "https://api.bgm.tv/user/1/collection?cat=all_watching&responseGroup=medium",
            "https://api.bgm.tv/user/1/collections/anime?max_results=25",
            "https://api.bgm.tv/subject/1?responseGroup=large",
            "https://api.bgm.tv/subject/1/ep",
            "https://api.bgm.tv/collection/1",
            "https://api.bgm.tv/user/1/collection?ids=1,2",
            "https://api.bgm.tv/user/1/progress?subject_id=1",
            "https://api.bgm.tv/calendar",
            "https://api.bgm.tv/search/subject/abc?type=&responseGroup=small&start=0&max_results=20",
            "https://bgm.tv/oauth/access_token",
        ] {
            let req = Request {
                method: Method::Get,
                url: url.into(),
                form: None,
            };
            let body = t.send(&req, None).unwrap();
            assert!(!body.is_empty(), "empty body for {url}");
            assert!(
                serde_json::from_str::<Value>(&body).is_ok(),
                "bad json for {url}"
            );
        }
    }

    /// The demo search pages like the live API: `results` stays the total
    /// match count while `list` is only the `start`..`start + max_results`
    /// slice — a demo that re-delivered the whole set made the incremental
    /// loader re-append every page.
    #[test]
    fn search_pages_slice_the_matches() {
        let t = DemoTransport;
        let page = |start: i64, max: i64| -> Value {
            let req = Request {
                method: Method::Get,
                url: format!(
                    "https://api.bgm.tv/search/subject/?type=&responseGroup=small&start={start}&max_results={max}"
                ),
                form: None,
            };
            serde_json::from_str(&t.send(&req, None).unwrap()).unwrap()
        };
        let first = page(0, 2);
        let total = first["results"].as_i64().unwrap();
        assert!(total > 2, "demo search should match more than one page");
        assert_eq!(first["list"].as_array().unwrap().len(), 2);
        // The next page carries the following slice — never page one again.
        let second = page(2, 2);
        assert_eq!(second["results"].as_i64(), Some(total));
        assert_ne!(first["list"], second["list"]);
        // Past the end: an empty page, same total.
        let past = page(total, 2);
        assert_eq!(past["results"].as_i64(), Some(total));
        assert!(past["list"].as_array().unwrap().is_empty());
    }

    /// The demo schedule comes from the real API, so pages can name subject
    /// ids the fixtures never had; unknown ids must fall back, never panic
    /// (a panic on the job thread aborts the whole process).
    #[test]
    fn unknown_subject_ids_never_panic() {
        let t = DemoTransport;
        for url in [
            "https://api.bgm.tv/subject/8102?responseGroup=large",
            "https://api.bgm.tv/subject/8102/ep",
            "https://api.bgm.tv/collection/8102",
            "https://api.bgm.tv/user/1/progress?subject_id=8102",
        ] {
            let req = Request {
                method: Method::Get,
                url: url.into(),
                form: None,
            };
            let body = t.send(&req, None).expect("unknown id must not panic");
            assert!(
                serde_json::from_str::<Value>(&body).is_ok(),
                "bad json for {url}"
            );
        }
        // The synthesised fixture keeps the requested id in the payload.
        assert_eq!(base_subject(8102)["id"], json!(8102));
    }
}
