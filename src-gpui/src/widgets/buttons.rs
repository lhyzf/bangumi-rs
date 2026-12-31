//! Buttons: the shared Fluent face every button in the interface is drawn
//! with (Argus `src-gpui/src/frontend/widgets.rs:864-960`, geometry
//! `:919-952`).
//!
//! Source priority (repo rule): Argus's `button_face` is the construct being
//! replicated, so the face is drawn here directly on the base `Button` with
//! Argus's exact metrics — the component `Button`'s variant machinery would
//! only be re-styled on top of. The four `Tone` recipes below are the Argus
//! table line for line; the Bangumi product faces (dark command bar, heart)
//! are `Tone::Ghost` variants that keep their own palette parameters.

use super::*;
use crate::widgets::{brighter, control_edge, unique_id};

/// The shared button faces (Argus `widgets.rs:7-12`): plain, accent, danger
/// and ghost.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Accent,
    Danger,
    Ghost,
}

/// A resolved button recipe: face, ink, stroke and the hover/active colours
/// (Argus `widgets.rs:919-952`).
#[derive(Clone, Copy)]
pub struct Face {
    pub bg: Hsla,
    pub fg: Hsla,
    pub border: Hsla,
    pub hover_bg: Hsla,
    pub hover_fg: Hsla,
    pub active_bg: Hsla,
    pub active_fg: Hsla,
    /// `Tone::Plain` carries the stronger bottom edge (`widgets.rs:952`).
    pub control_edge: bool,
}

impl Face {
    /// The four shared recipes (Argus `widgets.rs:919-952`). `brighter(c)` is
    /// the interface's `filter: brightness(1.08)` hover (`:941-946`); the
    /// active filled tones darken to 0.9 of their own colour (`:947-951`).
    pub fn tone(tone: Tone, p: &Palette) -> Self {
        let clear = p.background.opacity(0.);
        let (bg, fg, border) = match tone {
            Tone::Plain => (p.control_face, p.ink, p.stroke),
            Tone::Accent => (p.accent, p.on_accent, clear),
            Tone::Danger => (p.danger, p.on_danger, clear),
            Tone::Ghost => (clear, p.ink, clear),
        };
        let (hover_bg, hover_fg) = match tone {
            Tone::Plain => (p.control_hover, fg),
            Tone::Ghost => (p.hover, fg),
            Tone::Accent => (brighter(p.accent), fg),
            Tone::Danger => (brighter(p.danger), fg),
        };
        let (active_bg, active_fg) = match tone {
            Tone::Plain | Tone::Ghost => (p.press, p.muted),
            Tone::Accent => (p.accent.opacity(0.9), fg),
            Tone::Danger => (p.danger.opacity(0.9), fg),
        };
        Self {
            bg,
            fg,
            border,
            hover_bg,
            hover_fg,
            active_bg,
            active_fg,
            control_edge: tone == Tone::Plain,
        }
    }
}

/// A button being built: thin wrapper over the shared [`Face`], keeping the
/// factory shape of earlier phases (`flat_button` …).
pub struct Btn {
    label: String,
    icon: Option<Glyph>,
    tone: Tone,
    /// The Bangumi product faces that are `Tone::Ghost` variants (toolbar,
    /// command bar, heart) replace the recipe while keeping the geometry.
    face: Option<Face>,
    p: Palette,
    small: bool,
    glyph_size: Option<Pixels>,
    dimmed: bool,
    active: bool,
    /// Whether the press is swallowed (see [`Btn::swallow`]).
    swallow_press: bool,
    /// The name assistive technology announces in place of the visible
    /// label (an icon button keeps the label it replaced).
    aria: Option<String>,
    /// Disabled while keeping the resting look (Argus `ButtonExt::inert`).
    disabled: bool,
    /// The `inert_dimmed` half: the disabled button also halves its
    /// opacity (kept apart from `disabled` so a bare `inert` still draws
    /// at full strength).
    inert_opacity: bool,
}

