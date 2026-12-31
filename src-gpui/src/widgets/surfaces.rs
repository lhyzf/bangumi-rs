//! Content surfaces: panels, pills, covers, hints and toasts.

use super::*;
use crate::assets::artwork;
use bangumi_view_logic::toast_layout::{BOTTOM, ENTER_OFFSET, GAP, RIGHT};

// ---------------------------------------------------------------------------
// Surfaces & content pieces
// ---------------------------------------------------------------------------

/// Card surface: soft grey panel with a hairline border (original cards).
pub fn panel(p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .bg(p.card)
        .border_1()
        .border_color(p.card_border)
        .rounded(px(6.))
}

/// Keep the framework line box without vertical padding. Kit Badge hides its circle without
/// a count, so text labels use [`CardMetrics`](bangumi_view_logic::layout::CardMetrics).
pub fn status_pill(
    p: &Palette,
    label: impl Into<String>,
    color: Hsla,
    m: bangumi_view_logic::layout::CardMetrics,
) -> Div {
    div()
        .flex()
        .items_center()
        .px(px(m.pill_pad))
        .rounded(px(m.pill_radius))
        .bg(color)
        .text_color(p.on_accent)
        .text_size(theme::text_size(m.pill))
        .font_weight(theme::LABEL_WEIGHT)
        .child(label.into())
}

/// Section headings outside the detail page keep wider vertical margins.
pub fn page_section_title(p: &Palette, text: impl Into<String>) -> Div {
    div()
        .flex()
        .items_center()
        .mt(px(22.))
        .mb(px(10.))
        .text_size(theme::subtitle())
        .font_weight(theme::LABEL_WEIGHT)
        .text_color(p.accent)
        .child(text.into())
}

/// Keep the marker and divider inside the measured sticky band. The card
/// gap sits outside it so both copies clip at the same edge when text grows.
pub fn group_head(p: &Palette, text: impl Into<String>) -> Div {
    group_head_with_marker(p, text, 5., 2.)
}

/// Use a square marker for episode groups.
pub fn episode_group_head(p: &Palette, text: impl Into<String>) -> Div {
    group_head_with_marker(p, text, 8., 0.)
}

fn group_head_with_marker(
    p: &Palette,
    text: impl Into<String>,
    bar_w: f32,
    bar_radius: f32,
) -> Div {
    let head = bangumi_view_logic::layout::group_head_metrics();
    div()
        .flex()
        .flex_col()
        .w_full()
        .pt(px(head.pad_top))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .w(px(bar_w))
                        .h(px(head.line_box))
                        .rounded(px(bar_radius))
                        .bg(p.accent),
                )
                .child(
                    div()
                        .text_size(theme::subtitle())
                        .line_height(theme::line_height())
                        .font_weight(theme::LABEL_WEIGHT)
                        .text_color(p.ink)
                        .child(text.into()),
                ),
        )
        // Keep the title padding above the bottom rule.
        .child(
            div()
                .w_full()
                .mt(px(head.pad_bottom))
                .h(px(head.rule))
                .bg(p.card_border),
        )
}

/// Match the device-pixel selection in Argus widgets::logo.
pub fn app_logo(side: f32, window: &Window) -> Div {
    let source = crate::assets::logo_path((side * window.scale_factor()).round() as u32);
    div()
        .flex_shrink_0()
        .size(px(side))
        .child(img(source).size_full().object_fit(ObjectFit::Contain))
}

/// Placeholder for subject covers and episode headers.
pub fn cover(url: &str, w: f32, h: f32) -> Div {
    picture_frame(artwork::picture(url, artwork::NO_COVER), w, h)
}

/// Placeholder for characters, staff and authors.
pub fn portrait(url: &str, side: f32) -> Div {
    picture_frame(artwork::picture(url, artwork::NO_AVATAR), side, side)
}

/// Round the image itself: GPUI's parent content mask clips rectangularly.
fn picture_frame(source: gpui_kit::gpui::ImageSource, w: f32, h: f32) -> Div {
    div().w(px(w)).h(px(h)).flex_none().overflow_hidden().child(
        img(source)
            .w(px(w))
            .h(px(h))
            .object_fit(ObjectFit::Cover)
            .rounded(px(2.)),
    )
}

// Loading hints (`loading_hint` / `empty_hint`) live in `widgets/loading.rs`
// — the shared loading state of every page.

/// The toast stack, bottom-right. Motion is 1:1 Argus (`frontend/dialogs/
/// toasts.rs:255-284`): 250 ms `ease-out` sliding down 16 px while fading in,
/// 167 ms `ease-in` sliding 24 px left while fading out; the progress is
/// sampled from the clock every frame. The card is Argus's flyout form
/// (`toasts.rs:288-302`): an opaque `flyout` face in a 1 px `stroke_strong`
/// border, 8 px radius, **no shadow** — "Toasts omit drop shadows and
/// separate via border + opaque surface" — icon and text 10 px apart (the
/// card's own gap; 8 px is the gap *between* cards, `:262`). The event face
/// blocks clicks on the page beneath the stack.
pub fn toast_stack(app: &App, p: &Palette, window: &mut Window, cx: &mut Context<View>) -> Div {
    toast_cards(app, p, window, cx, toast_width(window), false)
        .absolute()
        .right(px(RIGHT))
        .bottom(px(BOTTOM))
}

