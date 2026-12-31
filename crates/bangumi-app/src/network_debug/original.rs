//! In-memory application-level messages. Access to the unmasked fields is
//! explicit. Debug, logs and the ordinary report never format their contents.

mod json;

use super::*;
use std::fmt::{self, Write};

pub(super) const TEXT_PAGE: usize = 16 * 1024;
const HEX_PAGE: usize = 4096;

/// Both views split at the same UTF-8 boundaries.
pub(super) fn text_page(text: &str, page: usize) -> &str {
    let page = page.min(text.len().saturating_sub(1) / TEXT_PAGE);
    let start = text.floor_char_boundary(page * TEXT_PAGE);
    let end = text.floor_char_boundary((page + 1) * TEXT_PAGE);
    &text[start..end]
}

#[derive(Clone)]
enum Body {
    Text(Arc<str>),
    Binary(Arc<[u8]>),
}

#[derive(Clone)]
pub struct Original {
    head: String,
    body: Body,
    binary_type: bool,
    json: Arc<[json::Indent]>,
}

impl fmt::Debug for Original {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Original(<hidden>)")
    }
}

impl Default for Original {
    fn default() -> Self {
        Self::new(String::new())
    }
}

impl Original {
    fn new(head: String) -> Self {
        Self {
            head,
            body: Body::Text(Arc::default()),
            binary_type: false,
            json: Arc::default(),
        }
    }

    pub(super) fn request(
        builder: Option<&ureq::Request>,
        method: &str,
        url: &str,
        form: Option<&[(String, String)]>,
        bytes: Option<&[u8]>,
    ) -> Self {
        let mut head = format!("{method} {url}\n");
        if let Some(req) = builder {
            append_headers(&mut head, req.header_names(), |name| req.all(name));
            // ureq 2 adds these defaults after the public request builder.
            if !req.has("host")
                && let Ok(parsed) = req.request_url()
            {
                let _ = write!(head, "host: {}", parsed.host());
                if let Some(port) = parsed.port() {
                    let _ = write!(head, ":{port}");
                }
                head.push('\n');
            }
            if !req.has("accept") {
                head.push_str("accept: */*\n");
            }
            if !req.has("accept-encoding") && !req.has("range") {
                head.push_str("accept-encoding: gzip\n");
            }
        }
        let encoded = form.map(|fields| {
            if !builder.is_some_and(|req| req.has("content-type")) {
                head.push_str("content-type: application/x-www-form-urlencoded\n");
            }
            form_urlencoded::Serializer::new(String::new())
                .extend_pairs(fields)
                .finish()
        });
        let body = encoded.as_deref().map(str::as_bytes).or(bytes);
        if let Some(body) = body
            && !builder.is_some_and(|req| req.has("content-length") || req.has("transfer-encoding"))
        {
            let _ = writeln!(head, "content-length: {}", body.len());
        }
        let mut message = Self::new(head);
        if let Some(body) = body {
            message.set_body(body);
        }
        message
    }

    pub(super) fn response(resp: &ureq::Response) -> Self {
        let mut head = format!(
            "{} {} {}\n{}\n",
            resp.http_version(),
            resp.status(),
            resp.status_text(),
            resp.get_url()
        );
        append_headers(&mut head, resp.headers_names(), |name| resp.all(name));
        let mut original = Self::new(head);
        let mime = resp.content_type().trim().to_ascii_lowercase();
        original.binary_type = mime.starts_with("image/")
            || mime.starts_with("audio/")
            || mime.starts_with("video/")
            || mime.starts_with("font/")
            || matches!(
                mime.as_str(),
                "application/octet-stream"
                    | "application/pdf"
                    | "application/zip"
                    | "application/gzip"
                    | "application/x-7z-compressed"
            );
        original
    }

    pub(super) fn failure(reason: &str) -> Self {
        Self::new(reason.to_owned())
    }

    pub(super) fn set_body(&mut self, bytes: &[u8]) {
        (self.body, self.json) = match std::str::from_utf8(bytes) {
            Ok(text) if !self.binary_type && !text.contains('\0') => {
                (Body::Text(Arc::from(text)), json::checkpoints(text).into())
            }
            _ => (Body::Binary(Arc::from(bytes)), Arc::default()),
        };
    }

    pub fn headers(&self) -> &str {
        &self.head
    }

    pub fn binary(&self) -> bool {
        matches!(self.body, Body::Binary(_))
    }

    pub fn file(&self) -> Option<ResponseFile> {
        match &self.body {
            Body::Binary(bytes) if !bytes.is_empty() => Some(ResponseFile::new(bytes.clone())),
            _ => None,
        }
    }

    pub fn is_json(&self) -> bool {
        !self.json.is_empty()
    }

    pub fn formatted_page(&self, page: usize) -> String {
        let text = self.page(page);
        match self.json.get(page) {
            Some(indent) => indent.format(&text),
            None => text,
        }
    }

    pub fn body_bytes(&self) -> usize {
        match &self.body {
            Body::Text(text) => text.len(),
            Body::Binary(data) => data.len(),
        }
    }

    pub(super) fn size(&self) -> usize {
        self.head.len() + self.body_bytes()
    }

    pub fn pages(&self) -> usize {
        let size = if self.binary() { HEX_PAGE } else { TEXT_PAGE };
        self.body_bytes().div_ceil(size).max(1)
    }

    /// Each UTF-8 split is shared by the two adjacent pages. A multibyte
    /// character spanning a nominal boundary belongs to the later page.
    pub fn page(&self, page: usize) -> String {
        let page = page.min(self.pages() - 1);
        match &self.body {
            Body::Text(text) => text_page(text, page).to_owned(),
            Body::Binary(data) => {
                let start = page * HEX_PAGE;
                hex(&data[start..data.len().min(start + HEX_PAGE)])
            }
        }
    }

    /// Only called on explicit copy, never during rendering.
    pub fn full_body(&self) -> String {
        match &self.body {
            Body::Text(text) => text.to_string(),
            Body::Binary(bytes) => hex(bytes),
        }
    }
}

fn append_headers<'a>(
    output: &mut String,
    names: Vec<String>,
    values: impl Fn(&str) -> Vec<&'a str>,
) {
    // ureq repeats names for multi-value fields. Preserve every value once.
    let mut seen = std::collections::HashSet::new();
    for name in &names {
        if seen.insert(name) {
            for value in values(name) {
                let _ = writeln!(output, "{name}: {value}");
            }
        }
    }
}

fn hex(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 3);
    for (i, byte) in data.iter().enumerate() {
        if i != 0 {
            out.push(if i % 16 == 0 { '\n' } else { ' ' });
        }
        let _ = write!(out, "{byte:02x}");
    }
    out
}
