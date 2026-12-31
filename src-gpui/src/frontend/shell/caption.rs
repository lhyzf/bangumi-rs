//! Title row and window controls (Argus `frontend/caption.rs` and `layout.rs`).
//! macOS keeps its native traffic lights. Windows uses 46 × 32 caption buttons.
//! `app_owns_titlebar_drag` delegates dragging to the app. Double-clicks
//! follow the platform preference through `titlebar_double_click`.

use super::*;
use gpui_kit::base::{GlobalState, InteractiveElementExt, TextSelection};
use gpui_kit::component::ActiveTheme as _;
#[cfg(target_os = "windows")]
use gpui_kit::component::Icon;

/// macOS's traffic lights are the system's own; the brand starts after their
/// 80 px slot (gpui-component `TITLE_BAR_LEFT_PADDING`, title_bar.rs:24-27).
#[cfg(target_os = "macos")]
const TITLE_BAR_LEFT_PADDING: f32 = 80.;
#[cfg(not(target_os = "macos"))]
const TITLE_BAR_LEFT_PADDING: f32 = 12.;
/// Windows uses 46 × 32 caption buttons, matching Argus caption.rs.
/// macOS uses a 32 × 32 pin alongside the native traffic lights.
#[cfg(target_os = "windows")]
const BUTTON_WIDTH: f32 = 46.;
#[cfg(not(target_os = "windows"))]
const BUTTON_WIDTH: f32 = 32.;
/// The pin's corner: a caption button is square (Argus `caption.rs`'s
/// `button` carries no rounding), the macOS tool-form pin keeps a 4 px
/// face.
#[cfg(target_os = "windows")]
const PIN_RADIUS: f32 = 0.;
#[cfg(not(target_os = "windows"))]
const PIN_RADIUS: f32 = 4.;
/// The keep-on-top button and its test anchor (Argus `caption.rs:19-20`).
pub(super) const KEEP_ON_TOP_BUTTON: &str = "caption-on-top";
/// The brand's fixed chrome beside the title text: 4 px left padding + the
/// 24 px logo mark + the 10 px gap (Argus `layout.rs:842-861`).
const BRAND_CHROME: f32 = 4. + 24. + 10.;

/// The width the caption buttons column takes (mirrors `caption_buttons`,
/// both shells): the keep-on-top pin where the platform has a level route
/// and, on Windows, the three native buttons beside it.
fn caption_buttons_width() -> f32 {
    let pinned = if keep_on_top::available() { 1. } else { 0. };
    #[cfg(target_os = "windows")]
    {
        BUTTON_WIDTH * (3. + pinned)
    }
    #[cfg(not(target_os = "windows"))]
    {
        BUTTON_WIDTH * pinned
    }
}

