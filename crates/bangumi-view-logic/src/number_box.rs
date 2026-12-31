//! Number-box text semantics: what typed text commits as, what one step of
//! the spin button does (Argus `frontend/appearance.rs` `Setting::parse` /
//! `Setting::spin`, the Chromium number-input rules its doc cites), and the
//! spin button's repeat timing and arrow slot geometry (Argus
//! `pages/settings/language.rs:241-321`). Pure, so the settings rows and the
//! reducer share one tested behaviour.

use std::ops::RangeInclusive;
use std::time::Duration;

/// When a held spin button steps again after the press, and then how often:
/// Blink's autoscroll timer (Argus `scrollbar.rs:15-16`, "which a held spin
/// button uses too").
pub const REPEAT_DELAY_MS: u64 = 250;
pub const REPEAT_INTERVAL_MS: u64 = 50;

/// The size of one arrow of the spin button: 15 × 9 in the middle of its
/// half (Argus `language.rs:273-280`).
pub const ARROW_W: f32 = 15.;
pub const ARROW_H: f32 = 9.;

/// When repeat `step` of a held spin button falls due, counted from the
/// press (Argus `spin_press`: `pressed + REPEAT_DELAY + REPEAT_INTERVAL *
/// step`). Anchored to the press rather than summed after each step, so the
/// schedule keeps its 50 ms rhythm through the system tick.
pub fn repeat_due(step: u32) -> Duration {
    Duration::from_millis(REPEAT_DELAY_MS + REPEAT_INTERVAL_MS * u64::from(step))
}

/// Whether a pointer at `local_y` within a stepper half of `height` presses
/// the up half (Argus `spin_track`: `event.position.y < bounds.center().y`).
pub fn over_up_half(local_y: f32, height: f32) -> bool {
    local_y < height / 2.
}

/// The top-left of a spin arrow placed in the middle of a half whose centre
/// is at `centre`, on whole device pixels (Argus `language.rs:283-287`): the
/// raster is area-filtered from its double-resolution source either way, and
/// snapping keeps its edges as crisp as the scale allows.
pub fn arrow_origin(centre: (f32, f32), scale: f32) -> (f32, f32) {
    (
        snap_device(centre.0 - ARROW_W / 2., scale),
        snap_device(centre.1 - ARROW_H / 2., scale),
    )
}

/// `value` rounded to the nearest whole device pixel, back in logical
/// pixels at `scale`.
fn snap_device(value: f32, scale: f32) -> f32 {
    if scale <= 0. {
        return value;
    }
    (value * scale).round() / scale
}

/// What typed text commits as (Argus `Setting::parse`): a number is rounded
/// into the range, anything else gives `default` — the interface shows the
/// default again for text that is not a number.
pub fn parse(text: &str, default: i64, range: RangeInclusive<i64>) -> i64 {
    match number(text) {
        Some(value) => value
            .clamp(*range.start() as f64, *range.end() as f64)
            .round() as i64,
        None => default,
    }
}

/// One step of the box's text up or down (Argus `Setting::spin`): text that
/// is not a number starts at the minimum, a value past the end it moves away
/// from comes back to that end, a fraction goes to the next whole number that
/// way, and a value at (or past) the end it moves toward stays (`None`).
pub fn spin(text: &str, up: bool, range: RangeInclusive<i64>) -> Option<i64> {
    let (low, high) = (*range.start() as f64, *range.end() as f64);
    let Some(value) = number(text) else {
        return Some(*range.start());
    };
    let next = if up {
        if value < low {
            return Some(*range.start());
        }
        if value >= high {
            return None;
        }
        if value.fract() == 0. {
            value + 1.
        } else {
            value.ceil()
        }
    } else {
        if value > high {
            return Some(*range.end());
        }
        if value <= low {
            return None;
        }
        if value.fract() == 0. {
            value - 1.
        } else {
            value.floor()
        }
    };
    Some(next.clamp(low, high) as i64)
}

