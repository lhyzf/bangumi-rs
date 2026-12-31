//! Calendar and collection share a group picker. Selecting a heading opens the list and
//! selecting a row restores the grid at that group.
//! Clip both views to the content column while bangumi_view_logic::semantic_zoom scales the
//! incoming list down from outside the viewport.

use super::*;
use bangumi_view_logic::layout::PAGE_GUTTER;
use bangumi_view_logic::semantic_zoom;

/// The page-specific `id` scopes row keys. At `t = 0` the grid is at rest.
/// Choosing a title invokes `pick`. Pressing the backdrop dismisses the list
/// without moving the grid or forwarding the press.
pub fn zoom_picker(
    p: &Palette,
    id: &'static str,
    t: f32,
    names: &[String],
    pick: impl Fn(&mut View, usize, &mut Context<View>) + Copy + 'static,
    close: impl Fn(&mut View, &mut Context<View>) + 'static,
    cx: &mut Context<View>,
) -> AnyElement {
    let pose = semantic_zoom::swap(t).1;
    // The picker list is a scroll container of its own, keyed like the
    // page scrollers (`widgets::scrollbar::scroll_handle`): with many groups
    // in a short window the rows keep their 48 px and the list scrolls —
    // they are never squeezed or clipped out of reach. The grouped view's
    // scroll handle is not touched.
    let list_key = format!("{id}-list");
    let list_scroll = scroll_handle(&list_key);
    let rows = names.iter().enumerate().map(|(index, name)| {
        let control = SharedString::from(unique_id(format!("{id}-{index}")));
        gpui_kit::base::Button::new(control)
            .w_full()
            .h(px(48.))
            // Keep the 48 px row height in the overflowing flex column: the
            // row must scroll, not shrink to fit the viewport.
            .flex_none()
            .px(px(24.))
            .justify_start()
            .rounded(px(6.))
            .text_size(theme::subtitle())
            .font_weight(theme::LABEL_WEIGHT)
            .text_color(p.ink)
            .hover(move |s| s.bg(p.hover))
            .role(Role::Tab)
            .accessibility_label(name.clone())
            .child(name.clone())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                pick(this, index, cx);
            }))
            // A press here is not one in the backdrop behind the row,
            // which would close the picker before the click lands.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    });
    // The rows take the grouped view's horizontal page frame: its scroll
    // body sits `.p(px(PAGE_GUTTER))`, so the picker list carries the same
    // inset and the rows (and their hover highlight) line up with the
    // grid's content edges instead of running to the column edge.
    let list = div()
        .id(SharedString::from(unique_id(format!("{id}-list"))))
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&list_scroll)
        .flex()
        .flex_col()
        // Keep the page gutter on every side so the last row stays clear of the viewport
        // edge.
        .pt(px(PAGE_GUTTER))
        .px(px(PAGE_GUTTER))
        .pb(px(PAGE_GUTTER))
        .children(rows);
    // The column clips the swap: the grab's enlarged rows enter from
    // outside it instead of spilling over the window frame
    // (`widgets::visual_clip`, the output-space clip). The scroll bar rides
    // the picker's own scroller (the page scrollers' `scrollbar` metrics).
    visual_clip(
        div()
            .id(SharedString::from(unique_id(format!("{id}-backdrop"))))
            .absolute()
            .inset_0()
            .bg(p.background)
            .paint_transform(gpui_kit::LiveTransformValue::zoom(pose.scale, pose.opacity))
            .child(list)
            .child(scrollbar(&format!("{id}-list-bar"), &list_scroll, p, cx))
            // A press in the list's empty space is not one in the grouped
            // view behind the picker: the backdrop swallows it like rows
            // and menus do (`widgets::SwallowExt`), and the click it makes
            // still swaps back — the desktop escape hatch.
            .swallow()
            // The list's empty space swaps back without moving (the
            // platform's toggle is the header tap; this is the desktop
            // escape hatch alongside it).
            .on_click(cx.listener(move |this, _, _, cx| {
                close(this, cx);
            }))
            .into_any_element(),
    )
}

/// Give sticky and inline headings distinct IDs. Both open the same picker.
pub fn zoom_group_head(
    p: &Palette,
    id: impl Into<SharedString>,
    caption: &str,
    on_tap: impl Fn(&mut View, &mut Context<View>) + 'static,
    cx: &mut Context<View>,
) -> AnyElement {
    gpui_kit::base::Button::new(id.into())
        .w_full()
        .justify_start()
        .rounded(px(4.))
        .hover(move |s| s.bg(p.hover))
        .role(Role::Button)
        .accessibility_label(caption.to_string())
        .child(group_head(p, caption.to_string()))
        .on_click(cx.listener(move |this, _, _, cx| {
            // The sticky heading lies over the cards: a click on it is not
            // one in them (mouse events bubble front to back until a
            // handler stops them).
            cx.stop_propagation();
            on_tap(this, cx);
        }))
        .into_any_element()
}
