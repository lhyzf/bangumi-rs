//! Pure motion mathematics: the Fluent curve family and the dialog presence
//! sampling (Argus `src-gpui/src/frontend/theme.rs:712-768` and
//! `src-gpui/src/frontend/dialogs/presence.rs:1-67`).
//!
//! Everything here is renderer-independent `f32`/`Duration` math so the
//! numbers stay unit-testable; the GPUI theme layer wraps these in `Transition`
//! and colour types (`src-gpui/src/theme/motion.rs` delegates to this module).

use std::time::Duration;

/// A CSS cubic-bezier timing function sampled at `t` (Argus `theme.rs:712-730`).
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let curve = |a: f32, b: f32, s: f32| {
        let u = 1. - s;
        3. * u * u * s * a + 3. * u * s * s * b + s * s * s
    };
    // Solve x(s) = t by bisection; the curves used here are monotonic in x.
    let (mut low, mut high) = (0f32, 1f32);
    for _ in 0..24 {
        let mid = (low + high) / 2.;
        if curve(x1, x2, mid) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve(y1, y2, (low + high) / 2.)
}

/// Colour channels moved toward `to` by `t` the way CSS animates and
/// `color-mix`es colours: premultiplied sRGB, alpha included (Argus
/// `theme.rs:731-749`; the GPUI layer converts `Hsla` to these channels).
pub fn mix_rgba(from: [f32; 4], to: [f32; 4], t: f32) -> [f32; 4] {
    let t = t.clamp(0., 1.);
    let alpha = from[3] + (to[3] - from[3]) * t;
    if alpha <= 0. {
        return [0., 0., 0., 0.];
    }
    let channel = |x: f32, y: f32| (x * from[3] + (y * to[3] - x * from[3]) * t) / alpha;
    [
        channel(from[0], to[0]),
        channel(from[1], to[1]),
        channel(from[2], to[2]),
        alpha,
    ]
}

/// Fluent's decelerating entrance curve (Argus `theme.rs:750-753`).
pub fn ease_out(t: f32) -> f32 {
    bezier(0.1, 0.9, 0.2, 1., t)
}

/// The page's entrance curve: an ease-out cubic front-loading the move,
/// because a page drawn in place at once jumped most of the way in its first
/// frames (Argus `theme.rs:754-760`).
pub fn ease_enter(t: f32) -> f32 {
    bezier(0.33, 1., 0.68, 1., t)
}

/// Fluent's accelerating exit curve (Argus `theme.rs:761-764`).
pub fn ease_in(t: f32) -> f32 {
    bezier(0.7, 0., 1., 0.5, t)
}

/// Fluent's curve for things moving between two places (Argus `theme.rs:765-768`).
pub fn ease_move(t: f32) -> f32 {
    bezier(0.33, 0., 0.1, 1., t)
}

/// WinUI's `ControlFastOutSlowInKeySpline` (0, 0, 0, 1): most of the change at
/// the start, settling exactly on 1 (Argus `dialogs/presence.rs:27-35`).
pub fn settle(t: f32) -> f32 {
    if t >= 1. {
        1.
    } else {
        bezier(0., 0., 0., 1., t)
    }
}

/// Parses a CSS `cubic-bezier(x1, y1, x2, y2)` timing function (Argus
/// `pages/details.rs:2009-2023`, the `ease-out` token's shape).
pub fn parse_cubic_bezier(value: &str) -> Option<(f32, f32, f32, f32)> {
    let inner = value
        .trim()
        .strip_prefix("cubic-bezier(")?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(str::trim);
    let mut out = [0f32; 4];
    for slot in &mut out {
        *slot = parts.next()?.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some((out[0], out[1], out[2], out[3]))
}

/// The size the dialog grows from and recedes to (Argus
/// `dialogs/presence.rs:12-16`).
const SMALL: f32 = 0.96;
const ENTER_SCALE: Duration = Duration::from_millis(250);
const ENTER_FADE: Duration = Duration::from_millis(83);
const EXIT_SCALE: Duration = Duration::from_millis(167);
const EXIT_FADE: Duration = Duration::from_millis(100);

/// A dialog surface's presence pose: the scale about its centre and the fade
/// that carry it in and out (Argus `dialogs/presence.rs:20-38`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DialogPose {
    pub scale: f32,
    pub opacity: f32,
    /// Fully in and not leaving: the surface needs no transform.
    pub settled: bool,
    /// Faded out: the dialog can close.
    pub gone: bool,
}

fn fraction(elapsed: Duration, length: Duration) -> f32 {
    (elapsed.as_secs_f32() / length.as_secs_f32()).clamp(0., 1.)
}

/// The surface `entered` after its first visible frame and, while it leaves,
/// `left` after it began to. A dialog closed while still coming in recedes
/// from where its entrance had got to (Argus `dialogs/presence.rs:41-67`).
pub fn dialog_pose(entered: Duration, left: Option<Duration>) -> DialogPose {
    let entered = entered.saturating_sub(left.unwrap_or_default());
    let mut scale = 1. - (1. - SMALL) * (1. - settle(fraction(entered, ENTER_SCALE)));
    let mut opacity = fraction(entered, ENTER_FADE);
    let mut settled = entered >= ENTER_SCALE;
    let mut gone = false;
    if let Some(left) = left {
        scale -= (scale - SMALL) * settle(fraction(left, EXIT_SCALE));
        opacity *= 1. - fraction(left, EXIT_FADE);
        settled = false;
        gone = left >= EXIT_FADE;
    }
    DialogPose {
        scale,
        opacity,
        settled,
        gone,
    }
}

