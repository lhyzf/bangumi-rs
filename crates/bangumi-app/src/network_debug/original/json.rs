//! Keep one indentation checkpoint per raw text page. Whitespace can then
//! be changed on the visible page without expanding the entire document,
//! parsing it into a value tree, normalizing numbers or losing duplicate keys.

use super::TEXT_PAGE;

#[derive(Clone, Copy, Default)]
pub(super) struct Indent {
    depth: usize,
    quoted: bool,
    escaped: bool,
    previous: u8,
}

pub(super) fn checkpoints(text: &str) -> Vec<Indent> {
    if !text.trim_start().starts_with(['{', '['])
        || serde_json::from_str::<serde::de::IgnoredAny>(text).is_err()
    {
        return Vec::new();
    }
    let mut state = Indent::default();
    let mut pages = Vec::new();
    for start in (0..text.len()).step_by(TEXT_PAGE) {
        pages.push(state);
        let page =
            &text[text.floor_char_boundary(start)..text.floor_char_boundary(start + TEXT_PAGE)];
        state.walk(page, |_, _| {});
    }
    pages
}

impl Indent {
    // Only ASCII bytes delimit JSON tokens. Copy all other bytes verbatim.
    fn walk(&mut self, page: &str, mut emit: impl FnMut(u8, Option<usize>)) {
        for b in page.bytes() {
            if self.quoted {
                if self.escaped {
                    self.escaped = false;
                } else if b == b'\\' {
                    self.escaped = true;
                } else if b == b'"' {
                    self.quoted = false;
                }
                emit(b, None);
                continue;
            }
            if b.is_ascii_whitespace() {
                continue;
            }
            let close = matches!(b, b'}' | b']');
            let after_open = matches!(self.previous, b'{' | b'[');
            if close {
                self.depth = self.depth.saturating_sub(1);
            }
            let newline = (close != after_open) || self.previous == b',';
            emit(b, newline.then_some(self.depth));
            if matches!(b, b'{' | b'[') {
                self.depth += 1;
            } else if b == b'"' {
                self.quoted = true;
            } else if b == b':' {
                emit(b' ', None);
            }
            self.previous = b;
        }
    }

    pub(super) fn format(mut self, page: &str) -> String {
        let mut out = Vec::with_capacity(page.len());
        self.walk(page, |b, indent| {
            if let Some(depth) = indent {
                out.push(b'\n');
                out.extend(std::iter::repeat_n(b' ', 2 * depth.min(16)));
            }
            out.push(b);
        });
        String::from_utf8(out).unwrap_or_else(|_| page.to_owned())
    }
}
