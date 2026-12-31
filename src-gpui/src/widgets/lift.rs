//! Lift: the hover/press pose of a card (Argus `src-gpui/src/frontend/
//! widgets.rs:176-193`, parameters from `pages/about.rs:13-59, 676-696`).
//!
//! A lifted card rises 2 px on hover (whole device pixels, so text stays
//! crisp), folds back while pressed, grows a highlight line from 32 to 96 px
//! along its top edge, and sends its arrow 2 px out and up while the arrow
//! tints away from `muted`. The pose is a paint transform only — layout and
//! hit testing stay where the card rests (the `paint_transform` rule in
//! `frontend/shift.rs`). Reduced motion draws the resting pose.
//!
//! Why hand-rolled: no component carries this five-part pose; replaceable
//! once one does. The pointer state is a frame-local map, the same reporting
//! style as the toast's hover clock.

use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// Hover takes this long to settle (Argus `pages/about.rs:13`).
const HOVER_MS: u64 = 167;
/// A press folds the card this long (`about.rs:14`).
const PRESS_MS: u64 = 100;
/// The card rises this far (`about.rs:36-37`), rounded to whole device
/// pixels (`:677`).
const RISE: f32 = 2.;
/// The highlight line grows from 32 to 96 px (`about.rs:17-18, 55-57`).
const LINE_REST: f32 = 32.;
const LINE_LIT: f32 = 96.;
/// The arrow travels (2, −2) px (`about.rs:58-68`).
const ARROW_DX: f32 = 2.;
const ARROW_DY: f32 = -2.;

thread_local! {
    /// Pointer state per card: (hovered, pressed).
    static POSE: RefCell<HashMap<String, (bool, bool)>> = RefCell::new(HashMap::new());
}

/// The sampled pose of one card at this frame.
#[derive(Clone, Copy)]
pub struct Lift {
    /// 0..1 hover progress (167 ms `ease_out`).
    pub hover: f32,
    /// 0..1 press progress (100 ms `ease_out`); the card settles back by
    /// `1 - press` (`about.rs:43-48`).
    pub press: f32,
}

impl Lift {
    /// The arrow's (dx, dy) at this pose and its tint mix (0 = muted, 1 =
    /// lit) (`about.rs:58-68`).
    pub fn arrow(self) -> (f32, f32, f32) {
        (ARROW_DX * self.hover, ARROW_DY * self.hover, self.hover)
    }

    /// The highlight line's width at this pose (32 → 96 px).
    pub fn line_width(self) -> f32 {
        LINE_REST + (LINE_LIT - LINE_REST) * self.hover
    }
}

/// A lifted card around `content`: the rise, the lit face, the growing top
/// line, and the pointer state that drives them (Argus `widgets.rs:176-193`).
/// `id` keys its two motion channels and its pointer state.
pub fn lift(
    id: &str,
    content: Div,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<View>,
) -> Stateful<Div> {
    let face = p.hover;
    let accent = p.accent;
    lift_with(id, window, cx, move |pose| {
        content
            // The lit face fades in with the hover (`about.rs:50-53`).
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .bg(face)
                    .opacity(pose.hover),
            )
            // The highlight line grows from 32 to 96 px along the top edge
            // (`about.rs:55-57`).
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h(px(2.))
                    .w(px(pose.line_width()))
                    .bg(accent)
                    .opacity(pose.hover),
            )
    })
}

/// The lifted card with its parts drawn by `build` from the sampled pose:
/// the pose parts' geometry belongs to the card — Argus keeps it in
/// `pages/about.rs::project_link`, where the face covers the border and the
/// line sits at the card's inset in its own colour. The rise and the
/// pointer state are shared (Argus `widgets.rs:176-193`).
pub fn lift_with(
    id: &str,
    window: &mut Window,
    cx: &mut Context<View>,
    build: impl FnOnce(Lift) -> Div,
) -> Stateful<Div> {
    let key = id.to_owned();
    let (hovered, pressed) =
        POSE.with(|pose| pose.borrow().get(&key).copied().unwrap_or((false, false)));
    let reduce = cx.reduce_motion();
    // Each card needs independent transition keys.
    let hover = gpui_kit::base::motion::transition(
        format!("lift-hover-{key}"),
        if hovered { 1f32 } else { 0. },
        theme::fluent(HOVER_MS, theme::ease_out),
        window,
        cx,
    );
    let press = gpui_kit::base::motion::transition(
        format!("lift-press-{key}"),
        if pressed { 1f32 } else { 0. },
        theme::fluent(PRESS_MS, theme::ease_out),
        window,
        cx,
    );
    let (hover, press) = if reduce { (0., 0.) } else { (hover, press) };
    // The rise is 2 px of hover, folded back while pressed (`:43-48`).
    let rise = (RISE * hover * (1. - press)).round();
    let content = build(Lift { hover, press }).id(format!("lift-{key}"));
    let key_hover = key.clone();
    let set_hover = cx.listener(move |_, hovered: &bool, _, cx| {
        POSE.with(|pose| {
            pose.borrow_mut()
                .entry(key_hover.clone())
                .or_insert((false, false))
                .0 = *hovered;
        });
        cx.notify();
    });
    let key_down = key.clone();
    let down = cx.listener(move |_, _, _, cx| {
        POSE.with(|pose| {
            pose.borrow_mut()
                .entry(key_down.clone())
                .or_insert((false, false))
                .1 = true;
        });
        cx.notify();
    });
    let key_up = key.clone();
    let up = cx.listener(move |_, _, _, cx| {
        POSE.with(|pose| {
            pose.borrow_mut()
                .entry(key_up.clone())
                .or_insert((false, false))
                .1 = false;
        });
        cx.notify();
    });
    content
        .relative()
        .when(rise != 0., |card| {
            card.paint_transform(gpui_kit::LiveTransformValue {
                offset: point(px(0.), px(-rise)),
                ..gpui_kit::LiveTransformValue::default()
            })
        })
        .on_hover(set_hover)
        .on_mouse_down(MouseButton::Left, down)
        .on_mouse_up(MouseButton::Left, up)
}

/// A card's exit arrow in its lift pose: the muted arrow fades out and the
/// lit one (the link's colour) fades in, both leaning 2 px out and up
/// (`about.rs:55-68`; the pair crossfades to the single-arrow tint mix of
/// [`Lift::arrow`]). The arrow is 14 px (`about.rs:496`), drawn in a slot
/// the caller sizes around the pair.
pub fn lift_arrow(lift: Lift, rest: Hsla, lit: Hsla, icon: IconName) -> Div {
    let (dx, dy, mix) = lift.arrow();
    let posed = |color: Hsla, opacity: f32| {
        div()
            .absolute()
            .inset_0()
            .left(px(dx))
            .top(px(dy))
            .text_color(color)
            .opacity(opacity)
            .child(gpui_kit::component::Icon::new(icon).size(px(14.)))
    };
    div()
        .relative()
        .child(posed(rest, 1. - mix))
        .child(posed(lit, mix))
}

/// List timing from Argus `flip.rs`, `cpu_motion.rs` and `section_rail.rs`.
/// Progress calculations live in `bangumi_view_logic::flip`.
pub mod choreography {
    pub use bangumi_view_logic::flip::{
        ENTER_MS, ENTER_STAGGER_MS, FOLD_CLOSE_MS, FOLD_OPEN_MS, FOLD_SLIDE, FOLD_STAGGER_CAP_MS,
        FOLD_STAGGER_MS, GLIDE_MS, LEAVE_MS, MOVE_MS, VIEW_IN_MS, VIEW_IN_SCALE, VIEW_OUT_MS,
        stagger,
    };
}
