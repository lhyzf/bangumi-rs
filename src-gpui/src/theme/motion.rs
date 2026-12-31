//! Adapt `bangumi_view_logic::motion` curves and product theme tokens to
//! GPUI transitions (Argus `frontend/theme.rs:700-781`).

use super::design::{design, warn_once};
use bangumi_view_logic::motion as math;
use gpui_kit::base::animation::cubic_bezier;
use gpui_kit::base::motion::Transition;
use gpui_kit::{App, Hsla, Rgba};

/// The interface's slower motion, `t-slow` (250 ms) on the Fluent move curve;
/// still under reduced motion (Argus `theme.rs:700-708` hardcodes the same
/// 250 ms; bangumi reads the token, value identical).
pub fn transition_slow(cx: &App) -> Transition {
    Transition::new(if cx.reduce_motion() {
        std::time::Duration::ZERO
    } else {
        motion_duration_of("t-slow")
    })
    .ease(cubic_bezier(0.33, 0., 0.1, 1.))
}

/// The wheel glide follows the interface-motion switch (Argus
/// `apply_motion`, `src-gpui/src/frontend/charts.rs:2070-2079`): under
/// reduced motion the wheel, page keys and track clicks land in the next
/// frame instead of following the spring
/// (`smooth_scroll::WheelCurve::Immediate`), as Argus couples it
/// (issue [#582](https://github.com/Ray-lea/Argus/issues/582)). Call after
/// every change of `cx.set_reduce_motion`: a glide keeps the curve it
/// started with, and only later glides take the new one.
pub fn apply_scroll_curve(cx: &App) {
    use gpui_kit::gpui::smooth_scroll::{self, WheelCurve};
    smooth_scroll::set_curve(if cx.reduce_motion() {
        WheelCurve::Immediate
    } else {
        WheelCurve::Spring
    });
}

/// The standard transition on the theme's medium duration (Argus
/// `theme.rs:709-711`).
pub fn transition() -> Transition {
    Transition::new(motion_duration())
}

/// A CSS cubic-bezier timing function sampled at `t` (Argus `theme.rs:712-730`).
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    math::bezier(x1, y1, x2, y2, t)
}

/// `from` moved toward `to` by `t`, the way CSS animates and `color-mix`es
/// colours: premultiplied sRGB, alpha included. (`Hsla::blend` keeps the
/// first colour's alpha, so it cannot bring a translucent stroke to the
/// accent; Argus `theme.rs:731-749`.)
pub fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(from), Rgba::from(to));
    let mixed = math::mix_rgba([a.r, a.g, a.b, a.a], [b.r, b.g, b.b, b.a], t);
    Rgba {
        r: mixed[0],
        g: mixed[1],
        b: mixed[2],
        a: mixed[3],
    }
    .into()
}

/// Fluent's decelerating entrance curve (Argus `theme.rs:750-753`).
pub fn ease_out(t: f32) -> f32 {
    math::ease_out(t)
}

/// The page's entrance, which slides in without fading: an ease-out cubic.
/// Fluent's entrance curve leaves the move to a fade and front-loads it: a
/// page drawn in place at once jumped most of the way in its first frames,
/// then crept the last pixels (Argus `theme.rs:754-760`).
pub fn ease_enter(t: f32) -> f32 {
    math::ease_enter(t)
}

/// Fluent's accelerating exit curve (Argus `theme.rs:761-764`).
pub fn ease_in(t: f32) -> f32 {
    math::ease_in(t)
}

/// Fluent's curve for things moving between two places (Argus `theme.rs:765-768`).
pub fn ease_move(t: f32) -> f32 {
    math::ease_move(t)
}

/// WinUI's `ControlFastOutSlowInKeySpline` (0, 0, 0, 1): the dialog
/// presence scale, settling exactly on 1 (Argus `dialogs/presence.rs:27-35`).
pub fn settle(t: f32) -> f32 {
    math::settle(t)
}

/// A transition of `ms` milliseconds on one of the curves above (Argus
/// `theme.rs:769-772`).
pub fn fluent(ms: u64, curve: fn(f32) -> f32) -> Transition {
    Transition::new(std::time::Duration::from_millis(ms)).ease(curve)
}

/// The medium motion duration from the light block's `t-med` (Argus
/// `theme.rs:773-781`; motion tokens live in `light` only and are read from
/// there, quirk included).
pub fn motion_duration() -> std::time::Duration {
    motion_duration_of("t-med")
}

/// Read a duration in milliseconds (Argus `pages/details.rs:2005-2040`).
/// Invalid values fall back to 167 ms.
pub fn motion_duration_of(key: &str) -> std::time::Duration {
    let milliseconds = design()["light"][key]
        .as_str()
        .and_then(|value| value.trim_end_matches("ms").parse::<u64>().ok())
        .unwrap_or_else(|| {
            warn_once(key, "missing motion duration");
            167
        });
    std::time::Duration::from_millis(milliseconds)
}

/// Parse `ease-out`, falling back to its literal cubic Bezier curve.
pub fn ease_out_curve() -> impl Fn(f32) -> f32 {
    let (x1, y1, x2, y2) = design()["light"]["ease-out"]
        .as_str()
        .and_then(math::parse_cubic_bezier)
        .unwrap_or_else(|| {
            warn_once("ease-out", "malformed motion curve");
            (0.1, 0.9, 0.2, 1.)
        });
    move |t| math::bezier(x1, y1, x2, y2, t)
}
