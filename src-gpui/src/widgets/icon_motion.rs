//! One-shot glyph transforms adapted from Argus `frontend/icon_motion.rs`.
//! Each motion ends on the original pixel grid. Reduced motion skips it.
//! Replace this custom implementation when Kit supports per-glyph transforms
//! with distinct hover and swap triggers.

use super::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::time::Instant;

/// The resting glyph size of a control's icon slot (16 px is the shared
/// control glyph).
const GLYPH: f32 = 16.;

/// What an icon does when its control is pointed at (Argus
/// `icon_motion.rs:17-34`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    /// Turns from this many degrees back to its place.
    Spin(f32),
    /// Swings this many degrees and back.
    Swing(f32),
    /// Moves this far (px) and back.
    Nudge(f32, f32),
    /// Peak fractional growth above the resting size.
    Pop(f32),
    /// Closes and opens, as an eye.
    Blink,
    /// Enter on glyph replacement, independently of hover.
    #[allow(dead_code)]
    Enter,
}

impl Motion {
    /// How long this motion plays (Argus `icon_motion.rs:93-103`): spin
    /// 620 ms from 180° or more and 420 ms below, swing 460, nudge 420, pop
    /// 320, blink 240, enter 260.
    fn duration(self) -> f32 {
        match self {
            Self::Spin(degrees) if degrees.abs() >= 180. => 0.62,
            Self::Spin(_) => 0.42,
            Self::Swing(_) => 0.46,
            Self::Nudge(_, _) => 0.42,
            Self::Pop(_) => 0.32,
            Self::Blink => 0.24,
            Self::Enter => 0.26,
        }
    }

    /// Select motion by glyph semantics (Argus `icon_motion.rs:54-91`).
    fn of(icon: IconName) -> Self {
        match icon {
            // The gear has six teeth: a sixth of a turn brings it onto itself.
            IconName::Settings | IconName::Settings2 => Self::Spin(-60.),
            IconName::RefreshCcw | IconName::RefreshCw | IconName::RotateCw => Self::Spin(-360.),
            IconName::Undo | IconName::Undo2 | IconName::Redo | IconName::Redo2 => Self::Swing(12.),
            IconName::ChevronDown
            | IconName::ChevronUp
            | IconName::ChevronLeft
            | IconName::ChevronRight
            | IconName::ArrowDown
            | IconName::ArrowUp
            | IconName::ArrowLeft
            | IconName::ArrowRight => Self::Nudge(0., 2.),
            IconName::Eye | IconName::EyeOff => Self::Blink,
            // The pin swings as it goes in (Argus `icon_motion.rs:67`,
            // `PinIcon`/`PinFilledIcon`/`UnpinIcon`).
            IconName::Pin => Self::Swing(-18.),
            // Use Argus's amplitude on the overflow and cover controls.
            IconName::Ellipsis | IconName::Square | IconName::RectangleVertical => Self::Pop(0.14),
            _ => Self::Pop(0.22),
        }
    }
}

/// Out quickly and back at leisure: 0 at both ends, 1 a fifth of the way in
/// (Argus `icon_motion.rs:50-52`).
fn there_and_back(t: f32) -> f32 {
    (PI * theme::ease_enter(t)).sin()
}

thread_local! {
    /// When each icon's motion started (one-shot per hover).
    static PLAYING: RefCell<HashMap<String, Instant>> = RefCell::new(HashMap::new());
}

