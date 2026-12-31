//! The selected side and page stay visible while scrolling. Only the
//! current UTF-8 or hex page is handed to GPUI's selectable text layout.

use super::*;

impl Inspector {
    pub(super) fn original_controls(
        &self,
        row: &Exchange,
        raw: Revealed,
        p: &theme::Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let message = raw.message(row);
        let copy = if self.copied == Some(CopyTarget::Body) {
            "network.copied"
        } else {
            "network.copyBody"
        };
        let tabs = bar(p)
            .child(control(
                "network.request",
                "net-show-request",
                Command::Side(Side::Request),
                raw.side == Side::Request,
                cx,
            ))
            .child(control(
                "network.response",
                "net-show-response",
                Command::Side(Side::Response),
                raw.side == Side::Response,
                cx,
            ))
            .child(div().flex_1())
            .when(message.is_some_and(Original::is_json), |d| {
                d.child(control(
                    "network.format",
                    "net-format",
                    Command::Format,
                    self.formatted,
                    cx,
                ))
            })
            .when(message.is_some_and(|m| m.body_bytes() > 0), |d| {
                d.child(control(
                    copy,
                    "net-copy-body",
                    Command::Copy(CopyTarget::Body),
                    false,
                    cx,
                ))
            });
        let mut panel = div().flex().flex_col().flex_shrink_0().w_full().child(tabs);
        let showing_picture =
            raw.side == Side::Response && self.attachment.as_ref().is_some_and(|f| f.show_image());
        if let Some(message) = message.filter(|m| !showing_picture && m.pages() > 1) {
            panel = panel.child(page_controls(raw.page, message.pages(), p, cx));
        }
        panel
    }
}

pub(super) fn sections(
    mut pane: Div,
    row: &Exchange,
    raw: Revealed,
    formatted: bool,
    showing_picture: bool,
    p: &theme::Palette,
) -> Div {
    let Some(message) = raw.message(row) else {
        return pane.child(label("network.pending"));
    };
    if !message.headers().is_empty() {
        pane = pane.child(section(
            match raw.side {
                Side::Request => "network.requestHeaders",
                Side::Response => "network.responseHeaders",
            },
            message.headers().trim_end().to_owned(),
            "net-raw-headers",
            p,
        ));
    }
    if raw.side == Side::Response
        && let Some(reason) = row.reply.as_ref().and_then(|r| r.failure.as_ref())
    {
        pane = pane.child(div().text_color(p.danger).child(reason.clone()));
    }
    if !showing_picture && message.body_bytes() > 0 {
        let key = if message.binary() {
            "network.hex"
        } else {
            "network.body"
        };
        let text = if formatted {
            message.formatted_page(raw.page)
        } else {
            message.page(raw.page)
        };
        pane = pane.child(section(key, text, "net-raw-body", p));
    }
    pane
}
