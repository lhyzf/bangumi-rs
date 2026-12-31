//! The semantic palette (Argus `src-gpui/src/frontend/theme.rs:16-207`): the
//! roles the UI reads, built from the theme tokens with Argus's derived
//! colours (`on_card`, `remainder`, `chart_surface`) and cached per theme.
//!
//! Deviation (intentional): Argus's `Palette::build` mixes the component
//! theme's semantic colours with raw tokens (its `apply` fills the component
//! theme from the same tokens first). Here every role comes from `token()`
//! directly, so the palette is right before `theme::apply` runs and the free
//! `palette()` entry needs no `App`. The values match once both are wired.

use super::ThemeMode;
use super::design::token;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Hsla};

/// `name` over `layer` over `window-bg`, as one opaque colour (Argus
/// `theme.rs:77-82`): translucent fills stacked on the window surface
/// darken, so card faces are precomposed.
fn on_card(name: &str, dark: bool) -> Hsla {
    let color = token("window-bg", dark)
        .blend(token("layer", dark))
        .blend(token(name, dark));
    Hsla { a: 1., ..color }
}

/// What, laid over `under`, gives `over` in its place: both are the same
/// colour at different strengths (the strokes are white or black; GPUI
/// borders have one colour, so this paints the stronger bottom edge — Argus
/// `theme.rs:85-90`).
fn remainder(under: Hsla, over: Hsla) -> Hsla {
    Hsla {
        a: 1. - (1. - over.a) / (1. - under.a),
        ..over
    }
}

/// Resolved colour roles for one mode.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Light or dark as built.
    pub dark: bool,
    // -- Argus semantic roles --------------------------------------------
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub background: Hsla,
    /// The opaque window surface. Over the backdrop `background` goes clear,
    /// so anything that *draws in* the window colour — a glyph on an ink
    /// mark (Argus `solid(window-bg)`) — takes this instead.
    pub window_bg: Hsla,
    pub layer: Hsla,
    /// The opaque floor under chart curves.
    pub chart_surface: Hsla,
    pub layer_strong: Hsla,
    pub stroke: Hsla,
    pub stroke_strong: Hsla,
    pub tip: Hsla,
    pub control: Hsla,
    pub hover: Hsla,
    pub hover_strong: Hsla,
    pub press: Hsla,
    /// Use the same brand pink for the Argus accent role in both themes.
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub danger: Hsla,
    pub on_danger: Hsla,
    /// The status-pill dots (Argus `theme.rs:181-182` `network`/`io`, the
    /// chart colours reused as state tones): ok and warn.
    pub network: Hsla,
    pub io: Hsla,
    /// Opaque equivalents of the translucent control colours over a card.
    pub face: Hsla,
    pub raised: Hsla,
    /// Fluent control faces (translucent) over whatever is behind.
    pub control_face: Hsla,
    pub control_hover: Hsla,
    pub control_checked: Hsla,
    /// Laid over the 1 px stroke along a control's bottom so the combined
    /// alpha matches `stroke_strong`.
    pub control_edge: Hsla,
    /// Icons standing in for a missing glyph.
    pub glyph: Hsla,
    pub flyout: Hsla,
    /// Custom scrollbar thumb, at rest and under the pointer.
    pub scroll_thumb: Hsla,
    pub scroll_thumb_hover: Hsla,
    /// Number-box spin buttons: face, arrow, arrow under the pointer.
    pub spin_face: Hsla,
    pub spin_arrow: Hsla,
    pub spin_arrow_hover: Hsla,
    /// Blog and discussion links.
    pub link: Hsla,
    /// Side navigation surface.
    pub sidebar: Hsla,
    /// Selected navigation pill.
    pub nav_selected: Hsla,
    /// Card surface on the page background.
    pub card: Hsla,
    pub card_border: Hsla,
    /// Dark command bar (episode page footer).
    pub command_bar: Hsla,
    /// Brand-pink variants (`chrome-*` keys): the light/dark shades around
    /// `accent`.
    pub chrome_strong: Hsla,
    pub chrome_soft: Hsla,
    pub chrome_wash: Hsla,
    /// Grey dialog button surface (取消 / 确认).
    pub flat_face: Hsla,
    pub flat_hover: Hsla,
    /// Collection status colors are shared between themes, like [`EpPalette`].
    pub status_wish: Hsla,
    pub status_collect: Hsla,
    pub status_do: Hsla,
    pub status_on_hold: Hsla,
    pub status_dropped: Hsla,
    /// Keep ep-gray at #808080 in both modes.
    pub ep_gray: Hsla,
    pub notify_message: Hsla,
    pub notify_warn: Hsla,
    pub notify_error: Hsla,
    pub ep: EpPalette,
}

/// Episode tiles have seven visual states with the same colors in both themes.
#[derive(Debug, Clone, Copy)]
pub struct EpPalette {
    pub default_bg: Hsla,
    pub default_fg: Hsla,
    pub default_border: Hsla,
    pub air_bg: Hsla,
    pub air_fg: Hsla,
    pub air_border: Hsla,
    pub today_bg: Hsla,
    pub today_fg: Hsla,
    pub today_border: Hsla,
    pub watched_bg: Hsla,
    pub watched_fg: Hsla,
    pub watched_border: Hsla,
    pub queue_bg: Hsla,
    pub queue_fg: Hsla,
    pub queue_border: Hsla,
    pub drop_bg: Hsla,
    pub drop_fg: Hsla,
    pub drop_border: Hsla,
}

/// What a cached palette depends on: the mode, the accent and the base
/// colours (Argus `theme.rs:105-106`).
type PaletteKey = (ThemeMode, Hsla, Hsla, Hsla);

