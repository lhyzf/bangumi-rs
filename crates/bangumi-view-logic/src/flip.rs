//! List choreography progress: pure math for FLIP glides, enter/leave
//! staggering and fold motion (Argus `src-gpui/src/frontend/flip.rs:10-60`,
//! `pages/performance/cpu_motion.rs:33-48`, `pages/section_rail.rs:29-34`).
//!
//! The renderer turns these numbers into transforms; everything testable
//! lives here (UI modules carry no `#[test]`).

/// A moved item glides to its new place over this long (Argus `flip.rs:10`).
pub const GLIDE_MS: u64 = 220;
/// A resized/moved card (Argus `cpu_motion.rs:41`).
pub const MOVE_MS: u64 = 260;
/// An entering card (Argus `cpu_motion.rs:45`).
pub const ENTER_MS: u64 = 230;
/// The stagger between entering cards, so the ones leaving go first (Argus
/// `cpu_motion.rs:46`).
pub const ENTER_STAGGER_MS: u64 = 30;
/// A leaving card: short and linear — a decelerating exit would cover the
/// view that is already taking its place (Argus `cpu_motion.rs:47-48`).
pub const LEAVE_MS: u64 = 83;
/// A view crossfade: in over 220 ms from 0.985 scale, out over 83 ms linear
/// (Argus `cpu_motion.rs:33-38`).
pub const VIEW_IN_MS: u64 = 220;
pub const VIEW_OUT_MS: u64 = LEAVE_MS;
pub const VIEW_IN_SCALE: f32 = 0.985;
/// Folding a section open/closed (Argus `section_rail.rs:29-32`).
pub const FOLD_OPEN_MS: u64 = 300;
pub const FOLD_CLOSE_MS: u64 = 200;
/// The stagger between folded cards and its cap (`:33`).
pub const FOLD_STAGGER_MS: u64 = 24;
pub const FOLD_STAGGER_CAP_MS: u64 = 120;
/// How far the folded content slides (`:34`).
pub const FOLD_SLIDE: f32 = 8.;

/// An item's glide progress: 0 at `from`, 1 at `to`, eased `ease-out`
/// (FLIP: laid out at the new place, painted from the old one).
pub fn glide(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * ease_out(t.clamp(0., 1.))
}

/// The delay before card `index` enters or folds, staggered and capped
/// (Argus `cpu_motion.rs:46`, `section_rail.rs:33`).
pub fn stagger(index: usize, step_ms: u64, cap_ms: u64) -> u64 {
    (index as u64 * step_ms).min(cap_ms)
}

/// A leaving card's opacity: linear to zero over `LEAVE_MS`.
pub fn leave_alpha(elapsed_ms: f32) -> f32 {
    (1. - elapsed_ms / LEAVE_MS as f32).clamp(0., 1.)
}

/// Skip staggered entrances for larger batches.
pub const ENTER_BATCH_MAX: usize = 16;

/// Whether a batch of `entering` keys plays its staggered entrances or
/// shows at once (the batch rule above).
pub fn enter_batch_animates(entering: usize) -> bool {
    entering <= ENTER_BATCH_MAX
}

/// An entering card's opacity: `ease_out` from zero over `ENTER_MS`, starting
/// `delay_ms` late (the card's stagger — Argus `cpu_motion.rs:416` with its
/// `eased` clamp: exactly 0 before the start and 1 at the end).
pub fn enter_alpha(elapsed_ms: f32, delay_ms: f32) -> f32 {
    let t = (elapsed_ms - delay_ms) / ENTER_MS as f32;
    if t <= 0. {
        0.
    } else if t >= 1. {
        1.
    } else {
        crate::motion::ease_out(t)
    }
}

/// A entering view's scale: `VIEW_IN_SCALE` up to 1 over `VIEW_IN_MS`.
pub fn view_in_scale(t: f32) -> f32 {
    VIEW_IN_SCALE + (1. - VIEW_IN_SCALE) * t.clamp(0., 1.)
}

/// The fold content's slide distance at `t` (8 px in, 0 at rest).
pub fn fold_slide(t: f32) -> f32 {
    FOLD_SLIDE * (1. - t.clamp(0., 1.))
}

/// Fluent's decelerating entrance curve (CSS `ease-out`), shared with the UI
/// layer's `theme::ease_out`.
fn ease_out(t: f32) -> f32 {
    crate::motion::ease_out(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glide_ends_where_it_should() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.001;
        assert!(near(glide(100., 200., 0.), 100.));
        assert!(near(glide(100., 200., 1.), 200.));
        assert!(near(glide(100., 200., 1.5), 200.));
        // In between: past halfway early (ease-out front-loads the move).
        let mid = glide(0., 100., 0.5);
        assert!(mid > 50. && mid < 100.);
    }

    #[test]
    fn stagger_is_capped() {
        assert_eq!(stagger(0, 30, 120), 0);
        assert_eq!(stagger(2, 30, 120), 60);
        assert_eq!(stagger(10, 30, 120), 120);
    }

    #[test]
    fn leaving_fades_linearly() {
        assert_eq!(leave_alpha(0.), 1.);
        assert_eq!(leave_alpha(LEAVE_MS as f32), 0.);
        assert!((leave_alpha(LEAVE_MS as f32 / 2.) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn entering_fades_in_after_its_stagger() {
        // Nothing shows before the card's delay elapses…
        assert_eq!(enter_alpha(0., 60.), 0.);
        assert_eq!(enter_alpha(60., 60.), 0.);
        // …then it fades in over ENTER_MS, ease-out front-loading the fade.
        let mid = enter_alpha(60. + ENTER_MS as f32 / 2., 60.);
        assert!(mid > 0.5 && mid < 1.);
        assert_eq!(enter_alpha(60. + ENTER_MS as f32, 60.), 1.);
    }

    #[test]
    fn view_in_starts_small_and_settles() {
        assert_eq!(view_in_scale(0.), VIEW_IN_SCALE);
        assert_eq!(view_in_scale(1.), 1.);
    }

    #[test]
    fn fold_slides_in_eight_pixels() {
        assert_eq!(fold_slide(0.), FOLD_SLIDE);
        assert_eq!(fold_slide(1.), 0.);
    }

    #[test]
    fn bulk_batches_show_at_once() {
        // Only incremental additions stagger. A full batch appears immediately.
        assert!(enter_batch_animates(1));
        assert!(enter_batch_animates(ENTER_BATCH_MAX));
        assert!(!enter_batch_animates(ENTER_BATCH_MAX + 1));
        assert!(!enter_batch_animates(627));
    }

    #[test]
    fn the_bulk_rule_bounds_the_entrance_span() {
        // Staggered, the 627-tile episode set would need ENTER_MS + 627
        // staggers (about 19 s) to finish entering; the bulk rule takes it
        // to 0 ms.
        let staggered = ENTER_MS as f32 + ENTER_STAGGER_MS as f32 * 627.;
        assert!(staggered > 19_000.);
        assert!(!enter_batch_animates(627));
    }
}