/// Consume the redraw flag. Only active motions set it again.
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether an icon motion needs another frame. Clears the flag: the next
/// frame sets it again if one is still playing.
pub(crate) fn icon_motion_busy() -> bool {
    BUSY.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// The key one control's glyph plays under.
fn motion_key(id: &str, icon: IconName) -> String {
    format!("{id}:{icon:?}")
}

/// A control's glyph with its one-shot hover motion (Argus
/// `src-gpui/src/frontend/icon_motion.rs:192-277` `moving_icon`): `id` keys
/// the icon of that control, so the same glyph on two controls moves twice.
/// The motion starts where the pointer comes onto the *control* — the
/// [`icon_probe`] cover it lays over itself — not onto the glyph (user
/// The detail/action buttons must animate on the button).
pub(crate) fn moving_icon(
    id: &str,
    icon: impl Into<Glyph>,
    size: Option<Pixels>,
    cx: &gpui_kit::App,
) -> AnyElement {
    let glyph: Glyph = icon.into();
    let key = motion_key(id, glyph.icon);
    let motion = Motion::of(glyph.icon);
    let reduce = cx.reduce_motion();
    let started = PLAYING.with(|playing| playing.borrow().get(&key).copied());
    let pose = match (reduce, started) {
        // Reduced motion draws the resting glyph (Argus `:13-15`).
        (true, _) | (false, None) => None,
        (false, Some(at)) => {
            let t = at.elapsed().as_secs_f32() / motion.duration();
            if t < 1. {
                BUSY.store(true, std::sync::atomic::Ordering::Relaxed);
                Some(sample(motion, t))
            } else {
                // The motion has played out: drop its clock.
                PLAYING.with(|playing| playing.borrow_mut().remove(&key));
                None
            }
        }
    };
    let icon_el = gpui_kit::component::Icon::new(glyph).size(size.unwrap_or(px(GLYPH)));
    let body = match pose {
        None => div().child(icon_el),
        Some((scale, turn, shift, alpha)) => div()
            .relative()
            .opacity(alpha)
            .when(scale != (1., 1.) || shift != (0., 0.), |d| {
                d.paint_transform(gpui_kit::LiveTransformValue {
                    offset: point(px(shift.0), px(shift.1)),
                    scale_x: scale.0,
                    scale_y: scale.1,
                    ..gpui_kit::LiveTransformValue::default()
                })
            })
            .child(if turn != 0. {
                gpui_kit::component::Icon::new(glyph)
                    .size(size.unwrap_or(px(GLYPH)))
                    .rotate(gpui_kit::Radians(turn))
            } else {
                icon_el
            }),
    };
    body.id(super::unique_id(format!("icon-{key}")))
        .into_any_element()
}

/// The cover a control lays over itself to set its glyph moving (Argus
/// `icon_motion.rs:277-305` `icon_probe`; the control must be `relative`).
/// The pointer coming onto the control — anywhere on it, not just its
/// glyph — starts the motion once; its hover style shows nothing and is
/// only here so the frame redraws on the way in. Pair it with
/// [`moving_icon`] under the same `id`.
pub(crate) fn icon_probe(id: &str, icon: IconName, cx: &gpui_kit::App) -> AnyElement {
    let key = motion_key(id, icon);
    let reduce = cx.reduce_motion();
    let probe_key = key.clone();
    let probe = move |hovered: &bool, window: &mut Window, _: &mut gpui_kit::App| {
        if *hovered && !reduce {
            PLAYING.with(|playing| {
                // A motion that is still playing is not restarted.
                let mut playing = playing.borrow_mut();
                let done = playing
                    .get(&probe_key)
                    .is_some_and(|at| at.elapsed().as_secs_f32() >= Motion::of(icon).duration());
                if done || !playing.contains_key(&probe_key) {
                    playing.insert(probe_key.clone(), Instant::now());
                }
            });
            window.refresh();
        }
    };
    div()
        .id(super::unique_id(format!("icon-probe-{key}")))
        .absolute()
        .inset_0()
        .on_hover(probe)
        .into_any_element()
}

/// One moment of a motion: (scale x, scale y), turn in radians, shift px and
/// alpha (Argus `icon_motion.rs:36-47` `Pose`).
fn sample(motion: Motion, t: f32) -> ((f32, f32), f32, (f32, f32), f32) {
    match motion {
        Motion::Spin(degrees) => {
            // A turn from `degrees` back to its place, on Fluent's move curve.
            let turn = (PI / 180.) * degrees * (1. - theme::ease_move(t));
            ((1., 1.), turn, (0., 0.), 1.)
        }
        Motion::Swing(degrees) => {
            let turn = (PI / 180.) * degrees * there_and_back(t);
            ((1., 1.), turn, (0., 0.), 1.)
        }
        Motion::Nudge(dx, dy) => {
            let k = there_and_back(t);
            ((1., 1.), 0., (dx * k, dy * k), 1.)
        }
        Motion::Pop(growth) => {
            let k = 1. + growth * there_and_back(t);
            ((k, k), 0., (0., 0.), 1.)
        }
        Motion::Blink => {
            // `scale_y = 1 − 0.82 · sin(πt)` (Argus `icon_motion.rs:143-146`).
            ((1., 1. - 0.82 * (PI * t).sin()), 0., (0., 0.), 1.)
        }
        Motion::Enter => {
            // Comes in from small on the overshoot curve, fading (Argus
            // `icon_motion.rs:148-155`).
            let scale = theme::bezier(0.34, 1.56, 0.64, 1., t);
            ((scale, scale), 0., (0., 0.), theme::ease_out(t))
        }
    }
}
