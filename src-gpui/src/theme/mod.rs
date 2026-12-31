//! Theme: the single source of colors and type scale.
//!
//! Design tokens live in `resources/theme.json` (Argus's arrangement): this
//! module is the public surface — `design` resolves the tokens,
//! `palette` turns them into the `Palette` snapshot the UI passes around,
//! `typography`/`families` own the type scale and font stacks, and `motion`
//! the Fluent transitions. The surface mirrors the top level of Argus
//! `src-gpui/src/frontend/theme.rs`. The product's text roles are resolved
//! in `typography` against the base size in `theme.json`.

mod design;
mod families;
mod motion;
mod palette;
mod typography;

pub use design::{design, dimension, role, token};
pub use families::{
    Chosen, choose_font, chosen_font, display_font, font_epoch, font_fallbacks,
    interface_uses_fallback, locale_changed, mono_font, resolve_families, theme_font, tooltip_font,
};
pub use motion::{
    apply_scroll_curve, bezier, ease_enter, ease_in, ease_move, ease_out, ease_out_curve, fluent,
    mix, motion_duration, motion_duration_of, settle, transition, transition_slow,
};
pub use palette::{EpPalette, Palette};
pub use typography::{
    LABEL_WEIGHT, base_font_size, body, caption, content, display, figures_width, font,
    font_dimension, headline, label_width, line_height, micro, set_font_size, subtitle, tabular,
    text_growth, text_run, text_size, text_width, text_width_weight, title,
};

use families::{Kind, family};
use gpui_kit::component::theme::Theme;
use gpui_kit::{App, Context, Div, Hsla, IntoElement, Render, Stateful, Styled, Window, div, px};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

/// The mode the whole UI currently draws with. The View resolves the user
/// setting (plus the OS appearance for "system") once per render and stores
/// it here, so free functions and widget helpers can reach the palette
/// without threading it through every call.
static ACTIVE: AtomicU8 = AtomicU8::new(0);

pub fn set_active(mode: ThemeMode) {
    ACTIVE.store(
        match mode {
            ThemeMode::Light => 0,
            ThemeMode::Dark => 1,
        },
        Ordering::Relaxed,
    );
}

pub fn active() -> ThemeMode {
    match ACTIVE.load(Ordering::Relaxed) {
        1 => ThemeMode::Dark,
        _ => ThemeMode::Light,
    }
}

/// The palette of the active mode.
pub fn palette() -> Palette {
    Palette::cached(active())
}

// -- localized text (Argus `frontend/theme.rs:824-841`) ----------------------

/// The interface text for `key`: the catalogs the desktop registered with
/// `bangumi_core::i18n` (`bangumi_view_logic::catalog`). A missing key shows
/// the key itself — drawing never panics.
pub fn label(key: &str) -> String {
    bangumi_core::i18n::text(key)
}

/// A count with fixed thousands separators.
pub fn count(value: i64) -> String {
    bangumi_view_logic::format::count(value)
}

/// A grouped integer with plural selection independent of its separators:
/// the raw value selects the form, the grouped one renders (Argus
/// `theme.rs:831-836`).
pub fn counted(key: &str, value: i64, extra: &[(&str, &dyn std::fmt::Display)]) -> String {
    let display = bangumi_view_logic::format::count(value);
    let mut args: Vec<(&str, &dyn std::fmt::Display)> = vec![("count", &display)];
    args.extend_from_slice(extra);
    bangumi_core::i18n::format_count(key, value, &args)
}

/// A fractional quantity keeps its raw value for the language's plural rules
/// (Argus `theme.rs:838-841`).
pub fn quantity(key: &str, value: f64) -> String {
    bangumi_core::i18n::format_count(key, value, &[("count", &value)])
}

/// The system accent and the two shades Argus draws `primary` from (Argus
/// `argus-core/src/theme.rs:11-15`).
#[derive(Clone, Copy)]
struct SystemAccent {
    light2: Hsla,
    dark1: Hsla,
}

/// Argus `frontend/theme.rs:239-245` reads the Windows system accent.
/// Use the product accent on all platforms until a UISettings probe exists.
#[cfg(windows)]
fn accent_colors() -> Option<SystemAccent> {
    None
}

