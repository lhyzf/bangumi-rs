//! Hover hints (Argus `src-gpui/src/frontend/widgets.rs:472-562`, showing
//! layer `tips.rs:20-29`): one line in the system tooltip font, wrapping at
//! 420 px where a sentence runs on, and hidden while a menu is open (Argus
//! `menus.rs:233-239`).
//!
//! Tooltip text is laid out apart from the window's root, so none of the
//! interface's text style reaches it: the family and its fallbacks are set
//! here explicitly (without them an English system locale draws Chinese in
//! the Japanese stack — Argus `widgets.rs:505-522`).

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tooltip lines are as tall as the tooltip font's own line spacing (1.33
/// em, as the system draws tooltip text — Argus `widgets.rs:478-480`).
const TOOLTIP_LINE_HEIGHT: f32 = 4. / 3.;

/// How wide a hint for a sentence or two wraps (Argus `tips.rs:28`).
pub const WRAP_WIDTH: f32 = 420.;

/// Whether a menu is open: a hint's delay and the element it belongs to know
/// nothing of a menu opened over them, and the hint would show on top of it
/// (Argus `menus::in_the_way`, `menus.rs:233-239`). The frame's renderer
/// reports it here at the start of every frame.
static MENU_IN_THE_WAY: AtomicBool = AtomicBool::new(false);

/// Records whether the frame draws an open menu (`frontend` calls this first).
pub fn set_menu_in_the_way(open: bool) {
    MENU_IN_THE_WAY.store(open, Ordering::Relaxed);
}

fn menu_in_the_way() -> bool {
    MENU_IN_THE_WAY.load(Ordering::Relaxed)
}

/// A hover hint as it shows: not at all while a menu is open (Argus
/// `widgets.rs:484-492`).
struct Hint(AnyView);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if menu_in_the_way() {
            div().into_any_element()
        } else {
            self.0.clone().into_any_element()
        }
    }
}

/// A tooltip set in the system tooltip font (Argus `widgets.rs:494-522`).
fn tooltip_text(
    tooltip: gpui_kit::component::tooltip::Tooltip,
) -> gpui_kit::component::tooltip::Tooltip {
    let (family, fallbacks) = theme::tooltip_font();
    let mut tooltip = tooltip
        // Hover surfaces stay shadow-free (Argus `widgets.rs:506-508`).
        .shadow_none()
        .font_family(family)
        .font_features(theme::tabular())
        .text_size(theme::caption())
        .line_height(relative(TOOLTIP_LINE_HEIGHT));
    tooltip.text_style().font_fallbacks = Some(fallbacks);
    tooltip
}

/// A hover hint with one line of text (Argus `widgets.rs:493-507`).
pub fn tooltip(
    text: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> AnyView {
    let view =
        tooltip_text(gpui_kit::component::tooltip::Tooltip::new(text.into())).build(window, cx);
    cx.new(|_| Hint(view)).into()
}

/// A tooltip for a sentence or two: it wraps at `max` like a system tooltip,
/// where a plain one runs on in a single line past the window (Argus
/// `widgets.rs:524-562`). Tooltips are laid out at their min-content size,
/// which for text is its unwrapped width, so a long text gets the width it
/// wraps at.
pub fn wrapping_tooltip(
    text: SharedString,
    max: Pixels,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> AnyView {
    let (family, fallbacks) = theme::tooltip_font();
    let mut tooltip_font = gpui_kit::font(family);
    tooltip_font.fallbacks = Some(fallbacks);
    tooltip_font.features = theme::tabular();
    let size = theme::caption();
    let natural = text
        .split('\n')
        .map(|line| {
            let run = TextRun {
                len: line.len(),
                font: tooltip_font.clone(),
                color: Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(SharedString::from(line.to_owned()), size, &[run], None)
                .width
        })
        .fold(px(0.), Pixels::max);
    let view = tooltip_text(gpui_kit::component::tooltip::Tooltip::element(
        move |_, _| div().when(natural > max, |d| d.w(max)).child(text.clone()),
    ))
    .build(window, cx);
    cx.new(|_| Hint(view)).into()
}
