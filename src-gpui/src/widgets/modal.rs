//! Modal dialog shell: the component `Dialog` owns the surface, its
//! placement and its dismissal.
//!
//! Organisation follows Argus (`src-gpui/src/frontend/dialogs/frame.rs`),
//! which drives every modal through the same component: body as ordinary
//! children, the button row through `footer`, and `on_cancel`
//! wired back into the reducer. The component places the surface in the
//! viewport itself (stacked dialogs step lower, edges keep a margin).
//!
//! Drift and presence: an early attempt of ours anchored dialogs inside a
//! transformed overlay and they drifted — any layout motion on the anchor's
//! parent chain (animated margins/offsets, wrappers with translate, scroll
//! containers) moves the anchored host frame by frame, and the surface with
//! it. The entrance/exit pose therefore rides `Styled::paint_transform`
//! only: it scales and fades the whole surface about its centre in the paint
//! pass — layout, hit testing and the anchor resolution stay untouched — and
//! it is dropped at rest so text draws on whole pixels (Argus
//! `dialogs/presence.rs:1-8`, `dialogs/frame.rs:755`). Never wrap a dialog
//! in layout motion.

use super::*;
pub use gpui_kit::component::dialog::Dialog;
use gpui_kit::gpui::OverlayFade;
use std::cell::Cell;
use std::time::{Duration, Instant};

/// The dialog's 20 px slot padding (Argus `dialogs/frame.rs`; zeroing the
/// component's padding flushes the title left of the body).
const DIALOG_PAD: f32 = 20.;

/// The width left for a dialog's body content: its border-box `width` less
/// the slot padding and the surface's 1 px stroke on each side (taffy
/// border-box sizing). Controls that must fill the body take this width.
pub fn dialog_body_width(width: f32) -> f32 {
    width - 2. * DIALOG_PAD - 2.
}

/// The width a dialog's surface actually paints at the current viewport:
/// the component caps the requested width to the viewport minus the window
/// border insets and its `spacing.lg` edge margins (gpui-component
/// `dialog.rs:704-741`). Body content that must fill the panel — the
/// collection dialog's status bar (cut off in narrow windows) — derives its
/// width from this instead of the requested one, so it shrinks with the
/// panel and never runs past its edge. The pure cap is
/// [`bangumi_view_logic::layout::clamp_dialog_width`] (tested there).
pub fn dialog_surface_width(width: f32, window: &Window, cx: &gpui_kit::App) -> f32 {
    use gpui_kit::component::ActiveTheme as _;
    let paddings = gpui_kit::component::window_paddings(window);
    let view_w = f32::from(window.viewport_size().width)
        - f32::from(paddings.left)
        - f32::from(paddings.right);
    let margin = f32::from(cx.theme().spacing_tokens().lg);
    bangumi_view_logic::layout::clamp_dialog_width(width, view_w, margin)
}

/// Keep the window-registered dialog handle so Kit can coordinate focus, Escape and
/// backdrop presses.
pub fn modal_dialog(dialog: Dialog, title: impl Into<String>, width: f32) -> Dialog {
    let p = crate::theme::palette();
    dialog
        .title(
            // Argus `dialog_title` (`frame.rs:851-859`): display face at the
            // 20 px step, the label weight.
            div()
                .font_family(theme::display_font())
                .text_size(theme::title())
                .font_weight(theme::LABEL_WEIGHT)
                .text_color(p.ink)
                // Wrap the title at the body width so long names cannot push the dialog
                // outside the viewport.
                .w(px(dialog_body_width(width)))
                .child(title.into()),
        )
        .w(px(width))
        .centered()
        .close_button(false)
        // The view supplies a single transform for both entrance and exit.
        .entrance(gpui_kit::component::dialog::DialogEntrance::None)
        // The component pads its header/title/body/footer slots alike and
        // spaces them by the padding value; zeroing it (as we did) flushes
        // the title left of the body. 20 px matches our card rhythm.
        .p(px(DIALOG_PAD))
        .gap(px(14.))
        .text_size(theme::body())
        .bg(solid(p.flyout))
        .border_color(p.stroke_strong)
        .rounded(px(8.))
        .shadow(flyout_shadow(p.dark))
}

/// The dialog footer strip: a top `Palette::stroke` hairline on
/// `Palette::layer`, 24 × 16 px padding, buttons 8 px apart and 96 px at
/// their narrowest (Argus `dialogs/frame.rs:861-887`). The margins pull it
/// out of the dialog's slot padding so it runs edge to edge and its rounded
/// bottom lands on the surface's.
pub fn dialog_footer() -> Div {
    let p = crate::theme::palette();
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .px(px(24.))
        .py(px(16.))
        .border_t_1()
        .border_color(p.stroke)
        .bg(p.layer)
        .rounded_b(px(8.))
        .mx(px(-20.))
        .mb(px(-20.))
}

/// A fade over the scrim's colour (`SCRIM_FADE`, linear).
const SCRIM_FADE: Duration = Duration::from_millis(167);

/// Fade clocks for the dim shared by all dialogs (Argus
/// `dialogs/scrim.rs:1-52`). Reversing a fade shifts the new clock so the
/// first frame has the current opacity and the same speed; nested dialogs
/// keep the underlying level.
#[derive(Default)]
pub struct ScrimState {
    /// A dialog is up: the dim holds until the panel is removed.
    panel: Cell<bool>,
    ramp: Cell<Option<OverlayFade>>,
}

impl ScrimState {
    /// A dialog came up: start (or hold) the dim. Returns whether the ramp
    /// changed (Argus `scrim.rs:24-26`).
    pub fn show(&self, now: Instant) -> bool {
        self.panel.set(true);
        self.target(now, true)
    }

    /// The last dialog is gone: fade the dim out, or drop it at once under
    /// reduced motion (Argus `scrim.rs:28-33`).
    pub fn remove_panel(&self, now: Instant, immediate: bool) {
        self.panel.set(false);
        if immediate {
            self.ramp.set(None);
        } else {
            self.target(now, false);
        }
    }

    /// Whether anything still needs drawing.
    pub fn active(&self) -> bool {
        self.panel.get() || self.ramp.get().is_some()
    }

    fn target(&self, now: Instant, showing: bool) -> bool {
        if self.ramp.get().is_some_and(|ramp| ramp.showing) == showing {
            return false;
        }
        let (level, _) = self.sample(now, true);
        self.ramp.set(Some(OverlayFade::from_level(
            now, SCRIM_FADE, showing, level,
        )));
        true
    }

    /// The fraction of the scrim's colour and whether it needs another frame
    /// (Argus `scrim.rs:44-52`).
    pub fn sample(&self, now: Instant, fade: bool) -> (f32, bool) {
        if !fade {
            return (f32::from(self.panel.get()), false);
        }
        let sampled = self.ramp.get().map_or((0., false), |fade| fade.sample(now));
        // A finished fade-out leaves nothing to draw (Argus keeps its Scrim
        // entity mounted; ours is rebuilt per frame).
        if !sampled.1 && sampled.0 <= 0. && !self.panel.get() {
            self.ramp.set(None);
        }
        sampled
    }
}
