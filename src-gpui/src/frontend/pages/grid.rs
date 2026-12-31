//! Adaptive card grid shared by the list pages. Use [`ellipsized_line`] or
//! [`line_truncated`] for clipped text. Icon labels and progress values always have
//! tooltips.

use crate::theme;
use gpui_kit::prelude::*;
use gpui_kit::*;

/// Keep this gap in sync with bangumi_view_logic::layout::card_columns so the calculated
/// columns fit without wrapping.
pub fn adaptive_grid() -> Div {
    div().flex().flex_wrap().w_full().gap(px(2.))
}

/// A text line clipped to its card width with an ellipsis.
pub fn clip_line() -> Div {
    div()
        .w_full()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
}

/// Whether a one-line text clips at `line_w`: the text system's own width
/// at the same size/weight decides truncation — the same measurement the
/// layout would clip. This is the truncation probe of the tooltip policy
/// (module doc): a line clipped by anything other than [`ellipsized_line`]
/// measures here and attaches its hint only when this says yes.
pub fn line_truncated(
    text: &str,
    size: Pixels,
    weight: FontWeight,
    line_w: f32,
    window: &Window,
    cx: &App,
) -> bool {
    f32::from(theme::text_width_weight(text, size, weight, window, cx)) > line_w
}

/// Show a GPUI tooltip only when the line actually truncates at `line_w`. For card rows use
/// [`bangumi_view_logic::layout::card_text_width`].
pub fn ellipsized_line(
    text: impl Into<SharedString>,
    size: Pixels,
    weight: FontWeight,
    line_w: f32,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let text: SharedString = text.into();
    let truncated = line_truncated(&text, size, weight, line_w, window, cx);
    let line = clip_line()
        .id(crate::widgets::unique_id("ellipsized-line"))
        .text_size(size)
        .font_weight(weight);
    if truncated {
        let tip = text.clone();
        line.tooltip(move |window, cx| {
            crate::widgets::wrapping_tooltip(
                tip.clone(),
                px(crate::widgets::WRAP_WIDTH),
                window,
                cx,
            )
        })
        .child(text)
    } else {
        line.child(text)
    }
}

/// Card padding and the gap between items together determine cover spacing.
pub fn adaptive_card(card_w: f32, m: bangumi_view_logic::layout::CardMetrics) -> Div {
    let p = theme::palette();
    div()
        .flex()
        .flex_row()
        .flex_none()
        .w(px(card_w))
        .items_start()
        .gap(px(m.cover_gap))
        .p(px(5.))
        .rounded(px(2.))
        // Overlay the border to preserve layout. GPUI elements/div.rs uses the stable
        // element ID to redraw on pointer transitions.
        .child(
            div()
                .id(crate::widgets::unique_id("card-hover-ring"))
                .absolute()
                .inset_0()
                .rounded(px(2.))
                .border_2()
                .border_color(Hsla::transparent_black())
                .hover(move |s| s.border_color(p.stroke_strong)),
        )
}