/// The element-state key a toast animates under: its identity, never its age.
///
/// An early version keyed the entrance by `born.elapsed() / 200ms`, which
/// rebuilt the animation state every 200 ms and replayed the entrance at
/// ~5 Hz (the "toast breathing" bug). The key must stay constant while the
/// toast lives; `age` is accepted only to document that it must not enter the
/// key.
pub fn toast_anim_key(id: u64, _age: Duration) -> u64 {
    id
}

/// Space reserved for the back button and its gap to the page title.
pub const BACK_SLOT_WIDTH: f32 = 40.;

/// One frame of the back-arrow slot's show/hide morph: the reserved width
/// in px and the glyph's opacity. The width runs on the eased clock and the
/// fade on the linear twin of the same duration — the tab name↔icon width
/// morph's pair (Argus `layout.rs:274-300`, widths on `transition_slow`,
/// fades on its linear twin). Both clamp so a stalled sample can never draw
/// the slot outside its 0..=40 px range or an over-opaque glyph.
pub fn back_slot_frame(width_progress: f32, fade_progress: f32) -> (f32, f32) {
    (
        BACK_SLOT_WIDTH * width_progress.clamp(0., 1.),
        fade_progress.clamp(0., 1.),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        back_slot_frame, dialog_pose, ease_enter, parse_cubic_bezier, settle, toast_anim_key,
    };
    use std::time::Duration;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    // The four presence cases translated from Argus `dialogs/presence.rs:105-116`.
    #[test]
    fn entrance_grows_in_and_settles_untransformed() {
        let first = dialog_pose(ms(0), None);
        assert!((first.scale - 0.96).abs() < 1e-6 && first.opacity == 0.);
        let faded_in = dialog_pose(ms(83), None);
        assert_eq!(faded_in.opacity, 1.);
        assert!(faded_in.scale > 0.98 && faded_in.scale < 1. && !faded_in.settled);
        let rest = dialog_pose(ms(250), None);
        assert!(rest.settled);
        assert_eq!(rest.scale, 1.);
        assert_eq!(rest.opacity, 1.);
    }

    #[test]
    fn exit_recedes_and_fades_out() {
        let start = dialog_pose(ms(1000), Some(ms(0)));
        assert_eq!(start.scale, 1.);
        assert_eq!(start.opacity, 1.);
        assert!(!start.settled && !start.gone);
        let half = dialog_pose(ms(1050), Some(ms(50)));
        assert!((half.opacity - 0.5).abs() < 1e-6);
        assert!(half.scale < 0.98 && half.scale > 0.96);
        let end = dialog_pose(ms(1100), Some(ms(100)));
        assert!(end.gone && end.opacity == 0.);
    }

    #[test]
    fn never_grows_past_its_size() {
        for entered in (0..400).step_by(7) {
            for left in [None, Some(0), Some(40), Some(90), Some(200)] {
                let pose = dialog_pose(ms(entered), left.map(ms));
                assert!(pose.scale <= 1. && pose.scale >= 0.96 - 1e-6);
                assert!((0. ..=1.).contains(&pose.opacity));
            }
        }
    }

    #[test]
    fn closing_during_the_entrance_starts_from_where_it_was() {
        for close in [8, 40, 120] {
            let mut previous = dialog_pose(ms(close), None);
            assert_eq!(dialog_pose(ms(close), Some(ms(0))), previous);
            for left in 1..=100 {
                let next = dialog_pose(ms(close + left), Some(ms(left)));
                assert!(next.opacity <= previous.opacity && next.scale <= previous.scale);
                previous = next;
            }
        }
    }

    #[test]
    fn settle_lands_exactly_on_one() {
        assert_eq!(settle(1.), 1.);
        assert_eq!(settle(1.5), 1.);
        assert!(settle(0.).abs() < 1e-6 && settle(0.5) > 0.5);
    }

    #[test]
    fn the_toast_key_ignores_age_and_separates_toasts() {
        // The replay bug: the same toast looked like a new element every 200 ms.
        for age_ms in [0, 100, 200, 400, 2500] {
            assert_eq!(toast_anim_key(7, ms(age_ms)), 7);
        }
        assert_ne!(toast_anim_key(7, ms(0)), toast_anim_key(8, ms(0)));
    }

    #[test]
    fn the_ease_out_token_parses_as_a_cubic_bezier() {
        assert_eq!(
            parse_cubic_bezier("cubic-bezier(0.1, 0.9, 0.2, 1)"),
            Some((0.1, 0.9, 0.2, 1.))
        );
        assert_eq!(parse_cubic_bezier("cubic-bezier(0.1 0.9)"), None);
        assert_eq!(parse_cubic_bezier("linear"), None);
    }

    #[test]
    fn the_page_curve_front_loads_the_move() {
        // A page drawn at once must not jump most of the way in.
        assert!(ease_enter(0.25) > 0.5);
    }

    #[test]
    fn the_back_slot_opens_from_zero_and_closes_to_zero() {
        assert_eq!(back_slot_frame(0., 0.), (0., 0.));
        assert_eq!(back_slot_frame(1., 1.), (40., 1.));
        let (half, fade) = back_slot_frame(0.5, 0.5);
        assert!((half - 20.).abs() < 1e-6 && (fade - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_back_slot_stays_inside_its_bounds() {
        for step in 0..=20 {
            // A stalled or overshooting sample still draws only the strip.
            let t = step as f32 / 10. - 0.5;
            let (width, opacity) = back_slot_frame(t, t);
            assert!((0. ..=40.).contains(&width));
            assert!((0. ..=1.).contains(&opacity));
        }
    }
}
