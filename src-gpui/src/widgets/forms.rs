//! Use the custom [`toggle`] alongside Kit's Checkbox and Rating. Argus
//! uses spin and select controls for its forms. Kit exposes the checkbox
//! radius and border through the shared theme.

use super::*;

/// Settings toggle: the shared [`toggle`], wired to the action (Argus
/// `widgets.rs:975-1073`).
pub fn switch_control(
    p: &Palette,
    on: bool,
    action: Action,
    window: &mut Window,
    cx: &mut Context<View>,
) -> AnyElement {
    toggle(
        p,
        theme::label("common.settingSwitch"),
        on,
        action,
        window,
        cx,
    )
}

/// Checkbox (私密 …).
pub fn checkbox_control(
    p: &Palette,
    checked: bool,
    label: &str,
    action: Action,
    cx: &mut Context<View>,
) -> Checkbox {
    let _ = p;
    Checkbox::new(super::unique_id(format!("check-{action:?}")))
        .checked(checked)
        // Kit's rem-based label otherwise stays fixed as the dialog text grows.
        .text_size(theme::body())
        .items_center()
        .label(label.to_string())
        .on_change(cx.listener(move |this, _, _, cx| {
            this.dispatch(action.clone(), cx);
        }))
}

/// A checkbox without a visible label — a list row's own enable box beside
/// the row's name (the sites dialog): `name` is its accessibility label,
/// and `key` (the row's stable key, never the action — the action carries
/// the checked value it will set) keeps the element id stable across
/// frames while the state flips.
pub fn checkbox_box(
    key: &str,
    checked: bool,
    name: &str,
    action: Action,
    cx: &mut Context<View>,
) -> Checkbox {
    Checkbox::new(super::unique_id(format!("check-{key}")))
        .checked(checked)
        .accessibility_label(name.to_string())
        .on_change(cx.listener(move |this, _, _, cx| {
            this.dispatch(action.clone(), cx);
        }))
}

/// Star rating 0–N (评分).
pub fn rating_control(p: &Palette, value: i64, action: Action, cx: &mut Context<View>) -> Rating {
    let color = p.accent;
    Rating::new(super::unique_id(format!("rating-{action:?}")))
        .max(10)
        .value(value.clamp(0, 10) as usize)
        .color(color)
        .on_click(cx.listener(move |this, value: &usize, _, cx| {
            let _ = value;
            this.dispatch(action.clone(), cx);
        }))
}
