//! Exercise the GPUI image adapter with complete HTTP responses on loopback.

use bangumi_app::image_cache::ImageCache;
use bangumi_native::http::ProxyHttpClient;
use gpui_kit::http_client::{AsyncBody, HttpClient, Request};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::time::Duration;

#[test]
fn image_get_caches_only_fresh_responses() {
    let dir = std::env::temp_dir().join(format!("bangumi-image-http-{}", std::process::id()));
    let cache = ImageCache::with_limits(dir.clone(), Duration::ZERO, 4096);
    let client = ProxyHttpClient::new("none", "", cache.clone());
    for (path, control, stored) in [
        ("cover", "max-age=600", true),
        ("avatar", "no-store", false),
        ("expired", "max-age=5", false),
    ] {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let url = format!("http://{}/{path}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            for line in BufReader::new(&stream).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            write!(stream, "HTTP/1.1 200 OK\r\nCache-Control: {control}\r\nAge: 10\r\nContent-Length: 6\r\nConnection: close\r\n\r\n<svg/>").unwrap();
        });
        let get = || {
            let request = Request::get(&url).body(AsyncBody::default()).unwrap();
            futures::executor::block_on(client.send(request)).unwrap()
        };
        assert_eq!(get().status(), 200);
        server.join().unwrap();
        assert_eq!(cache.read(&url).is_some(), stored);
        if stored {
            assert_eq!(get().status(), 200);
        }
    }
    assert_eq!(cache.stats().writes, 1);
    assert_eq!(cache.stats().hits, 2);
    let _ = std::fs::remove_dir_all(dir);
}
