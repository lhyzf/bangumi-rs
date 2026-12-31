//! Argus `frontend/widgets.rs` drop-down and `OpenSelect` state. Keep this
//! control until Kit Select supports a shadowless flyout, clipped roll
//! transitions and a trigger sized to the longest option.
//!
//! Placement estimates the trigger bounds from the press location. A
//! prepaint bounds probe could supply the exact anchor.

use super::*;
use crate::actions::SelectKind;
use crate::state::App;

/// One list row (Argus `widgets.rs:1626`).
const ITEM: f32 = 32.;
/// The gap between trigger and list (`:1627`).
const GAP: f32 = 4.;
/// Room kept from the window's edges (`:1628`).
const MARGIN: f32 = 8.;
/// The roll: 167 ms `ease_out` opening from the control's edge, 83 ms
/// closing back toward it, neither fading (Argus `:1630-1644`).
const OPEN_MS: f32 = 0.167;
const CLOSE_MS: f32 = 0.083;

/// The drop-down trigger with its list while it is open (or rolling up).
/// The press anchors the list through [`crate::state::OpenSelect::press_y`].
pub fn open_select(
    kind: SelectKind,
    app: &App,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<View>,
) -> AnyElement {
    let (options, selected) = crate::reduce::select_options(app, kind);
    let is_open = app.select.as_ref().is_some_and(|open| open.kind == kind);
    let id = super::unique_id(format!("select-{kind:?}"));
    let labels = options
        .into_iter()
        .enumerate()
        .map(|(i, (label, _))| (label, Some(i) == selected));
    let trigger = select_trigger(id, labels, is_open, p).on_click(cx.listener(
        move |this, event: &gpui_kit::ClickEvent, _, cx| {
            cx.stop_propagation();
            this.dispatch(
                Action::OpenSelectMenu(kind, event.position().y.as_f32()),
                cx,
            );
        },
    ));
    let mut wrap = div().relative().flex_shrink_0().child(trigger);
    if let Some(surface) = select_list(kind, app, window, cx) {
        wrap = wrap.child(surface);
    }
    wrap.into_any_element()
}

/// Share the trigger width rule with selects, using the menu's section headings.
pub fn calendar_order_button(
    app: &App,
    p: &Palette,
    cx: &mut Context<View>,
) -> gpui_kit::base::Button {
    use bangumi_view_logic::calendar::CalendarOrder;

    let current = app.calendar.order;
    let labels = CalendarOrder::GROUPS
        .into_iter()
        .chain(CalendarOrder::SORTS)
        .map(|order| (order.title(), order == current));
    let open = app
        .menu
        .as_ref()
        .and_then(|menu| menu.items.iter().find(|item| !item.disabled))
        .is_some_and(crate::state::MenuItem::is_calendar_choice);
    let anchor = std::rc::Rc::new(std::cell::Cell::new((0., 0.)));
    let probe = anchor.clone();
    select_trigger(super::unique_id("calendar-order"), labels, open, p)
        .accessibility_label(format!(
            "{} {}",
            bangumi_core::tr!("pages.calendar.order.label"),
            current.title()
        ))
        .child(
            canvas(
                move |bounds, _, _| {
                    probe.set((bounds.left().as_f32(), (bounds.bottom() + px(GAP)).as_f32()));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            let (x, y) = anchor.get();
            this.dispatch(Action::OpenCalendarOrderMenu(x, y), cx);
        }))
}

