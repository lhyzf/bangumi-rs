//! Control edges, focus marks and popup shadows — the small painted pieces a
//! Fluent control is completed with (Argus `src-gpui/src/frontend/widgets.rs:369-444`)
//! plus the one drop shadow the design allows (`flyout_shadow`,
//! `widgets.rs:1863-1880`). Everything here is a plain `Div` the caller drops
//! into a `relative` control; no component owns these details.

use super::*;

/// A colour forced opaque: flyout faces (`solid(flyout)`) stay readable over
/// whatever is behind them (Argus `widgets.rs:369-371`).
pub fn solid(color: Hsla) -> Hsla {
    Hsla { a: 1., ..color }
}

/// Lighter, like the interface's `filter: brightness(1.08)` on hover (Argus
/// `widgets.rs:565-569`).
pub fn brighter(color: Hsla) -> Hsla {
    Hsla {
        l: (color.l * 1.08).min(1.),
        ..color
    }
}

/// The stronger bottom edge of a Fluent control, over its 1 px stroke; the
/// control must be `relative` (Argus `widgets.rs:372-381`).
pub fn control_edge(p: &Palette) -> Div {
    div()
        .absolute()
        .left(px(3.))
        .right(px(3.))
        .bottom(px(-1.))
        .h(px(1.))
        .bg(p.control_edge)
}

/// The accent bottom bar of a Fluent text box (`width` high in `color`,
/// 2 px in `Palette::accent` while focused): drawn over the box's 1 px stroke
/// and inside its bottom edge. A box paints its border over its children, so
/// this goes on a `relative` wrapper without a border, laid over the box
/// (Argus `widgets.rs:383-393`).
pub fn accent_edge(color: Hsla, width: Pixels) -> Div {
    div()
        .absolute()
        .left(px(3.))
        .right(px(3.))
        .bottom_0()
        .h(width)
        .bg(color)
}

/// Focus ring around a keyboard-focused box: a 2 px outline 1 px outside its
/// edge, around its 4 px corners. `border` is the box's own border width,
/// which absolutely placed children start inside of. The box must be
/// `relative` (Argus `widgets.rs:395-413`).
pub fn focus_ring(color: Hsla, border: Pixels) -> Div {
    let out = -(border + px(3.));
    div()
        .absolute()
        .top(out)
        .bottom(out)
        .left(out)
        .right(out)
        .border_2()
        .border_color(color)
        .rounded(px(7.))
}

/// A text box's placeholder: `Palette::faint` in the interface face at the
/// 13 px base size, whatever the box's own font. The component's built-in
/// placeholder takes the input's font and `Palette::muted`, so boxes leave
/// theirs empty and draw this one under the text, where the caret stays
/// visible. It takes the input's line height, so it sits on the line the text
/// will. `left` and `right` are the box's padding, where its text starts and
/// ends (Argus `widgets.rs:415-444`).
pub fn placeholder(text: SharedString, left: Pixels, right: Pixels, p: &Palette) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(left)
        .right(right)
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(theme::body())
        .line_height(relative(1.25))
        .text_color(p.faint)
        // The input under it is named by the same text: assistive technology
        // would read it twice (Argus `widgets.rs:438-443`).
        .child(Text::new_inaccessible(text))
}

/// The one popup surface every flyout shares: an opaque `flyout` face in a
/// 1 px `stroke_strong` border, 8 px radius and **no shadow** (Argus
/// `docs/design/window.md`, cited by `menus.rs:1376-1378` and
/// `widgets.rs:1687`). Applied after the component's own `popover_style`,
/// whose ring shadow it turns off (gpui-component refines the caller's style
/// last, `popover.rs:347-360`).
pub fn flyout_face<T: gpui_kit::Styled + Sized>(surface: T, p: &Palette) -> T {
    surface
        .bg(solid(p.flyout))
        .border_1()
        .border_color(p.stroke_strong)
        .rounded(px(8.))
        .shadow_none()
}

/// Drop shadow for modal dialogs only; menus, drop-down lists and toasts omit
/// shadows and separate via border + opaque surface (Argus
/// `widgets.rs:1861-1880`, `docs/design/window.md`). The two layers differ
/// between light and dark surfaces.
pub fn flyout_shadow(dark: bool) -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(0., 0., 0., if dark { 0.42 } else { 0.14 }),
            offset: point(px(0.), px(if dark { 12. } else { 8. })),
            blur_radius: px(if dark { 32. } else { 28. }),
            spread_radius: px(0.),
            inset: false,
        },
        BoxShadow {
            color: hsla(0., 0., 0., if dark { 0.25 } else { 0.06 }),
            offset: point(px(0.), px(2.)),
            blur_radius: px(if dark { 8. } else { 6. }),
            spread_radius: px(0.),
            inset: false,
        },
    ]
}
