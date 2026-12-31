//! The toggle switch: 40 × 20, thumb sliding on Fluent's move curve (Argus
//! `src-gpui/src/frontend/widgets.rs:975-1073`).
//!
//! Why hand-rolled: the component `Switch` paints its own capsule and thumb
//! with no way to adopt the interface's 40 × 20 geometry, its 12 → 14 → 17 × 14
//! thumb or the 167 ms `ease_move` slide; replaceable once it does. The
//! geometry is Argus's `toggle` line for line.

use super::*;
use gpui_kit::base::motion::transition;

/// The slide of the thumb between ends (Argus `widgets.rs:987-993`).
const SLIDE_MS: u64 = 167;

/// The on/off word beside the switch (`min_w` 26, muted — Argus
/// `widgets.rs:1004-1014`).
fn state_word(value: bool) -> String {
    let key = if value { "common.on" } else { "common.off" };
    theme::label(key)
}

/// A settings toggle: the on/off word and the switch, wired to `action`.
pub fn toggle(
    p: &Palette,
    name: impl Into<String>,
    value: bool,
    action: Action,
    window: &mut Window,
    cx: &mut Context<View>,
) -> AnyElement {
    let id = super::unique_id(format!("toggle-{action:?}"));
    // The thumb rides one `ease_move` transition between 0 and 20 px (Argus
    // `widgets.rs:987-993`).
    let offset = transition(
        format!("{id}-thumb"),
        if value { 20f32 } else { 0. },
        theme::fluent(SLIDE_MS, theme::ease_move),
        window,
        cx,
    );
    let group: SharedString = format!("switch-{id}").into();
    let thumb = if value { p.on_accent } else { p.muted };
    let name = name.into();
    let pressed = cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        this.dispatch(action.clone(), cx);
    });
    let border_on = p.accent;
    let border_off = p.muted;
    let hover_face = brighter(p.accent);
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .flex_shrink_0()
        .child(
            div()
                .min_w(px(26.))
                .flex()
                .justify_end()
                .text_color(p.muted)
                .child(state_word(value)),
        )
        .child(
            gpui_kit::base::Button::new(id)
                .group(group.clone())
                .role(Role::Switch)
                .accessibility_label(name)
                .relative()
                .w(px(40.))
                .h(px(20.))
                .flex_shrink_0()
                .rounded(px(10.))
                .border_1()
                .border_color(if value { border_on } else { border_off })
                .bg(if value {
                    p.accent
                } else {
                    p.background.opacity(0.)
                })
                .when(value, |b| b.hover(move |s| s.bg(hover_face)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(offset))
                        .w(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .id("switch-thumb")
                                .size(px(12.))
                                .rounded_full()
                                .bg(thumb)
                                .group_hover(group.clone(), |s| s.size(px(14.)))
                                .group_active(group, |s| s.w(px(17.)).h(px(14.))),
                        ),
                )
                .on_click(pressed)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        )
        .into_any_element()
}
