//! Group picker scale and opacity for the calendar and collection pages.
//! Opening brings the picker inward. Picking swaps back to the content
//! without animating the scroll offset.

/// The swap duration: the Windows theme-animation family the template's
/// fades belong to, matched to the interface's slower motion (`t-slow`,
/// 250 ms). The platform control hardcodes no app-facing duration, so this
/// one constant carries the whole timing.
pub const ZOOM_MS: u64 = 250;

/// The scale the receding view falls back to (`t` at 1 for the week grid):
/// `MinZoomFactor="0.5"` in the control's template — the near edge of the
/// zoom range its transforms animate within.
pub const ZOOM_OUT_SCALE: f32 = 0.5;

/// The incoming group list starts at the reciprocal of `MinZoomFactor`.
pub const ZOOM_IN_SCALE: f32 = 2.;

/// One view's paint pose in the swap: scaled about its centre and faded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomPose {
    pub scale: f32,
    pub opacity: f32,
}

impl ZoomPose {
    /// A view at rest, drawn as laid out.
    pub const fn rest() -> Self {
        Self {
            scale: 1.,
            opacity: 1.,
        }
    }
}

/// Interpolate from the grid (`t = 0`) to the group list (`t = 1`). The
/// caller supplies eased progress. Both views scale around their centres
/// while opacity changes independently.
pub fn swap(t: f32) -> (ZoomPose, ZoomPose) {
    let t = t.clamp(0., 1.);
    (
        ZoomPose {
            scale: 1. - (1. - ZOOM_OUT_SCALE) * t,
            opacity: 1. - t,
        },
        ZoomPose {
            scale: ZOOM_IN_SCALE - (ZOOM_IN_SCALE - 1.) * t,
            opacity: t,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_rest_each_view_is_itself() {
        let (grid, list) = swap(0.);
        assert_eq!(grid, ZoomPose::rest());
        assert_eq!(
            list,
            ZoomPose {
                scale: ZOOM_IN_SCALE,
                opacity: 0.
            }
        );
        let (grid, list) = swap(1.);
        assert_eq!(
            grid,
            ZoomPose {
                scale: ZOOM_OUT_SCALE,
                opacity: 0.
            }
        );
        assert_eq!(list, ZoomPose::rest());
    }

    #[test]
    fn opening_grabs_inward_and_closing_spreads_outward() {
        // Playing the swap up (opening the picker) shrinks both views
        // toward the centre: the group list closes in from outside.
        assert!(swap(0.).1.scale > swap(0.5).1.scale);
        assert!(swap(0.5).1.scale > swap(1.).1.scale);
        assert!(swap(0.).0.scale > swap(0.5).0.scale);
        assert!(swap(0.5).0.scale > swap(1.).0.scale);
        // Playing it down (picking a group) grows both away from it: the
        // week grid expands 0.5 → 1 out from the centre.
        let (grid, _) = swap(0.5);
        assert!(grid.scale < swap(0.).0.scale);
    }

    #[test]
    fn midway_the_grid_sits_between_its_scales_half_faded() {
        let (grid, list) = swap(0.5);
        assert!((grid.scale - 0.75).abs() < 1e-6);
        assert!((list.scale - 1.5).abs() < 1e-6);
        assert_eq!(grid.opacity, 0.5);
        assert_eq!(list.opacity, 0.5);
    }

    #[test]
    fn the_progress_clamps() {
        assert_eq!(swap(-1.), swap(0.));
        assert_eq!(swap(2.), swap(1.));
    }
}
