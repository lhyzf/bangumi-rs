//! Cache Bilibili media-to-season lookups for native app links. The application performs
//! the request and reports its result. A season ID means success, an empty string indicates
//! work in progress and `[Error]{code}` records a failure. Only code -404 suppresses
//! further lookups.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Prefix used for cached API failures.
const ERROR_PREFIX: &str = "[Error]";
/// The one error code that marks a media id as permanently gone.
const GONE_CODE: i64 = -404;

/// What a lookup should do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeasonAction {
    /// The cached season id; empty for a permanent failure.
    Resolved(String),
    /// A lookup is already in flight — treat as unresolved for now.
    InFlight,
    /// Fetch now: the entry is already marked in flight.
    Fetch,
}

/// The outcome of one `api.bilibili.com` answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeasonLookupResult {
    /// `code == 0` with `result.media.season_id`.
    Season(String),
    /// The API reported a non-zero `code`.
    ApiError(i64),
    /// The answer could not be understood at all.
    Invalid,
}

/// Parse the Bilibili media review response without failing on an absent season.
pub fn parse_season_response(body: &str) -> SeasonLookupResult {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return SeasonLookupResult::Invalid;
    };
    match value.get("code").and_then(|c| c.as_i64()) {
        None => return SeasonLookupResult::Invalid,
        Some(code) if code != 0 => return SeasonLookupResult::ApiError(code),
        Some(_) => {}
    }
    // `season_id` arrives as a string, occasionally as a number.
    let season = value
        .get("result")
        .and_then(|r| r.get("media"))
        .and_then(|m| m.get("season_id"))
        .map(|s| match s {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string().trim_matches('"').to_string(),
        })
        .unwrap_or_default();
    if season.is_empty() {
        SeasonLookupResult::Invalid
    } else {
        SeasonLookupResult::Season(season)
    }
}

/// The persistent cache (`BiliSeasonIdMapper`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SeasonIdCache {
    entries: BTreeMap<String, String>,
}

impl SeasonIdCache {
    /// The cached decision for one media id (`GetSeasonIdAsync`'s entry
    /// state machine). A transient failure entry is dropped so the caller
    /// refetches it now.
    pub fn request(&mut self, media_id: &str) -> SeasonAction {
        match self.entries.get(media_id).cloned() {
            None => {
                // Mark in flight before the fetch.
                self.entries.insert(media_id.to_string(), String::new());
                SeasonAction::Fetch
            }
            Some(value) if value.is_empty() => SeasonAction::InFlight,
            Some(value) if value.starts_with(ERROR_PREFIX) => {
                let code = value[ERROR_PREFIX.len()..]
                    .parse::<i64>()
                    .unwrap_or_default();
                if code == GONE_CODE {
                    SeasonAction::Resolved(String::new())
                } else {
                    // Transient failure: forget and try again.
                    self.entries.remove(media_id);
                    self.request(media_id)
                }
            }
            Some(value) => SeasonAction::Resolved(value),
        }
    }

    /// The cached season id for one media id, read-only: `Some(id)` for a
    /// resolved entry and `None` for anything not resolved yet (absent, in
    /// flight, or failed). This is the cache-hit half of `request` — it
    /// writes nothing and never turns a lookup into a fetch, so the local
    /// link pass can paint without touching the network.
    pub fn peek(&self, media_id: &str) -> Option<String> {
        match self.entries.get(media_id) {
            Some(value) if !value.is_empty() && !value.starts_with(ERROR_PREFIX) => {
                Some(value.clone())
            }
            _ => None,
        }
    }

    /// Record an empty season ID as a failed lookup.
    pub fn complete(&mut self, media_id: &str, season_id: &str) {
        if season_id.is_empty() {
            self.complete_failure(media_id);
        } else {
            self.entries
                .insert(media_id.to_string(), season_id.to_string());
        }
    }

    /// Store a non-zero API answer (`[Error]{code}`).
    pub fn complete_error(&mut self, media_id: &str, code: i64) {
        self.entries
            .insert(media_id.to_string(), format!("{ERROR_PREFIX}{code}"));
    }

    /// Clear the in-flight marker after network or parse failures so the next request can
    /// retry.
    pub fn complete_failure(&mut self, media_id: &str) {
        self.entries.remove(media_id);
    }

    /// Number of cached entries (tests and diagnostics).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_request_fetches_and_caches() {
        let mut cache = SeasonIdCache::default();
        assert_eq!(cache.request("123"), SeasonAction::Fetch);
        // While the fetch runs the entry is in flight.
        assert_eq!(cache.request("123"), SeasonAction::InFlight);
        cache.complete("123", "777");
        assert_eq!(cache.request("123"), SeasonAction::Resolved("777".into()));
    }

    #[test]
    fn gone_media_ids_are_never_retried() {
        let mut cache = SeasonIdCache::default();
        cache.request("404");
        cache.complete_error("404", -404);
        assert_eq!(cache.request("404"), SeasonAction::Resolved(String::new()));
        // The permanent marker is kept.
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn transient_errors_are_retried_once() {
        let mut cache = SeasonIdCache::default();
        cache.request("flaky");
        cache.complete_error("flaky", 500);
        // The next request forgets the failure and fetches again.
        assert_eq!(cache.request("flaky"), SeasonAction::Fetch);
        cache.complete("flaky", "1");
        assert_eq!(cache.request("flaky"), SeasonAction::Resolved("1".into()));
    }

    #[test]
    fn failures_drop_the_entry() {
        let mut cache = SeasonIdCache::default();
        cache.request("x");
        cache.complete_failure("x");
        assert!(cache.is_empty());
        assert_eq!(cache.request("x"), SeasonAction::Fetch);
    }

    #[test]
    fn map_json_round_trips() {
        let mut cache = SeasonIdCache::default();
        cache.complete("1", "2");
        cache.complete_error("3", -404);
        let json = serde_json::to_string(&cache).unwrap();
        assert_eq!(json, r#"{"1":"2","3":"[Error]-404"}"#);
        let back: SeasonIdCache = serde_json::from_str(&json).unwrap();
        assert_eq!(back, cache);
    }

    #[test]
    fn parses_the_bilibili_answer_leniently() {
        assert_eq!(
            parse_season_response(r#"{"code":0,"result":{"media":{"season_id":88}}}"#),
            SeasonLookupResult::Season("88".into())
        );
        assert_eq!(
            parse_season_response(r#"{"code":0,"result":{"media":{"season_id":"88"}}}"#),
            SeasonLookupResult::Season("88".into())
        );
        assert_eq!(
            parse_season_response(r#"{"code":-404}"#),
            SeasonLookupResult::ApiError(-404)
        );
        assert_eq!(parse_season_response("<html>"), SeasonLookupResult::Invalid);
        assert_eq!(parse_season_response("null"), SeasonLookupResult::Invalid);
    }
}