impl Btn {
    fn new(tone: Tone, p: &Palette, label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            tone,
            face: None,
            p: *p,
            small: false,
            glyph_size: None,
            dimmed: false,
            active: false,
            swallow_press: true,
            aria: None,
            disabled: false,
            inert_opacity: false,
        }
    }

    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Disables the button while keeping its resting appearance unchanged
    /// (Argus `ButtonExt::inert`, `widgets.rs:572-577`): the reset button of
    /// a setting already at its default.
    pub fn inert(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Disables the button **at build time** — the glyph's hover motion is
    /// armed while the face is built, so a disabled command must not arm it
    /// at all (a disabled bottom action button takes no hover animation) — and halves the
    /// opacity like [`ButtonExt::inert_dimmed`].
    pub fn inert_dimmed(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self.inert_opacity = disabled;
        self
    }

    /// Name icon-only buttons for assistive technology without adding visible text.
    pub fn named(mut self, name: &str) -> Self {
        self.aria = Some(name.to_string());
        self
    }

    /// The small variant: 24 px high, 8 px padding (Argus `widgets.rs:926`).
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// A glyph at an explicit size (Argus `btn_small_glyph`, `:908-920`).
    pub fn glyph_size(mut self, size: f32) -> Self {
        self.glyph_size = Some(px(size));
        self
    }

    /// Dimmed appearance (tool buttons at rest).
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }

    /// Emphasized (the ♥ when the card has a next episode).
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Wire the click dispatch and build the button.
    pub fn dispatch_on(self, action: Action, cx: &mut Context<View>) -> gpui_kit::base::Button {
        let id = unique_id(format!("btn-{action:?}"));
        let listener = cx.listener(move |this, _, _, cx| {
            // Buttons on clickable cards must not trigger the card.
            cx.stop_propagation();
            this.dispatch(action.clone(), cx);
        });
        self.build_with(id, cx).on_click(listener)
    }

    /// Build the styled button without wiring a dispatch — the caller owns
    /// the interaction.
    pub fn build_with(
        mut self,
        id: impl Into<String>,
        cx: &gpui_kit::App,
    ) -> gpui_kit::base::Button {
        let p = self.p;
        if self.face.is_none() {
            let mut face = Face::tone(self.tone, &p);
            // The product faces ride `Tone::Ghost`: the toolbar's dimmed ink
            // (Argus `tool_face` presses to the accent) and the heart's own
            // two colours. Everything else keeps the shared recipe.
            match self.tone {
                Tone::Ghost if self.dimmed => {
                    face.fg = p.faint;
                    face.hover_fg = p.ink;
                }
                Tone::Ghost if self.active => {
                    face.fg = p.accent;
                    face.hover_fg = p.accent;
                }
                _ => {}
            }
            self.face = Some(face);
        }
        let face = self.face.unwrap_or_else(|| Face::tone(Tone::Plain, &p));
        let label = self.label.clone();
        let icon_only = self.label.is_empty() && self.icon.is_some() && self.glyph_size.is_none();
        let button = button_face(
            id,
            label,
            self.icon,
            face,
            self.small,
            icon_only,
            self.glyph_size,
            self.swallow_press,
            self.disabled,
            cx,
        )
        .disabled(self.disabled)
        .when(self.inert_opacity, |b| b.opacity(0.5));
        match self.aria {
            Some(aria) => button.accessibility_label(aria),
            None => button,
        }
    }

    /// A trigger whose press belongs to its popover: the component's anchor
    /// wrapper listens on `mouse_down` and the button must not swallow it —
    /// bubble runs the innermost listener first, so a swallowing trigger eats
    /// the very press that opens the popover and the menu never appears.
    pub fn build_popover_trigger(
        self,
        id: impl Into<String>,
        cx: &gpui_kit::App,
    ) -> gpui_kit::base::Button {
        self.swallow(false).build_with(id, cx)
    }

    /// Whether the press is swallowed (buttons over clickable cards must not
    /// let it through). Defaults to yes.
    pub fn swallow(mut self, swallow: bool) -> Self {
        self.swallow_press = swallow;
        self
    }
}

