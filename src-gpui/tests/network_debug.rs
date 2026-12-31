//! Exercise both real HTTP adapters in one process, without external network
//! access, personal credentials, system proxy settings or a real profile.
#![cfg(debug_assertions)]

use bangumi_app::image_cache::ImageCache;
use bangumi_app::network_debug::{Capture, Source, Trace};
use bangumi_app::{Transport, TransportError, UreqTransport};
use bangumi_core::api::{self, Method};
use bangumi_native::http::ProxyHttpClient;
use gpui_kit::http_client::{AsyncBody, HttpClient, Request};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[test]
fn inspect_real_adapters_and_close_with_an_inflight_request() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let url = format!(
        "http://{}/test?value=sensitive",
        listener.local_addr().unwrap()
    );
    let server = std::thread::spawn(move || {
        for status in ["403 Forbidden", "503 Unavailable"] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut headers = Vec::new();
            let mut byte = [0];
            while !headers.ends_with(b"\r\n\r\n") && headers.len() < 8192 {
                stream.read_exact(&mut byte).unwrap();
                headers.push(byte[0]);
            }
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nSet-Cookie: sensitive\r\nSet-Cookie: second\r\nContent-Length: 9\r\nConnection: close\r\n\r\nsensitive").unwrap();
        }
    });

    let signals = Arc::new(AtomicUsize::new(0));
    let log = Capture::start({
        let signals = signals.clone();
        move || {
            signals.fetch_add(1, Ordering::Relaxed);
        }
    });
    let request = api::Request {
        method: Method::Get,
        url: url.clone(),
        form: None,
    };
    let transport = UreqTransport::with_proxy("none", "");
    let result = transport.send(&request, Some("sensitive"));
    assert!(matches!(result, Err(TransportError::Status(403, ref body)) if body == "sensitive"));

    let dir = std::env::temp_dir().join(format!("bangumi-inspector-{}", std::process::id()));
    let client = ProxyHttpClient::new("none", "", ImageCache::new(dir.clone()));
    let asset = Request::get(&url).body(AsyncBody::default()).unwrap();
    let reply = futures::executor::block_on(client.send(asset)).unwrap();
    assert_eq!(reply.status().as_u16(), 503);
    server.join().unwrap();
    let _ = std::fs::remove_dir(dir);

    // The server has gone away. This call has no HTTP response at all.
    assert!(transport.send(&request, None).is_err());
    bangumi_app::demo::DemoTransport
        .send(&api::subject(90003), None)
        .unwrap();
    let rows = log.snapshot();
    assert_eq!(rows.len(), 4);
    assert_eq!(signals.load(Ordering::Relaxed), 8);
    assert!(rows.iter().all(|row| row.reply.as_ref().unwrap().failed()));
    assert_eq!(rows[0].source, Source::Demo);
    assert_eq!(rows[0].reply.as_ref().unwrap().api_error, Some(404));
    assert!(rows[1].reply.as_ref().unwrap().status.is_none());
    assert_eq!(rows[2].source, Source::Asset);
    assert_eq!(rows[2].reply.as_ref().unwrap().bytes, 9);
    assert_eq!(rows[3].source, Source::Api);
    assert_eq!(rows[3].reply.as_ref().unwrap().status, Some(403));
    assert!(!format!("{rows:?}").contains("sensitive"));
    let original = &rows[3].original;
    assert!(original.headers().contains("Bearer sensitive"));
    assert!(original.headers().contains(&url));
    for row in &rows[2..] {
        let response = &row.reply.as_ref().unwrap().original;
        assert_eq!(response.headers().matches("set-cookie:").count(), 2);
        assert!(response.headers().contains("set-cookie: second"));
        assert_eq!(response.full_body(), "sensitive");
    }

    let pending = Trace::asset(&ureq::get(&url), None);
    let owner = Arc::downgrade(&log);
    drop(log);
    assert!(owner.upgrade().is_none());
    let replacement = Capture::start(|| {});
    drop(pending);
    assert!(replacement.snapshot().is_empty());
}
