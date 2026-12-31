//! Cache-first hit-through on a merged subject id at the service level
//! (offline, stub transport). The transport answers a merged id with the
//! canonical record — the shape a followed 301 leaves (see
//! `real_api_probe::probe_merged_subject_redirect`) — and a second entry by
//! the merged id must paint from the cache without another fetch.

use bangumi_app::service::BgmService;
use bangumi_app::{Store, Transport, TransportError};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Answers every subject request with the canonical record and counts the
/// calls, so "the second entry fetched nothing" is an assertion.
struct CanonicalOnly(Arc<AtomicUsize>);

impl Transport for CanonicalOnly {
    fn send(
        &self,
        req: &bangumi_core::api::Request,
        _bearer: Option<&str>,
    ) -> Result<String, TransportError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        assert!(
            req.url.contains("/subject/3"),
            "unexpected request {}",
            req.url
        );
        Ok(r#"{"id":1836,"type":2,"name":"Canonical","eps":[]}"#.into())
    }
}

#[test]
fn merged_id_second_entry_paints_from_cache() {
    let dir = std::env::temp_dir().join(format!(
        "bangumi-alias-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("temp store dir");
    let store = Store::open(dir.clone()).expect("store");
    let calls = Arc::new(AtomicUsize::new(0));
    let service = BgmService::new(Box::new(CanonicalOnly(calls.clone())), store, false);

    // First entry: the load job asks with the merged id and the redirect
    // answers with the canonical record.
    let subject = service.subject(3).expect("subject");
    assert_eq!(subject.base.id, 1836);

    // Second entry: cache-first by the merged id alone — hit, no fetch.
    let cached = service.cached_subject(3);
    assert_eq!(cached.subject.map(|s| s.base.id), Some(1836));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the second entry fetches nothing"
    );
    std::fs::remove_dir_all(&dir).ok();
}
