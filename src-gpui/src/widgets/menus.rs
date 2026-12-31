//! Popup menus and dropdown selects (the swallow/dispatch extensions).

use super::*;
use bangumi_view_logic::menu_layout;

/// Elements that must swallow pointer presses (dialog panels, menus) so the
/// scrim underneath never receives them.
pub trait SwallowExt {
    fn swallow(self) -> Self;
}

impl SwallowExt for Div {
    fn swallow(self) -> Self {
        self.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
    }
}

impl SwallowExt for Stateful<Div> {
    fn swallow(self) -> Self {
        self.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
    }
}

/// Attach a click dispatch to a styled element.
pub trait DispatchExt {
    fn dispatch_on(self, action: Action, cx: &mut Context<View>) -> Stateful<Div>;
    /// Same, with an explicit element id (required when one screen shows the
    /// same action twice — shared ids collide and the second click is lost).
    fn dispatch_on_named(
        self,
        id: impl Into<String>,
        action: Action,
        cx: &mut Context<View>,
    ) -> Stateful<Div>;
}

impl DispatchExt for Div {
    fn dispatch_on(self, action: Action, cx: &mut Context<View>) -> Stateful<Div> {
        self.dispatch_on_named(
            crate::widgets::unique_id(format!("act-{action:?}")),
            action,
            cx,
        )
    }

    fn dispatch_on_named(
        self,
        id: impl Into<String>,
        action: Action,
        cx: &mut Context<View>,
    ) -> Stateful<Div> {
        self.id(id.into())
            .on_click(cx.listener(move |this, _, _, cx| {
                // Buttons inside clickable cards must not open the card.
                cx.stop_propagation();
                this.dispatch(action.clone(), cx);
            }))
    }
}

/// How long a segmented control's selection takes to glide to another choice
/// (Argus `widgets.rs` `segments`, SLIDE).
pub const SLIDE: std::time::Duration = std::time::Duration::from_millis(250);

/// One interactive row of a popover's item list: the shared menu-row style
/// (Argus `menus.rs:1292-1329`) dispatching into the View and closing the
/// menu after.
pub fn menu_item(
    id: (&'static str, usize),
    label: String,
    action: Action,
    view: gpui_kit::WeakEntity<View>,
) -> Stateful<Div> {
    let p = crate::theme::palette();
    div()
        .id(id)
        .flex()
        .items_center()
        .h(px(menu_layout::ROW))
        .px(px(menu_layout::ITEM_PAD_X))
        .gap(px(menu_layout::GAP))
        .rounded(px(4.))
        .text_size(theme::body())
        .text_color(p.ink)
        .hover(move |s| s.bg(p.hover))
        .on_click(move |_, _, cx: &mut gpui_kit::App| {
            cx.stop_propagation();
            view.update(cx, |this, cx| {
                this.dispatch(action.clone(), cx);
                this.dispatch(Action::CloseMenu, cx);
            })
            .ok();
        })
        .child(label)
}

// ---------------------------------------------------------------------------
// Popup menus (Argus `frontend/menus.rs`)
// ---------------------------------------------------------------------------

/// The menu title row (Bangumi's own; Argus's menus carry no title): one
/// small accent line above the entries.
const TITLE_H: f32 = 28.;

#[derive(Default)]
struct MenuScroll {
    handle: ScrollHandle,
    focus: std::cell::Cell<Option<usize>>,
}

// Persistent toggles use a check. A single-choice list uses the same
// leading accent as a select, without reserving an icon column.
fn menu_glyph(item: &crate::state::MenuItem) -> Option<gpui_kit::assets::IconName> {
    if item.checked && item.stay {
        Some(MENU_CHECK)
    } else {
        item.icon
    }
}

/// Menu rows reserve a glyph column only when needed. Disabled entries
/// are skipped by keyboard navigation.
#[allow(clippy::too_many_arguments)]
fn menu_row(
    key: &'static str,
    index: usize,
    path: Vec<usize>,
    item: &crate::state::MenuItem,
    lit: bool,
    icon_column: bool,
    p: &Palette,
    view: gpui_kit::WeakEntity<View>,
) -> AnyElement {
    let color = if item.disabled {
        p.faint
    } else if item.danger {
        p.danger
    } else {
        p.ink
    };
    let glyph = menu_glyph(item);
    let owner = !item.children.is_empty();
    let hover = p.hover;
    let click_path = path.clone();
    let hover_path = path.clone();
    let click = view.clone();
    div()
        .id((key, index))
        .role(Role::MenuItem)
        .aria_label(item.label.clone())
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(px(menu_layout::ROW))
        .px(px(menu_layout::ITEM_PAD_X))
        .gap(px(menu_layout::GAP))
        .rounded(px(4.))
        .text_color(color)
        .when(lit, |d| d.bg(p.hover))
        .when(!lit && !item.is_calendar_choice(), |d| {
            d.hover(move |s| s.bg(hover))
        })
        .when(item.checked && !item.stay, |d| {
            d.child(selection_mark(p.accent))
        })
        // The icon column: present only when the menu shows glyphs (and then
        // on every row, so the labels line up — `menu_layout::measure`).
        .when(icon_column, |d| {
            d.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .size(px(menu_layout::ICON))
                    .when_some(glyph, |d, glyph| {
                        d.child(gpui_kit::component::Icon::new(glyph).size(px(menu_layout::ICON)))
                    }),
            )
        })
        .child(div().whitespace_nowrap().child(item.label.clone()))
        .when_some(item.hint.clone(), |d, hint| {
            d.child(
                div()
                    .ml_auto()
                    .text_size(theme::caption())
                    .text_color(p.faint)
                    .child(hint),
            )
        })
        .when_some(item.detail.clone(), |d, detail| {
            d.child(
                div()
                    .ml_auto()
                    .text_size(theme::caption())
                    .text_color(p.faint)
                    .child(detail),
            )
        })
        .when(owner, |d| {
            d.child(
                div()
                    .when(item.detail.is_none(), |d| d.ml_auto())
                    .flex_shrink_0()
                    .child(
                        gpui_kit::component::Icon::new(SUBMENU_ARROW)
                            .size(px(menu_layout::CHEVRON)),
                    ),
            )
        })
        .when(!item.disabled, |d| {
            d.on_click(move |_, _, cx: &mut gpui_kit::App| {
                cx.stop_propagation();
                click
                    .update(cx, |this, cx| {
                        this.dispatch(Action::MenuClick(click_path.clone()), cx);
                    })
                    .ok();
            })
        })
        .on_hover(move |hovered: &bool, _, cx: &mut gpui_kit::App| {
            // Hovering schedules the submenu (or its close) after the delay;
            // `MenuHover(vec![])` is "off every entry" (Argus `menus.rs:926-955`).
            let path = if *hovered {
                hover_path.clone()
            } else {
                Vec::new()
            };
            view.update(cx, |this, cx| this.dispatch(Action::MenuHover(path), cx))
                .ok();
        })
        .into_any_element()
}

