//! Scrollers that stretch past their ends under a touchpad or a finger, as
//! Edge's do on Windows (`ScrollBounce`), while their bars stay in place.
//!
//! Ported from Argus `src-gpui/src/frontend/bounce.rs`: the component
//! owns the stretch, ignores an ordinary wheel notch (the child scrolls
//! itself, `smooth_scroll`) and stops the stretch under reduced motion
//! (`ScrollBounce` reads `cx.reduce_motion()`). This app's bars are drawn
//! as siblings of the scroller (never inside its translated content), so
//! they need no unstretched bounds of their own — `Stretch` from Argus has
//! no counterpart here.

use super::*;

/// `scroller`, tracked by `handle`, stretching past its ends under a
/// touchpad or a finger. `id` keys the component's element state.
pub(crate) fn bouncing(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    scroller: impl IntoElement,
) -> impl IntoElement {
    gpui_kit::base::ScrollBounce::new(id, handle, scroller)
        .enabled(true)
        // The scroller scrolls itself (`smooth_scroll`): only what it cannot
        // scroll stretches its ends (Argus about page / section rail use the
        // same setting).
        .scroll_wheel(false)
}