impl View {
    /// Start a window move on the first motion after an unhandled press.
    /// Suppress text selection as in `gpui-component/title_bar.rs`.
    pub(super) fn drag_gesture(
        &self,
        region: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        region
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.title_drag_armed = !window.default_prevented();
                    GlobalState::suppress_text_selection(cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.title_drag_armed = false),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, _| this.title_drag_armed = false))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.title_drag_armed = false;
                    return;
                }
                if this.title_drag_armed {
                    this.title_drag_armed = false;
                    TextSelection::end(window, cx);
                    cx.stop_active_drag(window);
                    window.start_window_move();
                }
            }))
    }

    /// The Toolbar zone: the whole title row (Argus `caption.rs:37-80`
    /// `title_row`, carrying the content of `layout.rs:832-887`).
    pub(super) fn title_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let height = theme::dimension("toolbarHeight");
        // The title text keeps one line and ellipsizes when the row runs
        // out of room (the window title truncates — it never wraps or
        // pushes the row apart), with the full text in a hover hint only
        // when it truncates (全局「截断才 tooltip」口径, `pages/grid.rs`).
        // The width it clips at is what the row leaves after the
        // traffic-lights slot, the caption buttons column and the brand's
        // own chrome (`nav_layout::caption_title_width`).
        let title_w = nav_layout::caption_title_width(
            self.app.window_size.0,
            TITLE_BAR_LEFT_PADDING,
            caption_buttons_width(),
            BRAND_CHROME,
        );
        let brand = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(4.))
            .flex_shrink_0()
            // Spanning the side pane lines the brand up with the page
            // (Argus `layout.rs:842-861`).
            .when(!self.navigation_at_top(window), |d| {
                d.min_w(px((self.visible_side_nav_width(window) - 8.).max(0.)))
            })
            .text_size(theme::content())
            .text_color(p.ink)
            .child(crate::widgets::app_logo(24., window))
            .child(
                div()
                    .w(px(title_w))
                    .child(crate::frontend::pages::ellipsized_line(
                        theme::label("common.appTitle"),
                        theme::content(),
                        theme::LABEL_WEIGHT,
                        title_w,
                        window,
                        cx,
                    )),
            );
        let row = div()
            .id("title-bar")
            .h(height)
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .bg(p.background)
            .pl(px(TITLE_BAR_LEFT_PADDING))
            .child(
                div()
                    .h_full()
                    .w_0()
                    .flex_grow(1.)
                    .min_w_0()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .window_control_area(WindowControlArea::Drag)
                    .child(brand),
            )
            .child(
                div()
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    // Kit can place a tall dialog 16 px from the window edge.
                    // Keep the complete caption hit areas above its surface.
                    .child(
                        deferred(self.caption_buttons(&p, window, cx))
                            .with_priority(gpui_kit::base::TOP_PRIORITY),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex_grow(1.)
                            .window_control_area(WindowControlArea::Drag),
                    ),
            );
        self.drag_gesture(row, cx)
            // The system decides what a double click does
            // (`AppleActionOnDoubleClick`), never a custom zoom.
            .on_double_click(cx.listener(|_, _, window, _| window.titlebar_double_click()))
            .into_any_element()
    }

    /// Hide the pin on platforms without window-level control. Its tooltip
    /// describes the next action (Argus `caption.rs`).
    fn keep_on_top_button(&self, p: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let on_top = self.app.prefs.always_on_top;
        // Argus `caption.rs:121-126` reads the same kit roles (the
        // secondary button's face pair); both shells set the kit tokens
        // from the same design tokens (`theme/mod.rs`).
        let kit = cx.theme();
        let ink = kit.foreground;
        let (hover, press, hover_ink) = (
            kit.secondary_hover,
            kit.secondary_active,
            kit.secondary_foreground,
        );
        let title: SharedString = theme::label(if on_top {
            "shell.caption.unpin"
        } else {
            "shell.caption.pin"
        })
        .into();
        // Kept on top, the pin is filled and takes the accent (Argus
        // `PinFilledIcon` + accent at `caption.rs:137-142`; the icons-fills
        // pipeline draws the filled twin of the one glyph).
        let glyph = if on_top {
            Glyph::filled(PIN_ON_TOP_FILLED)
        } else {
            Glyph::outline(PIN_ON_TOP)
        };
        let glyph_ink = if on_top { p.accent } else { ink };
        div()
            .id(KEEP_ON_TOP_BUTTON)
            .relative()
            .flex_shrink_0()
            .w(px(BUTTON_WIDTH))
            .h(px(BUTTON_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(PIN_RADIUS))
            .text_color(ink)
            .hover(move |s| s.bg(hover).text_color(hover_ink))
            .active(move |s| s.bg(press).text_color(hover_ink))
            .role(Role::Button)
            .aria_label(theme::label("shell.caption.pin"))
            .aria_toggled(if on_top {
                Toggled::True
            } else {
                Toggled::False
            })
            .tooltip(move |window, cx| crate::widgets::tooltip(title.clone(), window, cx))
            // The glyph keeps its own colour across the hover dim: the
            // accent pin is the on state, not a hover effect (Argus hands
            // the icon its colour explicitly at `caption.rs:138-140`).
            .child(
                div()
                    .text_color(glyph_ink)
                    .child(crate::widgets::moving_icon(
                        KEEP_ON_TOP_BUTTON,
                        glyph,
                        Some(px(14.)),
                        cx,
                    )),
            )
            // The pointer coming onto the button swings the pin (Argus
            // `caption.rs:143` `icon_probe`; `icon_motion.rs:67`).
            .child(crate::widgets::icon_probe(
                KEEP_ON_TOP_BUTTON,
                PIN_ON_TOP,
                cx,
            ))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                let effects = reduce(&mut this.app, Action::ToggleAlwaysOnTop);
                this.run_effects(effects, cx);
                keep_on_top::set(this.app.prefs.always_on_top);
                cx.notify();
            }))
    }
}

/// macOS supplies the other window controls.
#[cfg(not(target_os = "windows"))]
impl View {
    fn caption_buttons(&self, p: &Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .h(px(BUTTON_HEIGHT))
            .items_center()
            .when(keep_on_top::available(), |d| {
                d.child(self.keep_on_top_button(p, cx))
            })
    }
}

/// Windows keeps the Argus caption form: minimize, maximize (restore while
/// maximized) and close as native caption areas, the pin before them
/// (`caption.rs:147-178`). The faces are Argus's own (`caption.rs:121-131`
/// `plain`/`close`): the secondary pair under hover ink for min/max/restore
/// and the danger pair under a white glyph for close. Both shells set the
/// kit tokens from the same design tokens (`theme/mod.rs`), so the colors
/// match one-to-one.
#[cfg(target_os = "windows")]
impl View {
    fn caption_buttons(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        use gpui_kit::component::Sizable as _;
        let kit = cx.theme();
        let ink = kit.foreground;
        let plain = (
            kit.secondary_hover,
            kit.secondary_active,
            kit.secondary_foreground,
        );
        let close = (kit.danger, kit.danger_active, kit.danger_foreground);
        let button = move |id: &'static str, (hover, press, hover_ink): (Hsla, Hsla, Hsla)| {
            div()
                .id(id)
                .relative()
                .flex_shrink_0()
                .w(px(BUTTON_WIDTH))
                .h(px(BUTTON_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .text_color(ink)
                .hover(move |s| s.bg(hover).text_color(hover_ink))
                .active(move |s| s.bg(press).text_color(hover_ink))
        };
        let native = |id, area, glyph: IconName, colors| {
            button(id, colors)
                .window_control_area(area)
                .child(Icon::new(glyph).small())
        };
        div()
            .flex()
            .h(px(BUTTON_HEIGHT))
            .when(keep_on_top::available(), |d| {
                d.child(self.keep_on_top_button(p, cx))
            })
            .child(native(
                "minimize",
                WindowControlArea::Min,
                WINDOW_MINIMIZE,
                plain,
            ))
            .child(if window.is_maximized() {
                native("restore", WindowControlArea::Max, WINDOW_RESTORE, plain)
            } else {
                native("maximize", WindowControlArea::Max, WINDOW_MAXIMIZE, plain)
            })
            .child(native(
                "close",
                WindowControlArea::Close,
                WINDOW_CLOSE,
                close,
            ))
    }
}
