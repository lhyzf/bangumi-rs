//! View-local state for the shared group picker above the weekday grid.

/// The schedule page's zoomed-out picker state: whether the list of group
/// titles shows over the week grid.
#[derive(Default)]
pub struct ZoomSwap {
    /// The zoomed-out list shows (the swap animates between the states).
    pub(super) open: bool,
}