/// The Fluent button face (Argus `widgets.rs:919-957`): 32 px high (24 px
/// `small`), 1 px stroke with the stronger bottom edge, 4 px radius, 13 px
/// type. An icon-only button is a square `h × h`; otherwise `px` 12 (8 small)
/// and a 6 px gap between glyph and text. With `swallow_press` the press
/// stops here (Argus `widgets.rs:959`); a popover trigger passes it on to
/// the anchor wrapper that opens the popover.
#[allow(clippy::too_many_arguments)]
pub(crate) fn button_face(
    id: impl Into<String>,
    text: String,
    glyph: Option<Glyph>,
    face: Face,
    small: bool,
    icon_only: bool,
    glyph_size: Option<Pixels>,
    swallow_press: bool,
    disabled: bool,
    cx: &gpui_kit::App,
) -> gpui_kit::base::Button {
    let p = crate::theme::palette();
    let height = if small { px(24.) } else { px(32.) };
    let text_label = text.clone();
    let id: String = id.into();
    gpui_kit::base::Button::new(id.clone())
        .relative()
        .h(height)
        .when(icon_only, |b| b.w(height))
        .when(!icon_only, |b| b.px(px(if small { 8. } else { 12. })))
        .flex_shrink_0()
        .gap(px(6.))
        .rounded(px(4.))
        .border_1()
        .border_color(face.border)
        .bg(face.bg)
        .text_color(face.fg)
        .text_size(theme::body())
        .font_weight(theme::LABEL_WEIGHT)
        .whitespace_nowrap()
        .hover(move |s| s.bg(face.hover_bg).text_color(face.hover_fg))
        .active(move |s| s.bg(face.active_bg).text_color(face.active_fg))
        .when(face.control_edge, |b| b.child(control_edge(&p)))
        .accessibility_label(text_label)
        .when_some(glyph, |b, glyph| {
            // The glyph plays its one-shot hover motion (Argus
            // `icon_motion.rs:192-277`), sized by the caller or the slot.
            b.child(crate::widgets::moving_icon(
                &format!("btn-{id}"),
                glyph,
                glyph_size,
                cx,
            ))
        })
        .when(!text.is_empty(), |b| b.child(text))
        // The pointer coming onto the button — anywhere on it, not just on
        // its glyph — sets the glyph moving: the control's `icon_probe`
        // cover (Argus `icon_motion.rs:277-305`). A
        // disabled button arms no probe — its hover plays no motion and it
        // keeps its resting look (a disabled button takes no hover animation).
        .when_some(glyph, |b, glyph| {
            b.when(!disabled, |b| {
                b.child(crate::widgets::icon_probe(
                    &format!("btn-{id}"),
                    glyph.icon,
                    cx,
                ))
            })
        })
        // Buttons swallow the press: cards underneath must not take it (Argus
        // `widgets.rs:959`). A popover trigger keeps it: bubble runs the
        // innermost listener first, and the wrapper that owns the popover
        // listens on `mouse_down`.
        .when(swallow_press, |b| {
            b.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        })
}

/// Disabled buttons keep their resting look; `inert_dimmed` also halves their
/// opacity (Argus `widgets.rs:572-587`).
pub trait ButtonExt {
    fn inert(self, disabled: bool) -> Self;
    fn inert_dimmed(self, disabled: bool) -> Self;
}

impl ButtonExt for gpui_kit::base::Button {
    fn inert(self, disabled: bool) -> Self {
        self.disabled(disabled)
    }

    fn inert_dimmed(self, disabled: bool) -> Self {
        self.disabled(disabled).when(disabled, |b| b.opacity(0.5))
    }
}

// ---------------------------------------------------------------------------
// Buttons (free functions over the shared face)
// ---------------------------------------------------------------------------