impl Palette {
    /// The palette of the active component theme. Built once per theme and
    /// accent: render helpers ask for it every frame, and building it parses
    /// theme tokens (Argus `theme.rs:110-130`).
    pub fn current(cx: &App) -> Self {
        thread_local! {
            static CACHE: std::cell::Cell<Option<(PaletteKey, Palette)>> =
                const { std::cell::Cell::new(None) };
        }
        let theme = cx.theme();
        let key = (
            if theme.mode == gpui_kit::component::theme::ThemeMode::Dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            theme.colors.primary,
            theme.colors.foreground,
            theme.colors.background,
        );
        if let Some((cached, palette)) = CACHE.get()
            && cached == key
        {
            return palette;
        }
        let palette = Self::build(key.0 == ThemeMode::Dark);
        CACHE.set(Some((key, palette)));
        palette
    }

    /// The palette of `mode`, cached by the mode alone: the free `theme::palette()`
    /// entry has no `App` to read the four-tuple key from, and bangumi has no
    /// dynamic accent to invalidate on.
    pub(crate) fn cached(mode: ThemeMode) -> Self {
        thread_local! {
            static CACHE: std::cell::Cell<Option<(ThemeMode, Palette)>> =
                const { std::cell::Cell::new(None) };
        }
        if let Some((cached, palette)) = CACHE.get()
            && cached == mode
        {
            return palette;
        }
        let palette = Self::build(mode == ThemeMode::Dark);
        CACHE.set(Some((mode, palette)));
        palette
    }

    /// Builds every role from the theme tokens (Argus `theme.rs:131-207`).
    fn build(dark: bool) -> Self {
        Self {
            dark,
            ink: token("ink", dark),
            muted: token("ink-2", dark),
            faint: token("ink-3", dark),
            // Over the system backdrop the window surface stays clear and
            // every place that paints `background` shows the material
            // instead (Argus `theme.rs:160-166`); on an opaque window it is
            // the theme's window background.
            background: if super::supports_backdrop() {
                token("window-bg", dark).opacity(0.)
            } else {
                token("window-bg", dark)
            },
            window_bg: token("window-bg", dark),
            layer: token("layer", dark),
            chart_surface: token("window-bg", dark).blend(token("layer", dark)),
            layer_strong: token("layer-strong", dark),
            stroke: token("stroke", dark),
            stroke_strong: token("stroke-strong", dark),
            tip: token("tip", dark),
            control: token("control", dark),
            hover: token("hover", dark),
            hover_strong: token("hover-strong", dark),
            press: token("press", dark),
            accent: token("accent", dark),
            on_accent: token("on-accent", dark),
            danger: token("danger", dark),
            on_danger: token("on-danger", dark),
            network: token("net", dark),
            io: token("io", dark),
            // Opaque equivalents of the translucent control colours over a
            // card: stacked translucent fills darken on the window surface.
            face: on_card("control", dark),
            raised: on_card("layer-strong", dark),
            control_face: token("control", dark),
            control_hover: token("control-hover", dark),
            control_checked: token("control-checked", dark),
            control_edge: remainder(token("stroke", dark), token("stroke-strong", dark)),
            glyph: token("glyph-stroke", dark),
            flyout: token("flyout", dark),
            scroll_thumb: token("scroll-thumb", dark),
            scroll_thumb_hover: token("scroll-thumb-hover", dark),
            spin_face: token("spin-face", dark),
            spin_arrow: token("spin-arrow", dark),
            spin_arrow_hover: token("spin-arrow-hover", dark),
            link: token("link", dark),
            sidebar: token("sidebar", dark),
            nav_selected: token("nav-selected", dark),
            card: token("card", dark),
            card_border: token("card-border", dark),
            command_bar: token("command-bar", dark),
            chrome_strong: token("chrome-strong", dark),
            chrome_soft: token("chrome-soft", dark),
            chrome_wash: token("chrome-wash", dark),
            flat_face: token("flat-face", dark),
            flat_hover: token("flat-hover", dark),
            status_wish: token("status-wish", dark),
            status_collect: token("status-collect", dark),
            status_do: token("status-do", dark),
            status_on_hold: token("status-on-hold", dark),
            status_dropped: token("status-dropped", dark),
            ep_gray: token("ep-gray", dark),
            notify_message: token("notify-message", dark),
            notify_warn: token("notify-warn", dark),
            notify_error: token("notify-error", dark),
            ep: EpPalette {
                default_bg: token("ep-default-bg", dark),
                default_fg: token("ep-default-fg", dark),
                default_border: token("ep-default-border", dark),
                air_bg: token("ep-air-bg", dark),
                air_fg: token("ep-air-fg", dark),
                air_border: token("ep-air-border", dark),
                today_bg: token("ep-today-bg", dark),
                today_fg: token("ep-today-fg", dark),
                today_border: token("ep-today-border", dark),
                watched_bg: token("ep-watched-bg", dark),
                watched_fg: token("ep-watched-fg", dark),
                watched_border: token("ep-watched-border", dark),
                queue_bg: token("ep-queue-bg", dark),
                queue_fg: token("ep-queue-fg", dark),
                queue_border: token("ep-queue-border", dark),
                drop_bg: token("ep-drop-bg", dark),
                drop_fg: token("ep-drop-fg", dark),
                drop_border: token("ep-drop-border", dark),
            },
        }
    }

    /// Theme-independent brand color for collection badges.
    pub fn status_color(&self, status: bangumi_core::models::CollectionStatusType) -> Hsla {
        use bangumi_core::models::CollectionStatusType::*;
        match status {
            Wish => self.status_wish,
            Collect => self.status_collect,
            Do => self.status_do,
            OnHold => self.status_on_hold,
            Dropped => self.status_dropped,
        }
    }
}
