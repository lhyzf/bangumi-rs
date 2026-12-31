//! Build the safe list, preview and copy report independently of the
//! in-memory original. Never use raw content as a fallback for these views.

use bangumi_core::api::Request;
use bangumi_core::models::{CollectionStatusType, SubjectType};
use serde_json::Value;
use std::fmt::Write;

mod fields;

const MASK: &str = "•••";
const MAX_PREVIEW: usize = 2 * 1024 * 1024;
const MAX_JSON: usize = 1024 * 1024;

/// Optional filters for individual v0 status pages.
/// Never keep the account path or a raw query parameter.
pub(super) fn collection(url: &str) -> Option<(SubjectType, CollectionStatusType)> {
    let (path, query) = url
        .strip_prefix("https://api.bgm.tv/v0/users/")?
        .split_once('?')?;
    if !path.ends_with("/collections") {
        return None;
    }
    let number = |key| {
        query.split('&').find_map(|field| {
            let (name, value) = field.split_once('=')?;
            if name == key {
                value.parse::<i64>().ok()
            } else {
                None
            }
        })
    };
    Some((
        SubjectType::from_value(number("subject_type")?)?,
        CollectionStatusType::from_value(number("type")?)?,
    ))
}

pub(super) fn can_preview(url: &str) -> bool {
    url.starts_with("https://api.bgm.tv/")
        || url.starts_with("https://api.bilibili.com/")
        || url.starts_with("https://api.github.com/repos/bangumi-data/")
}

