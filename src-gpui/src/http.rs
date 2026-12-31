//! Proxy-aware HTTP client for GPUI's asset loading (remote covers).
//!
//! GPUI ships a null client by default, so `img()` over HTTP never loads.
//! This one routes through the same proxy resolution as the API transport —
//! environment variables first, then the OS proxy, or the custom proxy of
//! the app settings.
//!
//! Remote images additionally take the cache chain of
//! [`bangumi_app::image_cache`]: GPUI's in-memory asset cache (the decoded
//! image, consulted before a request is even sent) → the disk cache under the
//! local data root → the network, with successful downloads stored atomically
//! for the runs to come. Concurrent requests for one URL share a single
//! download, a cached file that no longer decodes is dropped and fetched
//! again, and pages are unaware of any of it — `img()` keeps receiving bytes.
//!
//! All file and network work runs on the per-request worker threads, never on
//! the render thread; cache problems always degrade to a plain fetch.

use bangumi_app::USER_AGENT;
use bangumi_app::image_cache::{CachePolicy, FetchError, ImageCache};
use futures::channel::oneshot;
use futures::future::BoxFuture;
use gpui_kit::http_client::http;
use gpui_kit::http_client::{AsyncBody, HttpClient, Inner, Request, Response, Url};
use gpui_kit::private::anyhow;
use std::io::Read as _;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

pub struct ProxyHttpClient {
    agent: ureq::Agent,
    proxy: Option<Url>,
    user_agent: http::HeaderValue,
    cache: Arc<ImageCache>,
}

impl ProxyHttpClient {
    /// `mode`/`custom` are the proxy settings of `bangumi_view_logic::prefs`;
    /// `cache` is the image disk cache under the local data root.
    pub fn new(mode: &str, custom: &str, cache: Arc<ImageCache>) -> Arc<Self> {
        let mut builder = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(15))
            .timeout_read(std::time::Duration::from_secs(30));
        let mut proxy = None;
        if let Some(url) = bangumi_app::resolve_proxy(mode, custom)
            && let Ok(p) = ureq::Proxy::new(&url)
        {
            builder = builder.proxy(p);
            proxy = url.parse::<Url>().ok();
        }
        Arc::new(Self {
            agent: builder.build(),
            proxy,
            user_agent: http::HeaderValue::from_static(USER_AGENT),
            cache,
        })
    }

    /// One blocking request, for the worker thread: the response status and
    /// body. A transport failure (no HTTP answer) is a `status == 0` error;
    /// a non-success status carries the response body so the caller can
    /// report it the way GPUI reports `BadStatus`.
    fn call_blocking(
        agent: &ureq::Agent,
        method: &str,
        url: &str,
        headers: &http::HeaderMap,
        user_agent: &str,
        body_bytes: Option<&[u8]>,
    ) -> Result<(u16, Vec<u8>, CachePolicy), FetchError> {
        let mut builder = agent.request(method, url).set("User-Agent", user_agent);
        for (name, value) in headers.iter() {
            // The client's identity is not negotiable: an incoming header
            // must not override the User-Agent set above.
            if name.as_str().eq_ignore_ascii_case("user-agent") {
                continue;
            }
            if let Ok(v) = value.to_str() {
                builder = builder.set(name.as_str(), v);
            }
        }
        #[cfg(debug_assertions)]
        let mut trace = bangumi_app::network_debug::Trace::asset(&builder, body_bytes);
        let started = Instant::now();
        let result = match body_bytes {
            Some(bytes) => builder.send_bytes(bytes),
            None => builder.call(),
        };
        let received = SystemTime::now();
        let delay = started.elapsed();
        #[cfg(debug_assertions)]
        trace.response(&result);
        match result {
            Ok(resp) => {
                let status = resp.status();
                let policy = CachePolicy::from_response(&resp, received, delay);
                let mut bytes = Vec::new();
                let read = resp.into_reader().read_to_end(&mut bytes);
                #[cfg(debug_assertions)]
                trace.received(&bytes, read.as_ref().err());
                read.map_err(|e| {
                    FetchError::transport(format!("image body read failed: {:?}", e.kind()))
                })?;
                Ok((status, bytes, policy))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let mut bytes = Vec::new();
                let _read = resp.into_reader().read_to_end(&mut bytes);
                #[cfg(debug_assertions)]
                trace.received(&bytes, _read.as_ref().err());
                Err(FetchError::new(code, bytes, format!("http status {code}")))
            }
            // The raw transport error can embed the URL; the kind is enough
            // for a log-safe description.
            Err(ureq::Error::Transport(t)) => {
                Err(FetchError::transport(format!("transport: {:?}", t.kind())))
            }
        }
    }
}

impl HttpClient for ProxyHttpClient {
    fn user_agent(&self) -> Option<&http::HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&Url> {
        self.proxy.as_ref()
    }

    fn send(
        &self,
        req: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let agent = self.agent.clone();
        let user_agent = self.user_agent.to_str().unwrap_or(USER_AGENT).to_owned();
        let cache = self.cache.clone();
        Box::pin(async move {
            let (parts, body) = req.into_parts();
            let method = parts.method.as_str().to_string();
            let url = parts.uri.to_string();
            // Asset loading only sends empty or in-memory bodies.
            let body_bytes: Option<Vec<u8>> = match body.0 {
                Inner::Empty => None,
                Inner::Bytes(cursor) => Some(cursor.into_inner().to_vec()),
                Inner::AsyncReader(_) => None,
            };
            let headers = parts.headers;
            // A body-less GET is an image load (`fetch_remote_image` in GPUI's
            // `elements/img.rs`); it takes the cache chain. Everything else
            // goes straight to the network.
            let cached = method == "GET" && body_bytes.is_none();
            // The fetch closure takes `url`; the single-flight lookup keys on
            // its own copy.
            let key = url.clone();
            let (tx, rx) = oneshot::channel();
            std::thread::spawn(move || {
                let result = if cached {
                    cache
                        .load_with_policy(&key, move || {
                            let (status, bytes, policy) = Self::call_blocking(
                                &agent,
                                &method,
                                &url,
                                &headers,
                                &user_agent,
                                None,
                            )?;
                            // Only complete 200s are cacheable; anything else
                            // surfaces to GPUI unchanged.
                            if status != 200 {
                                return Err(FetchError::new(
                                    status,
                                    bytes,
                                    format!("http status {status}"),
                                ));
                            }
                            Ok((bytes, policy))
                        })
                        .map(|bytes| (200, bytes))
                } else {
                    Self::call_blocking(
                        &agent,
                        &method,
                        &url,
                        &headers,
                        &user_agent,
                        body_bytes.as_deref(),
                    )
                    .map(|(status, bytes, _)| (status, bytes))
                };
                let _ = tx.send(result);
            });
            let result = rx
                .await
                .map_err(|_| anyhow::anyhow!("http worker thread dropped"))?;
            match result {
                Ok((status, bytes)) => Ok(http::Response::builder()
                    .status(status)
                    .body(AsyncBody::from(bytes))?),
                Err(e) if e.status != 0 => Ok(http::Response::builder()
                    .status(e.status)
                    .body(AsyncBody::from(e.body))?),
                Err(e) => Err(anyhow::anyhow!(e.message)),
            }
        })
    }
}