/// Titled menus and inline headings use the same caption face at either depth.
fn menu_metrics(
    items: &[crate::state::MenuItem],
    title: Option<&str>,
    window: &Window,
    cx: &gpui_kit::App,
) -> menu_layout::MenuMetrics {
    let (body, hint) = (theme::body(), theme::caption());
    let heading = |text: &str| theme::label_width(text, hint, window, cx).ceil().as_f32();
    let note = |text: &str| theme::text_width(text, hint, window, cx).ceil().as_f32();
    let rows: Vec<_> = items
        .iter()
        .map(|item| menu_layout::Row {
            separator: item.separator,
            label_w: if item.is_heading() {
                heading(&item.label)
            } else {
                theme::text_width(&item.label, body, window, cx)
                    .ceil()
                    .as_f32()
            },
            hint_w: item.hint.as_deref().map(note),
            detail_w: item.detail.as_deref().map(note),
            has_children: !item.children.is_empty(),
            glyph: menu_glyph(item).is_some(),
        })
        .collect();
    menu_layout::measure(&rows, title.map(heading))
}

/// The open menu and its submenu over the page (Argus `menus.rs:1370-1415`):
/// ROW 30 / INSET 4 / MIN 120 (the floor deviation of
/// `menu_layout::MIN_WIDTH`) / SEPARATOR 9, an 8 px radius on an opaque
/// `flyout` face with a 1 px `stroke_strong` border and no shadow, and the
/// `flyout-in` entrance (0.96 → 1 over 167 ms). The panel is placed against
/// the anchor here, with the measured rows (Argus `menus.rs:386-410`): its
/// top-left corner lands on the anchor — the pointer for a context menu, the
/// trigger's corner for a button menu — spreading right and down, flipping
/// only where it would leave the window.
pub fn popup_menu(
    menu: &mut crate::state::PopupMenu,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<View>,
) -> AnyElement {
    let reduce = cx.reduce_motion();
    let view = cx.entity().downgrade();
    let metrics = menu_metrics(&menu.items, menu.title.as_deref(), window, cx);
    let title_h = if menu.title.is_some() { TITLE_H } else { 0. };
    let viewport = window.viewport_size();
    let (x, y) = menu_layout::menu_origin(
        menu.anchor,
        (metrics.width, metrics.height + title_h),
        (viewport.width.as_f32(), viewport.height.as_f32()),
        false,
    );
    // A folded schedule can exceed the height of a short window. Track the
    // offset so submenus still open beside their owner after scrolling.
    let available = (viewport.height.as_f32() - y - menu_layout::MARGIN).max(0.);
    let scroll = (metrics.height + title_h > available).then(|| {
        let scroll = window
            .use_keyed_state("popup-menu-scroll", cx, |_, _| {
                std::rc::Rc::new(MenuScroll::default())
            })
            .read(cx)
            .clone();
        let index = match menu.focus {
            menu_layout::MenuFocus::Top(index) if menu.focus_visible => {
                Some(index + usize::from(menu.title.is_some()))
            }
            _ => None,
        };
        if scroll.focus.replace(index) != index
            && let Some(index) = index
        {
            scroll.handle.scroll_to_item(index);
        }
        scroll
    });
    let offset = scroll.as_ref().map_or(0., |s| s.handle.offset().y.as_f32());
    let entered = if reduce {
        1.
    } else {
        theme::ease_out(
            (menu.opened.elapsed().as_secs_f32() / (menu_layout::ENTER_MS / 1000.)).min(1.),
        )
    };
    if entered < 1. {
        window.request_animation_frame();
    }
    // The submenu beside its owner, placed toward the free side (Argus
    // `menus.rs:417-470`). Placement is layout: the renderer measures it and
    // records where it landed, which way its arrow keys read.
    let submenu = menu.sub.clone();
    let mut layer = div()
        .absolute()
        .inset_0()
        .id("menu-layer")
        .on_scroll(|_, _, cx| cx.stop_propagation());
    let panel = menu_panel(
        "menu-item",
        &menu.items,
        &metrics,
        title_h,
        menu.title.clone(),
        scroll.as_ref().map(|s| (&s.handle, available)),
        x,
        y,
        menu.focus,
        menu.focus_visible,
        &menu.hover,
        menu.sub.as_ref().map(|sub| sub.owner),
        false,
        entered,
        p,
        view.clone(),
    );
    layer = layer.child(panel);
    if let Some(sub) = submenu {
        let Some(owner) = menu.items.get(sub.owner) else {
            return layer.into_any_element();
        };
        let sub_metrics = menu_metrics(&owner.children, None, window, cx);
        let (origin, on_left) = menu_layout::submenu_origin(
            (x, y),
            (metrics.width, metrics.height + title_h),
            metrics.tops.get(sub.owner).copied().unwrap_or(0.) + title_h + offset,
            (sub_metrics.width, sub_metrics.height),
            (viewport.width.as_f32(), viewport.height.as_f32()),
            false,
        );
        // What the keyboard needs back from the measurement.
        if let Some(open) = menu.sub.as_mut() {
            open.origin = Some(origin);
            open.on_left = on_left;
        }
        let entered = if reduce {
            1.
        } else {
            theme::ease_out(
                (sub.opened.elapsed().as_secs_f32() / (menu_layout::ENTER_MS / 1000.)).min(1.),
            )
        };
        if entered < 1. {
            window.request_animation_frame();
        }
        let sub_focus = match menu.focus {
            menu_layout::MenuFocus::Sub(index) => Some(index),
            _ => None,
        };
        layer = layer.child(menu_panel(
            "submenu-item",
            &owner.children,
            &sub_metrics,
            0.,
            None,
            None,
            origin.0,
            origin.1,
            sub_focus
                .map(menu_layout::MenuFocus::Sub)
                .unwrap_or(menu_layout::MenuFocus::Tab),
            menu.focus_visible,
            // Submenu rows key their hover / click path as [owner, index]
            // (the same path `menu_row` builds below), so the hover list is
            // the full path and the owner is the open submenu's top entry.
            // Passing None here made every submenu row address the first
            // top-level entry's children — the nav-position submenu kept
            // working only while it happened to be entry 0; once the More
            // menu put 用户/设置/关于 ahead of it, its click dispatched
            // [0, 1] into a childless row and silently did nothing.
            &menu.hover,
            Some(sub.owner),
            true,
            entered,
            p,
            view.clone(),
        ));
    }
    layer.into_any_element()
}

