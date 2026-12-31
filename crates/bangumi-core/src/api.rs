//! Request builders and response parsers for the Bangumi REST API.
//!
//! Building and parsing are pure functions: the transport is injected by the
//! application layer (`bangumi-app`), keeping this crate UI- and OS-free.

use crate::models::*;
use serde::de::DeserializeOwned;

mod collections;
pub use collections::{collection_page, parse_collection_page};

pub const API_HOST: &str = "https://api.bgm.tv";
pub const OAUTH_HOST: &str = "https://bgm.tv/oauth";
/// Batch size limit of `GET /user/{uid}/collection?ids=`.
const IDS_BATCH: usize = 20;
/// Collection lists return at most this many entries per status group.
pub const COLLECTION_MAX_RESULTS: usize = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One fully described HTTP call; executed by the transport port.
#[derive(Debug, Clone)]
pub struct Request {
    pub method: Method,
    pub url: String,
    /// `application/x-www-form-urlencoded` body for POST.
    pub form: Option<Vec<(String, String)>>,
}

impl Request {
    fn get(url: String) -> Self {
        Self {
            method: Method::Get,
            url,
            form: None,
        }
    }

    fn post(url: String, form: Vec<(String, String)>) -> Self {
        Self {
            method: Method::Post,
            url,
            form: Some(form),
        }
    }
}

// ---------------------------------------------------------------------------
// Request builders
// ---------------------------------------------------------------------------

/// `GET /user/{userId}`
pub fn user(user_id: i64) -> Request {
    Request::get(format!("{API_HOST}/user/{user_id}"))
}

/// `GET /user/{uid}/collection?cat=all_watching`
pub fn watching(user_id: i64) -> Request {
    Request::get(format!(
        "{API_HOST}/user/{user_id}/collection?cat=all_watching&responseGroup=medium"
    ))
}

/// Request each category once, with entries grouped by status.
pub fn collections(user_id: i64, kind: SubjectType) -> Request {
    Request::get(format!(
        "{API_HOST}/user/{user_id}/collections/{}?app_id={}&max_results={COLLECTION_MAX_RESULTS}",
        kind.api_value(),
        crate::CLIENT_ID
    ))
}

/// `GET /subject/{id}?responseGroup=large`
pub fn subject(subject_id: i64) -> Request {
    Request::get(format!(
        "{API_HOST}/subject/{subject_id}?responseGroup=large"
    ))
}

/// `GET /subject/{id}/ep`
pub fn subject_ep(subject_id: i64) -> Request {
    Request::get(format!("{API_HOST}/subject/{subject_id}/ep"))
}

/// `GET /collection/{subjectId}` — the current user's entry for one subject.
pub fn collection_status(subject_id: i64) -> Request {
    Request::get(format!("{API_HOST}/collection/{subject_id}"))
}

/// `GET /user/{uid}/collection?ids=…` split into batches of 20.
pub fn collection_status_batch(user_id: i64, subject_ids: &[i64]) -> Vec<Request> {
    subject_ids
        .chunks(IDS_BATCH)
        .map(|chunk| {
            let ids = chunk
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(",");
            Request::get(format!("{API_HOST}/user/{user_id}/collection?ids={ids}"))
        })
        .collect()
}

/// `GET /user/{uid}/progress?subject_id=`
pub fn progress(user_id: i64, subject_id: i64) -> Request {
    Request::get(format!(
        "{API_HOST}/user/{user_id}/progress?subject_id={subject_id}"
    ))
}

/// `POST /collection/{subjectId}/update`
pub fn collection_update(
    subject_id: i64,
    status: CollectionStatusType,
    comment: &str,
    rating: i64,
    privacy: bool,
) -> Request {
    Request::post(
        format!("{API_HOST}/collection/{subject_id}/update"),
        vec![
            ("status".into(), status.api_value().to_string()),
            ("comment".into(), comment.to_string()),
            ("rating".into(), rating.to_string()),
            (
                "privacy".into(),
                if privacy { "1".into() } else { "0".into() },
            ),
        ],
    )
}

/// `GET /ep/{ep}/status/{status}` — set one episode state.
pub fn ep_status(ep_id: i64, status: EpStatusType) -> Request {
    Request::get(format!(
        "{API_HOST}/ep/{ep_id}/status/{}",
        status.url_name()
    ))
}

/// `POST /ep/{ep}/status/watched` — mark several episodes watched at once.
pub fn ep_status_batch(ep_id: i64, ep_ids: &[i64]) -> Request {
    let ids = ep_ids
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    Request::post(
        format!("{API_HOST}/ep/{ep_id}/status/watched"),
        vec![("ep_id".into(), ids)],
    )
}