/// Flat dialog button using Argus Tone::Plain.
pub fn flat_button(p: &Palette, label: impl Into<String>) -> Btn {
    Btn::new(Tone::Plain, p, label)
}

/// Brand button (登录 / 保存): Argus `Tone::Accent`.
pub fn pink_button(p: &Palette, label: impl Into<String>) -> Btn {
    Btn::new(Tone::Accent, p, label)
}

/// Destructive button (删除 / 危险确认): Argus `Tone::Danger`
/// (`dialogs.rs:587-590`).
pub fn danger_button(p: &Palette, label: impl Into<String>) -> Btn {
    Btn::new(Tone::Danger, p, label)
}

/// Secondary action button (搜索 / 清除缓存 …): Argus's `Tone::Plain`, which
/// is what the interface's ordinary action buttons are drawn with (Argus
/// `pages/settings/*.rs` runs 24 `Tone::Plain` to 2 `Tone::Ghost`). The name
/// predates the tone convergence and is kept for the call sites.
pub fn ghost_button(p: &Palette, label: impl Into<String>) -> Btn {
    Btn::new(Tone::Plain, p, label)
}

/// Text-only button on a transparent face (about links): Argus `Tone::Ghost`
/// (`pages/about.rs:535-538`).
pub fn text_button(p: &Palette, label: impl Into<String>) -> Btn {
    Btn::new(Tone::Ghost, p, label)
}

/// Icon-only toolbar button (Argus `tool_face`, `layout.rs:793-827`).
pub fn icon_button(p: &Palette, icon: IconName, dimmed: bool) -> Btn {
    Btn::new(Tone::Plain, p, "").icon(icon).dimmed(dimmed)
}

/// Square icon action using Argus Tone::Ghost for a transparent input suffix.
pub fn ghost_icon_button(p: &Palette, icon: IconName) -> Btn {
    Btn::new(Tone::Ghost, p, "").icon(icon)
}

/// Icon + label button on the dark command bar (Bangumi product face: a
/// `Tone::Ghost` variant keeping its `on_accent` ink and hairline).
pub fn command_button(p: &Palette, icon: impl Into<Glyph>, label: &str) -> Btn {
    let mut btn = Btn::new(Tone::Ghost, p, label).icon(icon);
    let clear = p.background.opacity(0.);
    btn.face = Some(Face {
        bg: clear,
        fg: p.on_accent,
        border: p.on_accent.opacity(0.2),
        hover_bg: p.on_accent.opacity(0.133),
        hover_fg: p.on_accent,
        active_bg: p.on_accent.opacity(0.2),
        active_fg: p.on_accent,
        control_edge: false,
    });
    btn
}

/// Keep the collection star's broadcast color on hover and press.
pub fn heart_button(p: &Palette, active: bool) -> Btn {
    let tint = if active { p.accent } else { p.ep_gray };
    let mut btn = Btn::new(Tone::Ghost, p, "")
        .icon(Glyph::filled(EP_FAVORITE_FILLED))
        .named("♥");
    btn.face = Some(Face {
        bg: p.background.opacity(0.),
        fg: tint,
        border: p.background.opacity(0.),
        hover_bg: p.hover,
        hover_fg: tint,
        active_bg: p.press,
        active_fg: tint,
        control_edge: false,
    });
    btn
}

/// Small button (24 px high): Argus `btn_small` (`widgets.rs:877-885`).
pub fn btn_small(p: &Palette, label: impl Into<String>) -> Btn {
    Btn::new(Tone::Plain, p, label).small()
}

/// A small button with a `size` px glyph. Without text it keeps the 8 px
/// horizontal padding of a small button rather than shrinking to a square
/// icon button (Argus `btn_small_glyph`, `widgets.rs:908-920`).
pub fn btn_small_glyph(p: &Palette, icon: IconName, size: f32) -> Btn {
    Btn::new(Tone::Ghost, p, "")
        .small()
        .icon(icon)
        .glyph_size(size)
}