pub(crate) fn toast_width(window: &Window) -> Pixels {
    px(380.).min(window.viewport_size().width - px(2. * RIGHT))
}

pub(crate) fn toast_cards(
    app: &App,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<View>,
    width: Pixels,
    scrollable: bool,
) -> Div {
    let reduce = cx.reduce_motion();
    let ease_out = theme::ease_out_curve();
    let mut animating = false;
    let line = theme::line_height()
        .to_pixels(theme::body().into(), window.rem_size())
        .round();
    let mut stack = div().w(width).flex().flex_col().gap(px(GAP));
    for toast in &app.toasts {
        // Entrance and exit sampled from the clock; `entered * (1 - left)` is
        // continuous, so an exit that cuts the entrance short continues from
        // where it was (Argus `toasts.rs:265-273`).
        let enter = if reduce {
            1.
        } else {
            (toast.born.elapsed().as_secs_f32() / 0.25).min(1.)
        };
        let leave = toast.leaving.map(|at| {
            if reduce {
                1.
            } else {
                (at.elapsed().as_secs_f32() / 0.167).min(1.)
            }
        });
        if enter < 1. || leave.is_some_and(|l| l < 1.) {
            animating = true;
        }
        let entered = ease_out(enter);
        let left = leave.map(theme::ease_in).unwrap_or(0.);
        // Match the notification glyphs in Argus toasts.rs.
        let (glyph, color) = match toast.kind {
            NotifyType::Message => (TOAST_MESSAGE, p.accent),
            NotifyType::Warn => (TOAST_WARN, p.accent),
            NotifyType::Error => (TOAST_ERROR, p.danger),
        };
        // A stable identity prevents each timer tick from replaying the entrance.
        let key = bangumi_view_logic::motion::toast_anim_key(toast.id, toast.born.elapsed());
        stack = stack.child(
            div()
                .id(("toast", key))
                .debug_selector(move || format!("toast-{key}"))
                // Over a dialog the scroll viewport shields the whole stack.
                // Let the wheel reach it even when it lands on a card.
                .when(!scrollable, |card| card.occlude())
                .relative()
                .top(px((1. - entered) * ENTER_OFFSET))
                .left(px(left * 24.))
                .opacity(entered * (1. - left))
                .flex()
                .items_start()
                .gap(px(10.))
                .pl(px(12.))
                .pr(px(8.))
                .py(px(10.))
                .border_1()
                .border_color(p.stroke_strong)
                .rounded(px(8.))
                .bg(solid(p.flyout))
                .text_color(p.ink)
                .text_size(theme::body())
                // Leaving a toast restarts the deadline only for non-errors.
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if let Some(toast) = this.app.toasts.iter_mut().find(|t| t.id == key) {
                        toast.expires = if *hovered || toast.kind == NotifyType::Error {
                            None
                        } else {
                            Some(std::time::Instant::now() + std::time::Duration::from_millis(2500))
                        };
                    }
                    cx.notify();
                }))
                // Centre the content against the close button. A wrapped
                // message grows downwards with its icon on the first line.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .self_center()
                        .items_start()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .h(line)
                                .text_color(color)
                                .child(gpui_kit::component::Icon::new(glyph).size(px(16.))),
                        )
                        .child(toast_message(toast, p, cx)),
                )
                .child(
                    div().min_h(line).flex().items_center().child(
                        btn_small_glyph(p, TOAST_CLOSE, 14.)
                            .named(&theme::label("common.close"))
                            .dispatch_on(Action::DismissToast(toast.id), cx),
                    ),
                ),
        );
    }
    if animating {
        window.request_animation_frame();
    }
    stack
}

fn toast_message(toast: &crate::state::Toast, p: &Palette, cx: &mut Context<View>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .map(|d| match &toast.title {
            Some(title) => d
                .child(div().font_weight(theme::LABEL_WEIGHT).child(title.clone()))
                .child(
                    div()
                        .mt(px(3.))
                        .line_height(relative(1.5))
                        .text_color(p.muted)
                        .child(toast.message.clone()),
                ),
            None => d.child(toast.message.clone()),
        })
        .when(!toast.actions.is_empty(), |d| {
            d.child(div().flex().flex_wrap().gap(px(6.)).mt(px(8.)).children(
                toast.actions.iter().map(|(name, action)| {
                    btn_small(p, name.clone()).dispatch_on(action.clone(), cx)
                }),
            ))
        })
}
