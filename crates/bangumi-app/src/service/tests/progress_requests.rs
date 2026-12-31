use super::*;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(5);

/// Report each arrival before waiting, so a serialization regression times
/// out instead of trapping the test in a barrier.
fn pause_requests() -> (impl Fn() + Send + Sync, Receiver<()>, Sender<()>) {
    let (notify, arrived) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let wait = Mutex::new(wait);
    let pause = move || {
        notify.send(()).unwrap();
        wait.lock().unwrap().recv_timeout(TIMEOUT).unwrap();
    };
    (pause, arrived, resume)
}

#[test]
fn valid_progress_reads_do_not_wait_for_daily_validation() {
    let now = now_seconds();
    let (pause, arrived, resume) = pause_requests();
    let (read, reads) = mpsc::channel();
    let service = service_with(
        scripted(move |req, bearer| {
            assert_eq!(bearer, Some("old"));
            if req.url.ends_with("/oauth/token_status") {
                pause();
                return Err(TransportError::Status(503, String::new()));
            }
            assert!(req.url == api::watching(7).url);
            read.send(()).unwrap();
            Ok("[]".into())
        }),
        Some(token_of("old", "refresh", now + 3600, 7)),
    );
    std::thread::scope(|scope| {
        let daily = scope.spawn(|| service.ensure_token(now));
        arrived.recv_timeout(TIMEOUT).unwrap();
        let progress = scope.spawn(|| service.refresh_progress_data(now + 60));
        let read_before_check_finished = reads.recv_timeout(TIMEOUT);
        resume.send(()).unwrap();
        read_before_check_finished.unwrap();
        assert!(daily.join().unwrap().is_err());
        assert!(progress.join().unwrap().unwrap().is_empty());
    });
    service.refresh_progress_data(now + 120).unwrap();
    reads.recv_timeout(TIMEOUT).unwrap();
}

#[test]
fn expired_or_unknown_grant_is_verified_before_loading_progress() {
    let now = now_seconds();
    for expires in [0, now] {
        let calls = AtomicUsize::new(0);
        let service = service_with(
            scripted(
                move |req, bearer| match calls.fetch_add(1, Ordering::SeqCst) {
                    0 => {
                        assert!(req.url.ends_with("/oauth/token_status"));
                        Err(TransportError::Status(401, String::new()))
                    }
                    1 => {
                        assert!(req.url.ends_with("/oauth/access_token"));
                        Ok(status_body(7, 0))
                    }
                    2 => {
                        assert!(req.url == api::watching(7).url);
                        assert_eq!(bearer, Some("server-copy"));
                        Ok("[]".into())
                    }
                    _ => panic!("unexpected request"),
                },
            ),
            Some(token_of("old", "refresh", expires, 7)),
        );
        service.refresh_progress_data(now).unwrap();
    }
}

#[test]
fn an_invalid_renewal_preserves_the_session_for_a_later_retry() {
    let now = now_seconds();
    let service = service_with(
        scripted(move |req, _| {
            if req.url.ends_with("/oauth/access_token") {
                return Ok(r#"{"user_id":7}"#.into());
            }
            assert!(req.url == api::watching(7).url);
            Err(TransportError::Status(401, String::new()))
        }),
        Some(token_of("old", "refresh", now + 3600, 7)),
    );
    assert!(matches!(
        service.refresh_progress_data(now),
        Err(CoreError::Parse(_))
    ));
    assert_eq!(service.current_grant().unwrap().access_token, "old");
}

#[test]
fn independent_detail_reads_share_a_single_renewal_and_tolerate_partial_failure() {
    let now = now_seconds();
    let (pause, arrived, resume) = pause_requests();
    let renewals = Arc::new(AtomicUsize::new(0));
    let count = renewals.clone();
    let service = service_with(
        scripted(move |req, bearer| {
            if req.url == api::watching(7).url {
                return Ok(r#"[{"subject_id":3}]"#.into());
            }
            if req.url.ends_with("/oauth/access_token") {
                count.fetch_add(1, Ordering::SeqCst);
                return Ok(status_body(7, 0));
            }
            assert!(req.url == api::subject_ep(3).url || req.url == api::progress(7, 3).url);
            if bearer == Some("old") {
                pause();
                return Err(TransportError::Status(401, String::new()));
            }
            assert_eq!(bearer, Some("server-copy"));
            if req.url == api::subject_ep(3).url {
                return Err(TransportError::Status(500, String::new()));
            }
            Ok("null".into())
        }),
        Some(token_of("old", "refresh", now + 3600, 7)),
    );
    std::thread::scope(|scope| {
        let pending = scope.spawn(|| service.refresh_progress_data(now));
        arrived.recv_timeout(TIMEOUT).unwrap();
        let parallel = arrived.recv_timeout(TIMEOUT);
        resume.send(()).unwrap();
        resume.send(()).unwrap();
        parallel.unwrap();
        assert_eq!(pending.join().unwrap().unwrap().len(), 1);
    });
    assert_eq!(renewals.load(Ordering::SeqCst), 1);
    let cache = service.cache.lock().unwrap();
    assert!(cache.progress.contains_key(&3));
    assert!(!cache.subjects.contains_key(&3));
}

#[test]
fn a_late_list_or_renewal_cannot_replace_the_next_account() {
    let now = now_seconds();
    for outcome in ["list", "unauthorized", "renewed", "rejected"] {
        let (pause, arrived, resume) = pause_requests();
        let service = service_with(
            scripted(move |req, bearer| {
                if req.url == api::watching(7).url {
                    assert_eq!(bearer, Some("old"));
                    if matches!(outcome, "list" | "unauthorized") {
                        pause();
                    }
                    if outcome == "list" {
                        return Ok(r#"[{"subject_id":3}]"#.into());
                    }
                    return Err(TransportError::Status(401, String::new()));
                }
                assert!(req.url.ends_with("/oauth/access_token"));
                pause();
                if outcome == "renewed" {
                    Ok(status_body(7, 0))
                } else {
                    Err(TransportError::Status(400, String::new()))
                }
            }),
            Some(token_of("old", "refresh", now + 3600, 7)),
        );
        std::thread::scope(|scope| {
            let pending = scope.spawn(|| service.refresh_progress_data(now));
            arrived.recv_timeout(TIMEOUT).unwrap();
            service
                .store_token(token_of("next", "r", now + 3600, 8))
                .unwrap();
            resume.send(()).unwrap();
            assert_eq!(pending.join().unwrap(), Err(CoreError::TokenRefreshed));
        });
        assert_eq!(service.user_id(), Some(8));
        assert!(service.cached_watching().is_empty());
        assert_eq!(service.cache.lock().unwrap().update_date, 0);
    }
}