/// See the Windows stub above: non-Windows platforms never had a system
/// accent in Argus either (`argus-core/src/theme.rs:36-39`).
#[cfg(not(windows))]
fn accent_colors() -> Option<SystemAccent> {
    None
}

/// Whether the window draws over the system backdrop material (Mica; Argus
/// `platform::supports_backdrop`): the OS build exposes
/// `DWMWA_SYSTEMBACKDROP_TYPE` and no opaque-window mode was requested (Argus
/// `src-gpui/src/shell.rs:242-269 detect_mica`, which rejects that mode: an
/// HWND-bound swap chain ignores alpha and would paint the theme background
/// itself). Computed per call; both inputs are fixed for the run.
pub fn supports_backdrop() -> bool {
    bangumi_app::platform::supports_backdrop()
}

/// The colour the text blend expects behind a translucent window, or `None`
/// where the window draws an opaque background of its own: the theme's
/// `window-bg`, the colour Mica holds behind an inactive window and tints
/// from behind an active one (Argus `theme.rs:301-304`, `305-316`
/// `backdrop_subpixel_text`). `set_subpixel_backdrop` is the matching window
/// call; the sync point is `ProductSurface::prepare` below. Cached per mode
/// so the per-frame sync reads one cell.
fn subpixel_backdrop() -> Option<gpui_kit::Rgba> {
    thread_local! {
        static CACHE: std::cell::Cell<Option<(ThemeMode, gpui_kit::Rgba)>> =
            const { std::cell::Cell::new(None) };
    }
    if !supports_backdrop() {
        return None;
    }
    let mode = active();
    if let Some((cached, color)) = CACHE.get()
        && cached == mode
    {
        return Some(color);
    }
    let color = token("window-bg", mode == ThemeMode::Dark).into();
    CACHE.set(Some((mode, color)));
    Some(color)
}

/// Apply the product mapping after `Theme::change` replaces the full
/// component theme (Argus `frontend/theme.rs:209-304`).
pub fn apply(mode: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    Theme::change(
        match mode {
            ThemeMode::Light => gpui_kit::component::theme::ThemeMode::Light,
            ThemeMode::Dark => gpui_kit::component::theme::ThemeMode::Dark,
        },
        window,
        cx,
    );
    let dark = mode == ThemeMode::Dark;
    let color = |key: &str| token(key, dark);
    resolve_families(cx);
    let sans = family(Kind::Sans);
    let theme = Theme::global_mut(cx);
    let mut tokens = theme.semantic_tokens();
    tokens.colors.background = color("window-bg");
    tokens.colors.foreground = color("ink");
    // Opaque: menus paint their shadow under the whole surface, where it
    // would darken a translucent one.
    tokens.colors.surface = Hsla {
        a: 1.,
        ..color("flyout")
    };
    tokens.colors.surface_foreground = color("ink");
    tokens.colors.primary = color("accent");
    if let Some(accent) = accent_colors() {
        tokens.colors.primary = if dark { accent.light2 } else { accent.dark1 };
    }
    tokens.colors.primary_foreground = color("on-accent");
    tokens.colors.secondary = color("control");
    tokens.colors.secondary_foreground = color("ink");
    tokens.colors.muted = color("layer");
    tokens.colors.muted_foreground = color("ink-2");
    // The semantic `accent` role is the hover fill, not the `accent` token
    // (Argus `theme.rs:251`); do not "fix" the mismatch.
    tokens.colors.accent = color("hover");
    tokens.colors.accent_foreground = color("ink");
    tokens.colors.destructive = color("danger");
    tokens.colors.destructive_foreground = color("on-danger");
    tokens.colors.border = color("stroke");
    tokens.colors.input = color("control");
    tokens.colors.ring = color("accent");
    tokens.typography.md.size = body();
    tokens.typography.sans = sans;
    tokens.typography.mono = mono_font();
    theme.apply_semantic_tokens(&tokens);
    theme.colors.group_box = color("layer");
    theme.colors.list_hover = color("hover");
    // The workspace card paints the layer; the table itself stays clear.
    theme.colors.table = color("layer").opacity(0.);
    theme.colors.table_head = color("layer").opacity(0.);
    theme.colors.table_head_foreground = color("ink-2");
    theme.colors.table_hover = color("hover");
    theme.colors.table_row_border = color("stroke").opacity(0.);
    // Selected rows: the accent at 15%, with the mark drawn by the row itself
    // (`widgets::selection_mark`, Argus `theme.rs`).
    theme.colors.table_active = theme.colors.primary.opacity(crate::widgets::SELECTED_TINT);
    theme.colors.table_active_border = theme.colors.primary.opacity(0.);
    theme.list.active_highlight = true;
    // Use the product danger tokens for the caption close button.
    theme.colors.danger = color("danger");
    theme.colors.danger_hover = color("danger");
    theme.colors.danger_active = color("danger").opacity(0.9);
    theme.colors.danger_foreground = color("on-danger");
    theme.colors.tab_foreground = color("ink-2");
    theme.colors.tab_active_foreground = color("ink");
    theme.colors.tab_active = color("control-checked");
    theme.colors.tab_bar = color("control");
    theme.colors.tab_bar_segmented = color("window-bg").blend(color("control"));
    theme.colors.switch = color("ink-3");
    theme.colors.switch_thumb = color("window-bg");
    theme.colors.table_even = color("layer").opacity(0.);
    theme.colors.title_bar = color("window-bg").opacity(0.);
    theme.colors.title_bar_border = color("stroke").opacity(0.);
    theme.colors.chart_1 = color("cpu");
    theme.colors.chart_2 = color("mem");
    theme.colors.chart_3 = color("io");
    theme.colors.chart_4 = color("net");
    theme.colors.chart_5 = color("gpu");
    theme.colors.chart_bullish = color("bat");
    // Dialogs dim the window with their own fading layer; the component
    // backdrop only takes the clicks outside them (Argus `theme.rs:294-296`).
    theme.colors.overlay = color("scrim").opacity(0.);
    // Dialogs, menus and notices use an 8 px corner radius.
    theme.radius_lg = px(8.);
    theme.tokens = theme.colors.into();
    Theme::sync_base(cx);
}

