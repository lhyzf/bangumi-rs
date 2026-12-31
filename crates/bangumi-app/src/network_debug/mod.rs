//! Debug-only, opt-in HTTP observations. A window owns the only strong capture
//! reference. Workers have weak tickets, so closing or clearing the inspector
//! cannot resurrect a request or deliver it to a later window.

mod file;
mod original;
mod redact;

pub use file::ResponseFile;
pub use original::Original;

use bangumi_core::api::{Method, Request};
use bangumi_core::models::{CollectionStatusType, SubjectType};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

pub const LIMIT: usize = 200;
const HISTORY_BYTES: usize = 128 * 1024 * 1024;
static ACTIVE: Mutex<Weak<Capture>> = Mutex::new(Weak::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Api,
    Asset,
    Demo,
}

#[derive(Debug, Clone)]
pub struct Exchange {
    pub id: u64,
    pub start: Duration,
    pub source: Source,
    pub method: String,
    pub endpoint: String,
    pub collection: Option<(SubjectType, CollectionStatusType)>,
    pub request: String,
    pub original: Original,
    pub reply: Option<Reply>,
}

#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub elapsed: Duration,
    pub status: Option<u16>,
    pub headers: String,
    pub original: Original,
    pub bytes: usize,
    pub body: String,
    pub truncated: bool,
    pub api_error: Option<i64>,
    pub failure: Option<String>,
}

impl Reply {
    pub fn preview_pages(&self) -> usize {
        self.body.len().div_ceil(original::TEXT_PAGE).max(1)
    }

    pub fn preview_page(&self, page: usize) -> &str {
        original::text_page(&self.body, page)
    }

    pub fn failed(&self) -> bool {
        self.failure.is_some() || self.status.is_some_and(|s| s >= 400) || self.api_error.is_some()
    }
}

#[derive(Default)]
struct Buffer {
    rows: VecDeque<Arc<Exchange>>,
    paused: bool,
    serial: u64,
}

impl Buffer {
    // Evict whole exchanges, never cut a body in half. An unusually large
    // exchange can be inspected on its own even if it exceeds the budget.
    fn trim(&mut self, keep: u64, limit: usize) {
        let size = |row: &Arc<Exchange>| {
            row.original.size()
                + row.request.len()
                + row.endpoint.len()
                + row
                    .reply
                    .as_ref()
                    .map_or(0, |r| r.original.size() + r.body.len() + r.headers.len())
        };
        let mut total: usize = self.rows.iter().map(size).sum();
        while total > limit && self.rows.len() > 1 {
            let index = self.rows.len()
                - if self.rows.back().is_some_and(|r| r.id == keep) {
                    2
                } else {
                    1
                };
            if let Some(removed) = self.rows.remove(index) {
                total -= size(&removed);
            }
        }
    }
}

pub struct Capture {
    epoch: Instant,
    data: Mutex<Buffer>,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Capture {
    pub fn start(changed: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        let capture = Arc::new(Self {
            epoch: Instant::now(),
            data: Mutex::default(),
            changed: Box::new(changed),
        });
        *ACTIVE.lock().unwrap() = Arc::downgrade(&capture);
        capture
    }

    pub fn snapshot(&self) -> Vec<Arc<Exchange>> {
        self.data.lock().unwrap().rows.iter().cloned().collect()
    }

    pub fn clear(&self) {
        self.data.lock().unwrap().rows.clear();
    }

    pub fn pause(&self, paused: bool) {
        self.data.lock().unwrap().paused = paused;
    }

    fn begin(
        self: &Arc<Self>,
        source: Source,
        method: &str,
        url: &str,
        request: impl FnOnce() -> (String, Original),
    ) -> Trace {
        let start = Instant::now();
        let mut data = self.data.lock().unwrap();
        if data.paused {
            return Trace(None);
        }
        data.serial += 1;
        let id = data.serial;
        let endpoint = redact::endpoint(url);
        let preview = source != Source::Asset && redact::can_preview(url);
        let (request, original) = request();
        let row = Exchange {
            id,
            start: start.duration_since(self.epoch),
            source,
            method: method.to_owned(),
            endpoint,
            collection: redact::collection(url),
            request,
            original,
            reply: None,
        };
        if data.rows.len() == LIMIT {
            data.rows.pop_back();
        }
        data.rows.push_front(Arc::new(row));
        data.trim(id, HISTORY_BYTES);
        drop(data);
        (self.changed)();
        let reply = Reply {
            status: (source == Source::Demo).then_some(200),
            failure: Some("Read".into()),
            ..Reply::default()
        };
        Trace(Some(Ticket {
            owner: Arc::downgrade(self),
            id,
            start,
            preview,
            reply,
        }))
    }
}

struct Ticket {
    owner: Weak<Capture>,
    id: u64,
    start: Instant,
    preview: bool,
    reply: Reply,
}

/// Header observations precede body reads. A failed read or early return
/// still settles the row. Only the opt-in original can show raw details.
pub struct Trace(Option<Ticket>);

impl Trace {
    fn begin(
        source: Source,
        method: &str,
        url: &str,
        request: impl FnOnce() -> (String, Original),
    ) -> Self {
        let capture = ACTIVE.lock().unwrap().upgrade();
        match capture {
            Some(capture) => capture.begin(source, method, url, request),
            None => Self(None),
        }
    }

