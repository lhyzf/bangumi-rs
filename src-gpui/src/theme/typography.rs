//! The type scale: the theme's base font size, the scale that follows the
//! size the user chose, and the text metrics drawn and measured with the one
//! interface family (Argus `src-gpui/src/frontend/theme.rs:604-667`).

use super::design::{design, dimension, warn_once};
use super::families::font_fallbacks;
use bangumi_view_logic::layout::TextSize;
use bangumi_view_logic::prefs::FONT_SIZE_DEFAULT;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    App, DefiniteLength, FontFeatures, FontWeight, Hsla, Pixels, TextRun, Window, px, relative,
};
use std::cell::Cell;

/// The weight labels reserve and draw at (Argus `theme.rs:10-12`): Semibold
/// (600) would resolve to the Bold face for Chinese glyphs, so the interface
/// labels stick to Medium — the width a tab reserves and the weight the
/// chosen one draws.
pub const LABEL_WEIGHT: FontWeight = FontWeight::MEDIUM;

thread_local! {
    /// The base font size (`fontSize`) over the theme's, see `font`.
    static FONT_SCALE: Cell<f32> = const { Cell::new(1.) };
}

/// The theme's base font size, which the interface's text sizes are written
/// for (Argus `theme.rs:608-611`).
pub fn base_font_size() -> f32 {
    static BASE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *BASE.get_or_init(|| match design()["fontSize"].as_f64() {
        Some(size) => size as f32,
        None => {
            warn_once("fontSize", "missing theme font size");
            FONT_SIZE_DEFAULT as f32
        }
    })
}

/// Use GPUI line metrics on all platforms, including card rows.
pub fn line_height() -> DefiniteLength {
    // Read once and share across text layouts.
    static LINE_HEIGHT: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    relative(
        *LINE_HEIGHT.get_or_init(|| match design()["lineHeight"].as_f64() {
            Some(value) => value as f32,
            None => {
                warn_once("lineHeight", "missing theme line height");
                1.4
            }
        }),
    )
}

/// A text size written for the theme's base font size, following the base
/// font size the user chose: the interface's `calc(N rem / 13)`. Spacing and
/// control sizes stay in pixels, as there (Argus `theme.rs:623-628`).
pub fn font(size: f32) -> Pixels {
    px(size * FONT_SCALE.get())
}

/// A text size from the layout tokens (figures, titles), as `font`
/// (Argus `theme.rs:630-632`).
pub fn font_dimension(key: &str) -> Pixels {
    font(f32::from(dimension(key)))
}

/// Change the base font size and invalidate cached toolbar measurements
/// via `font_epoch`. The caller reapplies the theme before redrawing.
pub fn set_font_size(size: f32) {
    let scale = size / base_font_size();
    if scale != FONT_SCALE.get() {
        FONT_SCALE.set(scale);
        super::families::bump_font_epoch();
    }
}

/// Equal-width digits shared by rendered text and its width measurements
/// (Argus `theme.rs:648-654`).
pub fn tabular() -> FontFeatures {
    static FEATURES: std::sync::OnceLock<FontFeatures> = std::sync::OnceLock::new();
    FEATURES
        .get_or_init(|| FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
        .clone()
}

/// Use the same family and fallbacks as the text drawn by the product surface
/// (Argus `theme.rs:633-647`).
pub fn text_run(text: &str, weight: FontWeight, cx: &App) -> TextRun {
    let mut font = gpui_kit::font(cx.theme().font_family.clone());
    font.fallbacks = Some(font_fallbacks());
    font.features = tabular();
    font.weight = weight;
    TextRun {
        len: text.len(),
        font,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// The width of one line of interface text at `size` (Argus `theme.rs:655-661`).
pub fn text_width(text: &str, size: Pixels, window: &Window, cx: &App) -> Pixels {
    text_width_weight(text, size, FontWeight::NORMAL, window, cx)
}

/// Reserve the selected face even when an inactive label draws at regular weight.
pub fn label_width(text: &str, size: Pixels, window: &Window, cx: &App) -> Pixels {
    text_width_weight(text, size, LABEL_WEIGHT, window, cx)
}

/// The width one line of interface text takes at `size` in `weight` (Argus
/// `layout.rs:305-322` `layout_line`): tab widths reserve the label weight
/// so choosing a tab never moves its neighbours.
pub fn text_width_weight(
    text: &str,
    size: Pixels,
    weight: FontWeight,
    window: &Window,
    cx: &App,
) -> Pixels {
    window
        .text_system()
        .layout_line(text, size, &[text_run(text, weight, cx)], None)
        .width
}

/// The width `text` takes once every digit is drawn as an 8 (Argus
/// `tables/widths.rs:310-315`): digits are tabular, so this one measurement
/// reserves the width of every value with as many digits — counters that
/// change never move what is around them.
pub fn figures_width(text: &str, size: Pixels, window: &Window, cx: &App) -> Pixels {
    text_width(
        &bangumi_view_logic::figures::figures(text),
        size,
        window,
        cx,
    )
}

/// How much taller a line of this role at `line_height` gets at the
/// chosen font size: what the interface's content-sized boxes grew by, for
/// heights written here in pixels (zero at the default size; Argus
/// `theme.rs:662-667`).
pub fn text_growth(role: TextSize, line_height: f32) -> Pixels {
    (text_size(role) - px(design_size(role))) * line_height
}

/// Layout selects roles before scaling, so changing the base size never
/// changes which card or episode template is active.
fn design_size(role: TextSize) -> f32 {
    match role {
        TextSize::Micro => 10.,
        TextSize::Caption => 12.,
        TextSize::Body => base_font_size(),
        TextSize::Content => 14.,
        TextSize::Subtitle => 16.,
        TextSize::Title => 20.,
        TextSize::Headline => 24.,
        TextSize::Display => 48.,
    }
}

pub fn text_size(role: TextSize) -> Pixels {
    font(design_size(role))
}

pub fn micro() -> Pixels {
    text_size(TextSize::Micro)
}

pub fn caption() -> Pixels {
    text_size(TextSize::Caption)
}

pub fn body() -> Pixels {
    text_size(TextSize::Body)
}

pub fn content() -> Pixels {
    text_size(TextSize::Content)
}

pub fn subtitle() -> Pixels {
    text_size(TextSize::Subtitle)
}

pub fn title() -> Pixels {
    text_size(TextSize::Title)
}

pub fn headline() -> Pixels {
    text_size(TextSize::Headline)
}

pub fn display() -> Pixels {
    text_size(TextSize::Display)
}