/// The number the text stands for, when it is one.
fn number(text: &str) -> Option<f64> {
    let value: f64 = text.trim().parse().ok()?;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANGE: RangeInclusive<i64> = 11..=20;

    #[test]
    fn parse_rounds_numbers_into_the_range() {
        assert_eq!(parse("13", 13, RANGE), 13);
        assert_eq!(parse(" 16 ", 13, RANGE), 16);
        assert_eq!(parse("16.6", 13, RANGE), 17);
        assert_eq!(parse("25", 13, RANGE), 20);
        assert_eq!(parse("3", 13, RANGE), 11);
    }

    #[test]
    fn parse_gives_the_default_for_text_that_is_no_number() {
        assert_eq!(parse("", 13, RANGE), 13);
        assert_eq!(parse("abc", 13, RANGE), 13);
        assert_eq!(parse("12px", 13, RANGE), 13);
    }

    #[test]
    fn spin_steps_whole_numbers() {
        assert_eq!(spin("13", true, RANGE), Some(14));
        assert_eq!(spin("13", false, RANGE), Some(12));
    }

    #[test]
    fn spin_starts_at_the_minimum_for_text_that_is_no_number() {
        assert_eq!(spin("abc", true, RANGE), Some(11));
        assert_eq!(spin("", false, RANGE), Some(11));
    }

    #[test]
    fn spin_keeps_still_at_the_end_it_moves_toward() {
        assert_eq!(spin("20", true, RANGE), None);
        assert_eq!(spin("11", false, RANGE), None);
    }

    #[test]
    fn spin_brings_back_a_value_past_the_end_it_moves_away_from() {
        assert_eq!(spin("25", false, RANGE), Some(20));
        assert_eq!(spin("3", true, RANGE), Some(11));
    }

    #[test]
    fn spin_keeps_still_past_the_end_it_moves_toward() {
        assert_eq!(spin("25", true, RANGE), None);
        assert_eq!(spin("3", false, RANGE), None);
    }

    #[test]
    fn spin_moves_fractions_to_the_next_whole_number_that_way() {
        assert_eq!(spin("13.5", true, RANGE), Some(14));
        assert_eq!(spin("13.5", false, RANGE), Some(13));
        assert_eq!(spin("13.2", false, RANGE), Some(13));
        assert_eq!(spin("13.9", true, RANGE), Some(14));
    }

    #[test]
    fn zero_is_a_valid_minimum() {
        assert_eq!(spin("0", false, 0..=90), None);
        assert_eq!(spin("0", true, 0..=90), Some(1));
        assert_eq!(parse("-4", 7, 0..=90), 0);
    }

    /// The repeat schedule of a held spin button (Argus `spin_press`): the
    /// first repeat 250 ms after the press, then every 50 ms from it.
    #[test]
    fn repeats_anchor_to_the_press() {
        assert_eq!(repeat_due(0), Duration::from_millis(250));
        assert_eq!(repeat_due(1), Duration::from_millis(300));
        assert_eq!(repeat_due(5), Duration::from_millis(500));
    }

    #[test]
    fn the_up_half_is_the_upper_half() {
        assert!(over_up_half(0., 36.));
        assert!(over_up_half(17.9, 36.));
        assert!(!over_up_half(18., 36.));
        assert!(!over_up_half(35., 36.));
    }

    /// The arrow centres in its half on whole device pixels (Argus
    /// `language.rs:283-287`).
    #[test]
    fn arrows_sit_centred_on_whole_device_pixels() {
        // A 15 px arrow at a 2.0 scale snaps its origin to half pixels.
        assert_eq!(arrow_origin((20.24, 11.0), 2.0), (12.5, 6.5));
        // A whole-pixel centre puts the 15 × 9 arrow on halves at scale 1.
        assert_eq!(arrow_origin((20.5, 10.5), 1.0), (13., 6.));
        // A dead scale is left alone rather than dividing by it.
        assert_eq!(arrow_origin((20.24, 11.0), 0.0), (12.74, 6.5));
    }
}