    pub(crate) fn api(builder: &ureq::Request, req: &Request) -> Self {
        Self::begin(Source::Api, builder.method(), &req.url, || {
            let mut details = redact::request_headers(builder);
            details.push_str(&redact::form(req));
            (
                details,
                Original::request(
                    Some(builder),
                    builder.method(),
                    &req.url,
                    req.form.as_deref(),
                    None,
                ),
            )
        })
    }

    pub(crate) fn demo(req: &Request) -> Self {
        let method = match req.method {
            Method::Get => "GET",
            Method::Post => "POST",
        };
        Self::begin(Source::Demo, method, &req.url, || {
            (
                redact::form(req),
                Original::request(None, method, &req.url, req.form.as_deref(), None),
            )
        })
    }

    pub fn asset(builder: &ureq::Request, bytes: Option<&[u8]>) -> Self {
        Self::begin(Source::Asset, builder.method(), builder.url(), || {
            let mut details = redact::request_headers(builder);
            if let Some(body) = bytes {
                details.push_str(&format!("\n{} B", body.len()));
            }
            (
                details,
                Original::request(Some(builder), builder.method(), builder.url(), None, bytes),
            )
        })
    }

    pub fn response(&mut self, result: &Result<ureq::Response, ureq::Error>) {
        let Some(ticket) = &mut self.0 else { return };
        let reply = &mut ticket.reply;
        match result {
            Ok(resp) | Err(ureq::Error::Status(_, resp)) => {
                reply.status = Some(resp.status());
                reply.headers = redact::response_headers(resp);
                reply.original = Original::response(resp);
                ticket.preview &= redact::can_preview(resp.get_url());
            }
            Err(ureq::Error::Transport(error)) => {
                reply.failure = Some(format!("{:?}", error.kind()));
                reply.original = Original::failure(&error.to_string());
            }
        }
    }

    pub fn body(&mut self, bytes: &[u8]) {
        self.received(bytes, None);
    }

    pub fn received(&mut self, bytes: &[u8], error: Option<&std::io::Error>) {
        let Some(ticket) = &mut self.0 else { return };
        if ticket.owner.strong_count() == 0 {
            return;
        }
        let reply = &mut ticket.reply;
        reply.elapsed = ticket.start.elapsed();
        reply.bytes = bytes.len();
        reply.failure = error.map(|err| format!("{:?}", err.kind()));
        reply.original.set_body(bytes);
        if ticket.preview {
            (reply.body, reply.truncated, reply.api_error) = redact::json(bytes);
        }
    }

    pub(crate) fn read_api(&mut self, resp: ureq::Response) -> std::io::Result<String> {
        use std::io::Read;
        if self.0.is_none() {
            return resp.into_string();
        }
        // ureq 2.12's into_string stops at 10 MiB. Read the entire decoded
        // response for inspection, but preserve its limit for the caller.
        const CLIENT_LIMIT: usize = 10 * 1024 * 1024;
        let mut bytes = Vec::new();
        let read = resp.into_reader().read_to_end(&mut bytes);
        self.received(&bytes, read.as_ref().err());
        read?;
        if bytes.len() > CLIENT_LIMIT {
            if let Some(ticket) = &mut self.0 {
                ticket.reply.failure = Some("BodyTooLarge".into());
            }
            return Err(std::io::Error::other("response too big for into_string"));
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        let Some(mut ticket) = self.0.take() else {
            return;
        };
        let Some(owner) = ticket.owner.upgrade() else {
            return;
        };
        if ticket.reply.failure.is_some() {
            ticket.reply.elapsed = ticket.start.elapsed();
        }
        let mut data = owner.data.lock().unwrap();
        let Some(row) = data.rows.iter_mut().find(|row| row.id == ticket.id) else {
            return;
        };
        Arc::make_mut(row).reply = Some(ticket.reply);
        data.trim(ticket.id, HISTORY_BYTES);
        drop(data);
        (owner.changed)();
    }
}

#[cfg(test)]
mod tests;
