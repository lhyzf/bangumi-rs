//! Notification placement in logical pixels, after the dialog has been laid out.
//! Mirrors Argus v0.10.1 `dialogs/toasts.rs` while keeping the caption reachable.

/// Room for the downward entrance offset before the card settles.
pub const ENTER_OFFSET: f32 = 16.;
/// Clearance from dialog controls and between cards.
pub const GAP: f32 = 8.;
/// The page stack's right inset.
pub const RIGHT: f32 = 20.;
/// The page stack's bottom inset.
pub const BOTTOM: f32 = 40.;
/// Room for two lines and a button at the default text size.
const ACTION_CARD: f32 = 112.;

#[derive(Clone, Copy, Debug)]
pub struct ToastSpace {
    bottom: f32,
    protected: Option<(f32, f32)>,
    /// Maximum height of the scrollable stack, excluding the caption.
    pub max_height: f32,
}

impl ToastSpace {
    /// Pass the footer's vertical span only if it overlaps the stack horizontally.
    pub fn new(height: f32, caption: f32, body_top: f32, footer: Option<(f32, f32)>) -> Self {
        let bottom = height - BOTTOM;
        let protected = footer.map(|(top, end)| {
            // Keep a short confirmation readable if there is room above its
            // body for a two-line notification including an action button.
            let reserved = caption + ACTION_CARD + 2. * GAP;
            let top = if body_top >= reserved + ENTER_OFFSET && body_top < top {
                body_top
            } else {
                top
            };
            // Short windows can clip the entrance inside the scroll viewport
            // instead of losing the last readable line to the animation.
            let offset = (top - reserved).clamp(0., ENTER_OFFSET);
            (top - offset, end)
        });
        let limit = protected.map_or(bottom, |(top, _)| top - GAP);
        Self {
            bottom,
            protected,
            max_height: (limit - caption - GAP).max(1.),
        }
    }

    /// Keep the usual corner unless the measured stack would cover controls.
    pub fn top(self, stack_height: f32) -> f32 {
        let y = self.bottom - stack_height;
        if let Some((start, end)) = self.protected
            && y < end + GAP
            && self.bottom > start - GAP
        {
            return start - GAP - stack_height;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_intersection_moves_the_stack_from_the_corner() {
        let space = ToastSpace::new(600., 48., 240., Some((320., 400.)));
        assert_eq!(space.top(46.), 514.);
        assert_eq!(space.top(152.), 408.);
        assert_eq!(space.top(153.), 63.);
        let beside = ToastSpace::new(600., 48., 224., None);
        assert_eq!(beside.top(260.), 300.);
    }

    #[test]
    fn protects_the_confirmation_body_only_with_enough_room() {
        let enough = ToastSpace::new(380., 48., 192., Some((260., 330.)));
        assert_eq!(enough.max_height, 112.);
        assert_eq!(enough.top(112.), 56.);
        let short = ToastSpace::new(380., 48., 191., Some((260., 330.)));
        assert_eq!(short.max_height, 180.);
        assert_eq!(short.top(short.max_height), 56.);
    }

    #[test]
    fn at_minimum_size_a_short_notice_keeps_clear_of_both_button_rows() {
        let space = ToastSpace::new(200., 32., 68., Some((118., 184.)));
        assert_eq!(space.max_height, 70.);
        assert_eq!(space.top(46.), 64.);
        assert_eq!(space.top(space.max_height), 40.);
    }

    #[test]
    fn very_short_windows_still_have_a_scroll_viewport() {
        let space = ToastSpace::new(150., 48., 12., Some((60., 128.)));
        assert_eq!(space.max_height, 1.);
    }
}