/// One menu panel: the surface and its rows (Argus `menus.rs:1370-1415`).
#[allow(clippy::too_many_arguments)]
fn menu_panel(
    key: &'static str,
    items: &[crate::state::MenuItem],
    metrics: &menu_layout::MenuMetrics,
    title_h: f32,
    title: Option<String>,
    scroll: Option<(&ScrollHandle, f32)>,
    x: f32,
    y: f32,
    focus: menu_layout::MenuFocus,
    focus_visible: bool,
    hover: &[usize],
    open_owner: Option<usize>,
    sub: bool,
    entered: f32,
    p: &Palette,
    view: gpui_kit::WeakEntity<View>,
) -> AnyElement {
    let mut panel = div()
        // The surface takes an id of its own (stable per level) so its hover
        // can be listened to; row ids stay `("menu-item", index)` below.
        .id(format!("{key}-surface"))
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(metrics.width))
        .when_some(scroll, |panel, (handle, height)| {
            panel
                .max_h(px(height))
                .overflow_y_scroll()
                .track_scroll(handle)
        })
        .flex()
        .flex_col()
        .p(px(menu_layout::INSET))
        .rounded(px(8.))
        .border_1()
        .border_color(p.stroke_strong)
        // Opaque face, no shadow: menus separate via border + surface (Argus
        // `menus.rs:1376-1378`, `docs/design/window.md`).
        .bg(solid(p.flyout))
        .text_size(theme::body())
        .line_height(relative(1.4))
        .text_color(p.ink)
        .whitespace_nowrap()
        // The face swallows presses (no click-through to the page) and
        // occludes the hover of what lies beneath it (Argus `menus.rs:1387`
        // `.occlude()` + the two `on_mouse_down` stops).
        .occlude()
        .swallow();
    if sub {
        // Reaching the submenu keeps it open: its whole surface — rows,
        // padding and the gap beside the owner alike — supersedes any pending
        // hover timer (Argus `menus.rs:1391-1396`).
        let interrupt = view.clone();
        panel = panel.on_hover(move |hovered: &bool, _, cx: &mut gpui_kit::App| {
            if *hovered {
                interrupt
                    .update(cx, |this, cx| this.dispatch(Action::MenuHoverInterrupt, cx))
                    .ok();
            }
        });
    }
    if entered < 1. {
        // `flyout-in`: grows from `ENTER_SCALE` (0.96) to 1 over 167 ms, no
        // fade (Argus `menus.rs:24, :216-223`).
        let scale = menu_layout::ENTER_SCALE + (1. - menu_layout::ENTER_SCALE) * entered;
        panel = panel.paint_transform(gpui_kit::LiveTransformValue::zoom(scale, 1.));
    }
    let heading = |title: String, height: f32| {
        div()
            .h(px(height))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(menu_layout::ITEM_PAD_X))
            .text_size(theme::caption())
            .font_weight(theme::LABEL_WEIGHT)
            .text_color(p.accent)
            .child(title)
    };
    if let Some(title) = title {
        panel = panel.child(heading(title, title_h));
    }
    for (index, item) in items.iter().enumerate() {
        if item.is_heading() {
            panel = panel.child(heading(item.label.clone(), menu_layout::ROW));
            continue;
        }
        let path: Vec<usize> = if sub {
            // A submenu row's path names its owner first.
            // The owner is always passed (see the submenu `menu_panel`
            // call); never fall back to entry 0 — before this was fixed a
            // missing owner silently routed the click into the first
            // top-level item's children.
            vec![open_owner.unwrap_or(usize::MAX), index]
        } else {
            vec![index]
        };
        let focused = match focus {
            menu_layout::MenuFocus::Top(i) if !sub => i == index,
            menu_layout::MenuFocus::Sub(i) if sub => i == index,
            _ => false,
        };
        // Highlight when hovered, keyboard-focused, or owning the open
        // submenu; never a disabled row (Argus `menus.rs:1256-1260`).
        let lit = !item.disabled
            && (hover == path.as_slice()
                || (focus_visible && focused)
                || (!sub && open_owner == Some(index)));
        if item.separator {
            panel = panel.child(
                div()
                    .id((key, index))
                    .flex_shrink_0()
                    .h(px(1.))
                    .mx(px(-menu_layout::INSET))
                    .my(px(menu_layout::INSET))
                    .bg(p.stroke),
            );
            continue;
        }
        panel = panel.child(menu_row(
            key,
            index,
            path,
            item,
            lit,
            metrics.icon_column,
            p,
            view.clone(),
        ));
    }
    panel.into_any_element()
}
