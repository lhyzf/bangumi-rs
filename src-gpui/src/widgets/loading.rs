//! Shared loading indicators for page bodies, refresh buttons and progress cards.

use super::*;
use gpui_kit::component::{Sizable, Size as ControlSize};
use std::time::Duration;

/// The collection dialog scales during both entrance and exit. Rotating a
/// Kit SVG inside that transform shifts its pivot by an angle-dependent
/// offset. Use Argus v0.10.1's canvas spinner (frontend/widgets.rs:1213)
/// with the Kit loader's spokes until nested SVG rotation stays centred.
pub(crate) fn collection_spinner(ink: Hsla) -> impl IntoElement {
    div().size(px(40.)).flex_none().with_animation(
        unique_id("collection-loading"),
        Animation::new(Duration::from_millis(800))
            .repeat()
            .with_easing(ease_in_out),
        move |slot, turn| {
            slot.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        // Resolve the rotation in the mask's local coordinates
                        // before the dialog scales and fades the entire path.
                        let center = bounds.center();
                        let unit = bounds.size.width / 24.;
                        let mut path =
                            PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                                line_width: (unit * 2.).as_f32(),
                                line_cap: LineCap::Round,
                                ..Default::default()
                            }));
                        for i in 0..8 {
                            let angle = (turn + i as f32 / 8.) * std::f32::consts::TAU;
                            let (sin, cos) = angle.sin_cos();
                            let at = |r: f32| center + point(unit * (cos * r), unit * (sin * r));
                            path.move_to(at(6.));
                            path.line_to(at(10.));
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, ink);
                        }
                    },
                )
                .size_full(),
            )
        },
    )
}

/// The page-body loading state: spinner + hint copy, centred in the content
/// column (进度/收藏/时间表/章节/详情 … all share it).
pub fn loading_hint(p: &Palette, text: impl Into<String>) -> Div {
    let _ = p;
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .py(px(64.))
        .text_color(p.muted)
        .child(Spinner::new())
        .child(text.into())
}

/// Empty-state hint.
pub fn empty_hint(p: &Palette, text: impl Into<String>) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .py(px(64.))
        .text_size(theme::body())
        .text_color(p.faint)
        .child(text.into())
}

/// The busy spinner of a tool face: 16 px, the glyph size of the 32 px
/// toolbar button it takes over while the control is busy.
pub fn busy_spinner() -> Spinner {
    Spinner::new().with_size(ControlSize::Size(px(16.)))
}

/// Replace a pending mark action with a spinner in the same slot. Narrow cards use 15 px.
pub fn card_spinner(narrow: bool) -> Spinner {
    Spinner::new().with_size(ControlSize::Size(px(if narrow { 15. } else { 20. })))
}