/// `POST /subject/{subjectId}/update/watched_eps` — book progress.
pub fn book_progress(subject_id: i64, watched_eps: i64, watched_vols: i64) -> Request {
    Request::post(
        format!("{API_HOST}/subject/{subject_id}/update/watched_eps"),
        vec![
            ("subject_id".into(), subject_id.to_string()),
            ("watched_eps".into(), watched_eps.to_string()),
            ("watched_vols".into(), watched_vols.to_string()),
        ],
    )
}

/// `GET /calendar`
pub fn calendar() -> Request {
    Request::get(format!("{API_HOST}/calendar"))
}

/// `GET /search/subject/{keyword}`
pub fn search(
    keyword: &str,
    type_filter: Option<SubjectType>,
    start: i64,
    max_results: i64,
) -> Request {
    let type_param = type_filter
        .map(|t| (t as i64).to_string())
        .unwrap_or_default();
    Request::get(format!(
        "{API_HOST}/search/subject/{}?type={type_param}&responseGroup=small&start={start}&max_results={max_results}",
        encode_path(keyword)
    ))
}

/// Percentage-encode a search keyword for the path segment.
fn encode_path(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// OAuth requests
// ---------------------------------------------------------------------------

pub mod oauth {
    use super::*;

    /// `GET https://bgm.tv/oauth/authorize` — open in the system browser.
    /// `state` is the per-attempt CSRF nonce the provider echoes back at the
    /// redirect (How-to-Auth.md §1 "state 随机参数"); empty omits it.
    pub fn authorize_url(client_id: &str, state: &str) -> String {
        let mut url = format!("{OAUTH_HOST}/authorize?client_id={client_id}&response_type=code");
        if !state.is_empty() {
            url.push_str("&state=");
            url.push_str(state);
        }
        url
    }

    /// `POST /oauth/access_token` for the authorization-code grant.
    pub fn exchange_code(
        client_id: &str,
        client_secret: &str,
        code: &str,
        redirect_uri: &str,
    ) -> Request {
        Request::post(
            format!("{OAUTH_HOST}/access_token"),
            vec![
                ("grant_type".into(), "authorization_code".into()),
                ("client_id".into(), client_id.into()),
                ("client_secret".into(), client_secret.into()),
                ("code".into(), code.into()),
                ("redirect_uri".into(), redirect_uri.into()),
            ],
        )
    }

    /// `POST /oauth/access_token` for the refresh-token grant.
    pub fn refresh(
        client_id: &str,
        client_secret: &str,
        refresh_token: &str,
        redirect_uri: &str,
    ) -> Request {
        Request::post(
            format!("{OAUTH_HOST}/access_token"),
            vec![
                ("grant_type".into(), "refresh_token".into()),
                ("client_id".into(), client_id.into()),
                ("client_secret".into(), client_secret.into()),
                ("refresh_token".into(), refresh_token.into()),
                ("redirect_uri".into(), redirect_uri.into()),
            ],
        )
    }

    /// `POST /oauth/token_status` with an empty body.
    pub fn token_status() -> Request {
        Request::post(format!("{OAUTH_HOST}/token_status"), vec![])
    }
}

// ---------------------------------------------------------------------------
// Response parsing
// ---------------------------------------------------------------------------

fn parse<T: DeserializeOwned>(body: &str) -> Result<T, crate::error::CoreError> {
    // Deserializer errors can include the rejected value from the response.
    serde_json::from_str(body).map_err(|_| crate::CoreError::Parse("响应格式无效".into()))
}

pub fn parse_user(body: &str) -> Result<User, crate::error::CoreError> {
    let mut u: User = parse(body)?;
    u.normalize();
    Ok(u)
}

pub fn parse_watching(body: &str) -> Result<Vec<Watching>, crate::error::CoreError> {
    // A null response means "no entries".
    if body.trim() == "null" {
        return Ok(Vec::new());
    }
    let mut list: Vec<Watching> = parse(body)?;
    for w in &mut list {
        w.normalize();
    }
    Ok(list)
}

pub fn parse_collections(body: &str) -> Result<CollectionE, crate::error::CoreError> {
    // The grouped endpoint uses both JSON null and [] for an empty category.
    // HTTP 200 error objects must still fail before they reach the cache.
    if body.trim() == "null" {
        return Ok(CollectionE::default());
    }
    let mut list: Vec<CollectionE> =
        serde_json::from_str(body).map_err(|_| crate::CoreError::Parse("收藏响应无效".into()))?;
    let Some(mut first) = list.pop() else {
        return Ok(CollectionE::default());
    };
    if !list.is_empty() || SubjectType::from_value(first.kind).is_none() {
        return Err(crate::CoreError::Parse("收藏响应的分类无效".into()));
    }
    first.normalize();
    Ok(first)
}

pub fn parse_subject(body: &str) -> Result<SubjectLarge, crate::error::CoreError> {
    if body.trim() == "null" {
        return Err(crate::CoreError::SubjectUnavailable);
    }
    let mut s: SubjectLarge = parse(body)?;
    if s.base.id <= 0 {
        // HTTP 200 can carry a temporary error. Preserve cached data until a usable record
        // arrives.
        let error: serde_json::Value = parse(body)?;
        if matches!(
            error.get("code").and_then(|v| v.as_i64()),
            Some(429 | 500..=599)
        ) {
            return Err(crate::CoreError::Api("条目暂时无法加载".into()));
        }
        return Err(crate::CoreError::SubjectUnavailable);
    }
    s.normalize();
    Ok(s)
}

/// The smaller /ep response can legitimately omit a name and category.
pub fn usable_detail(s: &SubjectLarge) -> bool {
    s.base.id > 0
        && SubjectType::from_value(s.base.kind).is_some()
        && (!s.base.name.trim().is_empty() || !s.base.name_cn.trim().is_empty())
}

pub fn parse_collection_status(body: &str) -> Result<CollectionStatusE, crate::error::CoreError> {
    let value: serde_json::Value = parse(body)?;
    // A read can contain only a rating or comment. A write must echo the requested status.
    if value.get("error").is_some()
        || !["status", "rating", "comment"]
            .iter()
            .any(|key| value.get(key).is_some_and(|v| !v.is_null()))
    {
        return Err(crate::CoreError::Api("收藏状态不可用".into()));
    }
    serde_json::from_value(value).map_err(|_| crate::CoreError::Parse("收藏状态无效".into()))
}

/// `GET /user/{uid}/collection?ids=` returns `{ "<subjectId>": CollectionStatus }`.
pub fn parse_collection_status_map(
    body: &str,
) -> Result<std::collections::BTreeMap<i64, CollectionStatus>, crate::error::CoreError> {
    if body.trim() == "null" {
        return Ok(std::collections::BTreeMap::new());
    }
    let raw: std::collections::BTreeMap<String, CollectionStatus> = parse(body)?;
    Ok(raw
        .into_iter()
        .filter_map(|(k, v)| k.parse::<i64>().ok().map(|k| (k, v)))
        .collect())
}

pub fn parse_progress(body: &str) -> Result<Progress, crate::error::CoreError> {
    if body.trim() == "null" {
        return Ok(Progress::default());
    }
    parse(body)
}

pub fn parse_calendar(body: &str) -> Result<Vec<Calendar>, crate::error::CoreError> {
    if body.trim() == "null" {
        return Ok(Vec::new());
    }
    let mut list: Vec<Calendar> = parse(body)?;
    for c in &mut list {
        c.normalize();
    }
    Ok(list)
}

pub fn parse_search(body: &str) -> Result<SearchResult, crate::error::CoreError> {
    let mut r: SearchResult = parse(body).unwrap_or_default();
    r.normalize();
    Ok(r)
}

pub fn parse_token(body: &str) -> Result<AccessToken, crate::error::CoreError> {
    parse(body)
}

/// Episode/book progress replies are plain strings such as
/// `{"error":"OK"}` or `{"error":"Accepted"}`.
pub fn body_confirms(body: &str, marker: &str) -> bool {
    body.contains(&format!("\"error\":\"{marker}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_response_values_are_not_echoed() {
        let error = parse::<u64>(r#""private-fixture""#).unwrap_err();
        assert!(matches!(error, crate::CoreError::Parse(_)));
        assert!(!error.to_string().contains("private-fixture"));
    }

    #[test]
    fn builds_watching_url() {
        let r = watching(42);
        assert_eq!(
            r.url,
            "https://api.bgm.tv/user/42/collection?cat=all_watching&responseGroup=medium"
        );
    }

    #[test]
    fn batches_ids_by_twenty() {
        let ids: Vec<i64> = (1..=45).collect();
        let reqs = collection_status_batch(7, &ids);
        assert_eq!(reqs.len(), 3);
        assert!(reqs[2].url.ends_with("ids=41,42,43,44,45"));
    }

    #[test]
    fn search_encodes_keyword() {
        let r = search("命运 石之门", None, 0, 20);
        assert!(r.url.contains("%E5%91%BD%E8%BF%90"));
    }

    #[test]
    fn parses_null_watching() {
        assert!(parse_watching("null").unwrap().is_empty());
    }

    #[test]
    fn confirms_ok() {
        assert!(body_confirms(r#"{"error":"OK"}"#, "OK"));
        assert!(!body_confirms(r#"{"error":"FAIL"}"#, "OK"));
    }
}