fn select_trigger(
    id: String,
    labels: impl Iterator<Item = (String, bool)>,
    is_open: bool,
    p: &Palette,
) -> gpui_kit::base::Button {
    // The label column: every option stacked, the unchosen ones without
    // height, so the button is as wide as the longest (Argus `:1410-1423`).
    let column = div()
        .flex_1()
        .flex()
        .flex_col()
        .children(labels.map(|(label, current)| {
            div()
                .whitespace_nowrap()
                .when(!current, |d| d.h_0().overflow_hidden().invisible())
                .child(label)
        }));
    gpui_kit::base::Button::new(id)
        .relative()
        .h(px(32.))
        .flex()
        .flex_shrink_0()
        .items_center()
        .pl(px(11.))
        .pr(px(10.))
        .gap(px(10.))
        .rounded(px(4.))
        .border_1()
        .border_color(p.stroke)
        .bg(if is_open {
            p.control_hover
        } else {
            p.control_face
        })
        .text_color(p.ink)
        .text_size(theme::body())
        .active(move |s| s.text_color(p.muted))
        .child(control_edge(p))
        .child(column)
        .child(gpui_kit::component::Icon::new(SELECT_ARROW).size(px(12.)))
        // The press must not reach the click-away layer under the list.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// The main action opens the current site. The chevron shows the shared select list and a
/// selection both opens and updates the current site. Use the trigger face until a shared
/// split button provides these actions.
pub fn site_split_button(
    app: &App,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<View>,
) -> AnyElement {
    let (options, selected) = crate::reduce::select_options(app, SelectKind::AirSites);
    let shown = selected
        .and_then(|index| options.get(index))
        .map(|(label, _)| label.clone())
        .unwrap_or_default();
    let primary_action = selected
        .and_then(|index| options.get(index))
        .map(|(_, action)| action.clone());
    let is_open = app
        .select
        .as_ref()
        .is_some_and(|open| open.kind == SelectKind::AirSites);
    // The primary half: the shown site's own face (the trigger recipe
    // minus the label column and the chevron).
    let mut primary = div()
        .id(super::unique_id("sites-split-primary"))
        .relative()
        .flex()
        .items_center()
        .h(px(32.))
        .pl(px(11.))
        .pr(px(10.))
        .text_size(theme::body())
        .font_weight(theme::LABEL_WEIGHT)
        .text_color(p.ink)
        .whitespace_nowrap()
        .child(shown)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    if let Some(action) = primary_action {
        let open_site = cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.dispatch(action.clone(), cx);
        });
        primary = primary
            .hover(move |s| s.bg(p.control_hover))
            .active(move |s| s.bg(p.press))
            .on_click(open_site);
    }
    // The chevron half drops the list, anchored to the whole control.
    let toggle = cx.listener(move |this, event: &gpui_kit::ClickEvent, _, cx| {
        cx.stop_propagation();
        this.dispatch(
            Action::OpenSelectMenu(SelectKind::AirSites, event.position().y.as_f32()),
            cx,
        );
    });
    let chevron = div()
        .id(super::unique_id("sites-split-chevron"))
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .h(px(32.))
        .w(px(30.))
        .border_l_1()
        .border_color(p.stroke)
        .hover(move |s| s.bg(p.control_hover))
        .active(move |s| s.bg(p.press))
        .child(gpui_kit::component::Icon::new(SELECT_ARROW).size(px(12.)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(toggle);
    let mut wrap = div()
        .relative()
        .flex_shrink_0()
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(p.stroke)
        .bg(if is_open {
            p.control_hover
        } else {
            p.control_face
        })
        .child(control_edge(p))
        .child(primary)
        .child(chevron);
    if let Some(surface) = select_list(SelectKind::AirSites, app, window, cx) {
        wrap = wrap.child(surface);
    }
    wrap.into_any_element()
}

/// The chrome [`site_split_button`] adds to its shown label: the face's
/// 1 px stroke on both sides, the primary half's 11/10 px label padding and
/// the chevron half's 30 px plus its 1 px left stroke.
const SITE_SPLIT_CHROME: f32 = 54.;

/// The width [`site_split_button`] lays out for the shown site — its chrome
/// plus the label measured at the face's own 13 px (the same measurement
/// the command bar folds labels with). The episode header measures the
/// collection line's room against it, to show that line's hover hint only
/// when the line ellipsizes (`frontend/pages/episode/mod.rs`).
pub fn site_split_button_width(app: &App, window: &Window, cx: &gpui_kit::App) -> f32 {
    let (options, selected) = crate::reduce::select_options(app, SelectKind::AirSites);
    let shown = selected
        .and_then(|index| options.get(index))
        .map(|(label, _)| label.clone())
        .unwrap_or_default();
    theme::label_width(&shown, theme::body(), window, cx)
        .ceil()
        .as_f32()
        + SITE_SPLIT_CHROME
}

/// The open list of a drop-down (or of the split button's chevron): unrolls
/// from its control's edge over 167 ms and rolls back over 83 ms from as
/// far as it had come (Argus `:1630-1644`), flipping above the control when
/// there is no room below (`:1654-1665`). Painted in the deferred pass,
/// over the page below its control.
fn select_list(
    kind: SelectKind,
    app: &App,
    window: &mut Window,
    cx: &mut Context<View>,
) -> Option<AnyElement> {
    let p = crate::theme::palette();
    let open = app.select.as_ref().filter(|open| open.kind == kind);
    let interactive = open.is_some();
    let reduce = cx.reduce_motion();
    // As in Argus v0.10.1, stop drawing the outgoing list once it has
    // rolled up. An invisible list must not keep requesting frames.
    let (open, shown) = if let Some(open) = open {
        let shown = if reduce {
            1.
        } else {
            theme::ease_out((open.opened.elapsed().as_secs_f32() / OPEN_MS).min(1.))
        };
        (open, shown)
    } else {
        let (open, at) = app.select_leaving.as_ref()?;
        let left = 1. - at.elapsed().as_secs_f32() / CLOSE_MS;
        if reduce || open.kind != kind || left <= 0. {
            return None;
        }
        let rolled = theme::ease_out(
            (at.saturating_duration_since(open.opened).as_secs_f32() / OPEN_MS).min(1.),
        );
        (open, left * rolled)
    };
    if shown < 1. {
        window.request_animation_frame();
    }
    // Where the list goes: under the control, or over it where there is no
    // room below (Argus `:1654-1665`); at least as wide as the control and
    // never shorter than three rows (`:1656-1660`).
    let viewport = window.viewport_size();
    let wanted = open.options.len() as f32 * ITEM + 10.;
    let below = viewport.height.as_f32() - open.press_y - GAP - MARGIN;
    let above = open.press_y - GAP - MARGIN;
    let up = below < wanted && above > below;
    let max_height = (if up { above } else { below }).max(ITEM * 3.).max(ITEM);
    let height = wanted.min(max_height);
    let scrolls = wanted > max_height;
    let top = if up { -(GAP + height) } else { 32. + GAP };
    let list = div()
        .id(format!("select-list-{}", kind_tag(kind)))
        .debug_selector(|| format!("select-list-{}", kind_tag(kind)))
        .min_w_full()
        .max_h(px(max_height))
        .overflow_y_scroll()
        .p(px(4.))
        // Reserve the scroll-bar gutter only when the list overflows (Argus
        // `:1686-1688`); `widgets::scrollbar` paints it (10 px).
        .pr(px(4. + if scrolls { 10. } else { 0. }))
        .border_1()
        .border_color(p.stroke_strong)
        .rounded(px(8.))
        // Opaque flyout face, no shadow (Argus `:1684-1690`).
        .bg(solid(p.flyout))
        .text_size(theme::body())
        .text_color(p.ink)
        // The list swallows presses and occludes what lies beneath it
        // (Argus `widgets.rs:1676` `.when(interactive, |d| d.occlude())`).
        .when(interactive, |list| {
            list.occlude()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        })
        .children(open.options.iter().enumerate().map(|(index, (label, _))| {
            let selected = Some(index) == open.selected;
            let pick = cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.dispatch(Action::SelectPick(index), cx);
            });
            let move_active = cx.listener(move |this, _: &gpui_kit::MouseMoveEvent, _, cx| {
                this.dispatch(Action::SelectHover(index), cx);
            });
            div()
                .id(("select-option", index))
                .relative()
                .h(px(ITEM))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .whitespace_nowrap()
                .when(index == open.active, |d| d.bg(p.hover))
                .active(move |s| s.bg(p.press))
                // As in Argus widgets.rs, mark the selection while the fill follows focus.
                .when(selected, |d| {
                    d.child(crate::widgets::selection_mark(p.accent))
                })
                .child(label.clone())
                .when(interactive, |row| {
                    row.on_mouse_move(move_active).on_click(pick)
                })
        }));
    // The roll clips the list at the edge it grew from (Argus `:1750-1763`).
    // The self-drawn scroll bar rides over the list (Argus `:1732`).
    let bar_id = format!("select-list-{}", kind_tag(kind));
    let handle = crate::widgets::scroll_handle(&bar_id);
    let list = div()
        .relative()
        .child(list.track_scroll(&handle))
        .when(interactive && scrolls, |list| {
            list.child(crate::widgets::scrollbar(&bar_id, &handle, &p, cx))
        });
    let surface = if shown < 1. {
        let clip = px(height * shown);
        let hidden = if up { px(height) - clip } else { px(0.) };
        div()
            .absolute()
            .left(px(0.))
            .top(px(top + f32::from(hidden)))
            .h(clip)
            .overflow_hidden()
            .child(list.mt(px(-f32::from(hidden))))
            .into_any_element()
    } else {
        list.absolute().left(px(0.)).top(px(top)).into_any_element()
    };
    Some(SelectSurface(surface).into_any_element())
}

// Unlike Argus's root overlay, our list is attached to the trigger. Resolve
// its owner at layout time, inside Kit's LayerScope, so a page list never
// gains dialog priority merely because a dialog is open.
#[derive(IntoElement)]
struct SelectSurface(AnyElement);

impl RenderOnce for SelectSurface {
    fn render(self, _: &mut Window, _: &mut gpui_kit::App) -> impl IntoElement {
        let priority = if gpui_kit::base::layer_priority(0) > 0 {
            gpui_kit::base::TOP_PRIORITY
        } else {
            gpui_kit::base::POPUP_PRIORITY + 2
        };
        deferred(self.0).with_priority(priority)
    }
}

/// A stable tag for the list's element id (Argus keys it by its control).
fn kind_tag(kind: SelectKind) -> &'static str {
    match kind {
        SelectKind::Language => "language",
        SelectKind::ProxyMode => "proxy",
        SelectKind::SubjectType => "type",
        SelectKind::ProgressFilter => "progress-filter",
        SelectKind::ProgressOrder => "progress-order",
        SelectKind::SearchCategory => "category",
        SelectKind::AirSites => "sites",
        SelectKind::GraphicsAdapter => "gpu",
    }
}
