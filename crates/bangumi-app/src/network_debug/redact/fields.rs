//! Collection groups and totals both use "collects". Counts and private text can both use
//! "comment". Batch status replies use numeric subject IDs as keys.

use super::{MASK, Value, decimal};

pub(super) fn scrub(value: &mut Value, key: &str) {
    match value {
        Value::Object(obj) => {
            let account = ["username", "nickname", "avatar", "usergroup"]
                .iter()
                .any(|k| obj.contains_key(*k));
            let before = obj.len();
            obj.retain(|k, v| {
                match k.as_str() {
                    "id" | "name" | "name_cn" | "url" if account => *v = MASK.into(),
                    "user" | "user_id" | "username" | "nickname" | "avatar" | "sign"
                    | "comments" | "request" | "author" | "email" | "tag" | "tags"
                    | "access_token" | "refresh_token" | "client_secret" | "token" => {
                        *v = MASK.into()
                    }
                    "comment" if !v.is_number() => *v = MASK.into(),
                    "id" | "subject_id" | "subject_type" | "ep_id" | "type" | "code" | "total"
                    | "offset" | "limit" | "count" | "eps" | "eps_count" | "vols"
                    | "vols_count" | "ep_status" | "vol_status" | "sort" | "rating" | "score"
                    | "rank" | "air_weekday" | "results" | "status" | "watching" | "collect"
                    | "wish" | "do" | "doing" | "on_hold" | "dropped" | "media_id"
                    | "season_id" | "watched_eps" | "watched_vols" | "data" | "list" | "items"
                    | "subject" | "collection" | "result" | "result_count" | "media"
                    | "weekday" | "staff" | "characters" | "blogs" | "topics" | "images"
                    | "name" | "name_cn" | "date" | "air_date" | "updated_at" | "error"
                    | "message" | "private" | "summary" | "short_summary" | "collects"
                    | "lasttouch" | "duration" | "airdate" | "comment" | "desc" | "css_name"
                    | "url_name" | "cn_name" | "en" | "cn" | "ja" | "crt" | "role_name"
                    | "jobs" | "actors" | "topic" | "blog" | "title" | "replies" | "timestamp"
                    | "lastpost" | "main_id" | "dateline" | "url" | "image" | "platform"
                    | "nsfw" | "locked" | "ttl" => scrub(v, k),
                    "large" | "medium" | "common" | "small" | "grid" if key == "images" => {
                        scrub(v, k)
                    }
                    // Dynamic keys can contain credentials. Only keep rating
                    // buckets and subject IDs with an actual status object.
                    id if decimal(id)
                        && ((key == "count" && id.len() <= 2)
                            || (key.is_empty()
                                && v.get("type").is_some()
                                && v.get("id").is_some())) =>
                    {
                        scrub(v, k)
                    }
                    _ => return false,
                }
                true
            });
            if before != obj.len() {
                obj.insert("…".into(), MASK.into());
            }
        }
        Value::Array(array) => {
            for child in array {
                scrub(child, key);
            }
        }
        Value::String(text) if !text.is_empty() => {
            if !visible_string(key, text) {
                *value = MASK.into();
            }
        }
        _ => {}
    }
}

fn visible_string(key: &str, text: &mut String) -> bool {
    match key {
        "url" | "image" | "large" | "medium" | "common" | "small" | "grid" => {
            // Signed queries and user profiles never belong in a report.
            if let Some(end) = text.find(['?', '#']) {
                text.truncate(end);
            }
            public_link(text)
        }
        "type" | "status" => {
            matches!(
                text.as_str(),
                "wish"
                    | "collect"
                    | "do"
                    | "on_hold"
                    | "dropped"
                    | "Air"
                    | "Today"
                    | "NA"
                    | "watched"
                    | "queue"
                    | "drop"
                    | "remove"
                    | "anime"
                    | "book"
                    | "music"
                    | "game"
                    | "real"
            ) || decimal(text)
        }
        // Arbitrary errors can echo the request or an account.
        "error" | "message" => matches!(
            text.as_str(),
            "OK" | "ok"
                | "Accepted"
                | "Not Found"
                | "Forbidden"
                | "Unauthorized"
                | "Bad Request"
                | "Too Many Requests"
                | "Internal Server Error"
        ),
        "date" | "air_date" | "airdate" | "updated_at" | "dateline" => {
            text.len() <= 36
                && text
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b" -:TZ+.".contains(&b))
        }
        "name_cn" | "name" | "title" | "summary" | "short_summary" | "desc" | "duration"
        | "role_name" | "jobs" | "css_name" | "url_name" | "cn_name" | "en" | "cn" | "ja"
        | "platform" => {
            let lower = text.to_ascii_lowercase();
            ![
                "bearer ",
                "token=",
                "secret=",
                "authorization:",
                "cookie:",
                "://",
                "@",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
        }
        _ => decimal(text),
    }
}

fn public_link(url: &str) -> bool {
    let Some((host, path)) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .and_then(|s| s.split_once('/'))
    else {
        return false;
    };
    match host {
        "bgm.tv" | "bangumi.tv" | "chii.in" => matches!(
            path.split_once('/'),
            Some(("subject" | "ep" | "character" | "person" | "topic" | "blog", id)) if decimal(id)
        ),
        "lain.bgm.tv" | "lain.bangumi.tv" | "lain.chii.in" => public_image(path),
        _ => false,
    }
}

pub(super) fn public_image(path: &str) -> bool {
    (path.starts_with("pic/cover/") || path.starts_with("pic/crt/"))
        && path.len() <= 180
        && !path.contains("..")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        && matches!(
            path.rsplit_once('.'),
            Some((_, "jpg" | "png" | "jpeg" | "webp" | "gif" | "avif"))
        )
}