pub(super) fn endpoint(url: &str) -> String {
    let url = url.split('#').next().unwrap_or_default();
    let (address, query) = url.split_once('?').unwrap_or((url, ""));
    let Some((scheme @ ("http" | "https"), rest)) = address.split_once("://") else {
        return MASK.into();
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let safe_path = match host {
        "api.bgm.tv" => {
            let mut pieces = Vec::new();
            let mut previous = "";
            for part in path.split('/').take(9) {
                let segment = match (previous, part) {
                    ("user" | "users", _) => ":user",
                    ("collections", "anime" | "book" | "music" | "game" | "real") => part,
                    ("subject", _) if path.starts_with("search/") => ":query",
                    (
                        _,
                        "v0" | "users" | "user" | "collection" | "collections" | "subject" | "ep"
                        | "status" | "update" | "calendar" | "search" | "progress" | "watched_eps"
                        | "watched" | "drop" | "queue" | "remove",
                    ) => part,
                    (_, id) if decimal(id) => id,
                    _ => MASK,
                };
                pieces.push(segment);
                previous = part;
            }
            pieces.join("/")
        }
        "bgm.tv" if matches!(path, "oauth/access_token" | "oauth/token_status") => path.into(),
        "api.bilibili.com" if path == "pgc/review/user" => path.into(),
        "api.github.com" if path == "repos/bangumi-data/bangumi-data/tags" => path.into(),
        "cdn.jsdelivr.net" if path == "npm/bangumi-data@0.3/dist/data.json" => path.into(),
        "lain.bgm.tv" | "lain.bangumi.tv" | "lain.chii.in" if fields::public_image(path) => {
            path.into()
        }
        "lain.bgm.tv" | "lain.bangumi.tv" | "lain.chii.in" => match path.split('/').nth(1) {
            Some("cover") => "pic/cover/…".into(),
            Some("user") => "pic/user/…".into(),
            Some("crt") => "pic/crt/…".into(),
            _ => "pic/…".into(),
        },
        _ => return format!("{scheme}://{MASK}/…"),
    };
    let mut result = format!("{scheme}://{host}/{safe_path}");
    if !query.is_empty() {
        // Display only validated filters, paging and public resource IDs.
        for (index, pair) in query.split('&').take(10).enumerate() {
            result.push(if index == 0 { '?' } else { '&' });
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let visible = match key {
                "subject_type" | "offset" | "limit" | "subject_id" | "start" | "max_results"
                | "media_id" => decimal(value),
                "type" => value.is_empty() || decimal(value),
                "cat" => value == "all_watching",
                "responseGroup" => matches!(value, "small" | "medium" | "large"),
                "ids" => value.len() <= 400 && value.split(',').all(decimal),
                "app_id" | "access_token" | "token" | "code" | "state" => false,
                _ => {
                    result.push_str("•••=…");
                    continue;
                }
            };
            let _ = write!(result, "{key}={}", if visible { value } else { "…" });
        }
    }
    result
}

fn decimal(text: &str) -> bool {
    !text.is_empty() && text.len() <= 19 && text.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn form(req: &Request) -> String {
    let Some(fields) = &req.form else {
        return String::new();
    };
    let mut details = String::from("Content-Type: application/x-www-form-urlencoded\n\n");
    if !can_preview(&req.url) && !req.url.starts_with("https://bgm.tv/oauth/") {
        details.push_str(MASK);
        return details;
    }
    for (key, value) in fields.iter().take(12) {
        let safe = match key.as_str() {
            "subject_id" | "watched_eps" | "watched_vols" | "rating" | "privacy"
                if decimal(value) =>
            {
                value.as_str()
            }
            "ep_id" if value.len() < 256 && value.split(',').all(decimal) => value.as_str(),
            "status"
                if matches!(
                    value.as_str(),
                    "wish" | "collect" | "do" | "on_hold" | "dropped"
                ) =>
            {
                value.as_str()
            }
            "grant_type" if matches!(value.as_str(), "authorization_code" | "refresh_token") => {
                value.as_str()
            }
            "comment" | "client_id" | "client_secret" | "redirect_uri" | "code"
            | "access_token" | "refresh_token" => MASK,
            _ => {
                details.push_str("•••\n");
                continue;
            }
        };
        let _ = writeln!(details, "{key} = {safe}");
    }
    details
}

pub(super) fn request_headers(req: &ureq::Request) -> String {
    let mut details = String::new();
    if req.header("User-Agent") == Some(crate::USER_AGENT) {
        let _ = writeln!(details, "User-Agent: {}", crate::USER_AGENT);
    }
    for key in ["Accept", "Accept-Encoding", "Accept-Language", "Range"] {
        if let Some(value) = req.header(key) {
            let _ = writeln!(details, "{key}: {value}");
        }
    }
    for key in [
        "Cookie",
        "Authorization",
        "Proxy-Authorization",
        "X-Api-Key",
    ] {
        if req.has(key) {
            let _ = writeln!(details, "{key}: {MASK}");
        }
    }
    details
}

pub(super) fn response_headers(resp: &ureq::Response) -> String {
    let mut details = String::new();
    for key in [
        "Date",
        "Content-Type",
        "Content-Length",
        "Content-Encoding",
        "Content-Range",
        "Transfer-Encoding",
        "Connection",
        "Server",
        "Cache-Control",
        "CF-Cache-Status",
        "Expires",
        "Last-Modified",
        "Vary",
        "Age",
        "Retry-After",
        "X-RateLimit-Limit",
        "X-RateLimit-Remaining",
        "X-RateLimit-Reset",
    ] {
        for value in resp.all(key) {
            let _ = writeln!(details, "{key}: {value}");
        }
    }
    if let Some(url) = resp.header("Location") {
        let _ = writeln!(details, "Location: {}", endpoint(url));
    }
    if resp.has("Set-Cookie") {
        let _ = writeln!(details, "Set-Cookie: {MASK}");
    }
    details
}

/// Bound pretty-print expansion without allocating the maximum for every
/// response. A full buffer makes write_all stop with WriteZero.
#[derive(Default)]
struct Preview(Vec<u8>);

impl std::io::Write for Preview {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let n = bytes.len().min(MAX_PREVIEW - self.0.len());
        self.0.extend_from_slice(&bytes[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn json(bytes: &[u8]) -> (String, bool, Option<i64>) {
    if bytes.len() > MAX_JSON {
        return (String::new(), true, None);
    }
    let Ok(mut data) = serde_json::from_slice::<Value>(bytes) else {
        return (String::new(), false, None);
    };
    let error = data
        .get("code")
        .and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()))
        .filter(|code| *code < 0 || (400..600).contains(code));
    fields::scrub(&mut data, "");
    // Cap the writer itself: indentation can greatly expand compact arrays.
    let mut preview = Preview::default();
    let truncated = serde_json::to_writer_pretty(&mut preview, &data).is_err();
    let mut buffer = preview.0;
    if let Err(e) = std::str::from_utf8(&buffer) {
        buffer.truncate(e.valid_up_to());
    }
    buffer.shrink_to_fit();
    (
        String::from_utf8(buffer).unwrap_or_default(),
        truncated,
        error,
    )
}