/// Registers the product surface: the typography every part of the
/// interface inherits (Argus `src-gpui/src/frontend/theme.rs:317-346`).
/// Call once during application init, before any window is opened: a
/// `base::Root` captures the registered factories when it is created.
pub fn install_surface(cx: &mut App) {
    gpui_kit::base::Root::register_plugin(cx, |_, _| ProductSurface);
}

struct ProductSurface;

impl Render for ProductSurface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl gpui_kit::base::RootPlugin for ProductSurface {
    fn prepare(&mut self, window: &mut Window, _: &mut Context<Self>) {
        // Text sizes are written as `N / unit` of the rem, so the unit sets
        // the rem every logical length resolves against (Argus
        // `theme.rs:327-329`).
        window.set_rem_size(dimension("unit"));
        // Keep the text blend's expected backdrop colour on the theme's
        // window background (Argus `theme.rs:301-304`; there `theme::apply`
        // holds the window). This hook synchronizes window-scoped state on
        // every root render and the call is idempotent, so the colour tracks
        // the theme whether the change arrived from a setting or the OS.
        window.set_subpixel_backdrop(subpixel_backdrop());
    }

    fn style(&self, surface: &mut Stateful<Div>, _: &mut Window, _: &mut App) {
        // Keep inherited text, Kit components and measured runs on the same face.
        surface.text_style().font_family = Some(family(Kind::Sans));
        // Characters the interface family lacks (Chinese above all) fall
        // back through the theme's font list. Left to the platform text
        // system, an English locale can render Chinese in a Japanese face
        // (Argus `theme.rs:330-338`).
        surface.text_style().font_fallbacks = Some(font_fallbacks());
        // Keep changing readings stable across pages, dialogs and notices.
        surface.text_style().font_features = Some(tabular());
        // The page, dialogs and notices inherit the shared body line height.
        surface.text_style().line_height = Some(line_height());
        // Over the system backdrop the root surface itself stays clear so
        // the material shows through (Argus `theme.rs:339-347`); on an opaque
        // window the component root paints the theme background.
        if supports_backdrop() {
            use gpui_kit::Refineable;
            surface
                .style()
                .refine(&gpui_kit::StyleRefinement::default().bg(gpui_kit::transparent_black()));
        }
    }
}
