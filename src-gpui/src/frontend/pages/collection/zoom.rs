//! Local state for the shared zoom picker. Group offsets determine where the scroller
//! lands, and heading height controls when the next group pushes the sticky heading away.

use super::*;
use bangumi_view_logic::section_rail as rail_math;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Collection picker state and group positions in the current viewport.
pub struct CollectionZoom {
    /// The zoomed-out list shows (the swap animates between the states).
    pub(super) open: bool,
    /// The status groups' tops in px from the scroll container's top, as
    /// the page last measured them (`mod.rs`'s canvas probe, one frame
    /// behind the layout like the schedule's), or `None` before their probe
    /// has run. Indexed like the groups on screen; a group count change
    /// drops them all (new content, nothing measured for it yet).
    pub(super) tops: Rc<RefCell<Vec<Option<f32>>>>,
    /// One group heading's box height, as last measured: the sticky
    /// heading's push-out line (the schedule's `GroupScroll::head_h`).
    pub(super) head_h: Rc<Cell<f32>>,
    /// Share the navigation entry’s scroll handle with group jumps.
    pub(super) scroll: ScrollHandle,
}

impl Default for CollectionZoom {
    fn default() -> Self {
        Self {
            open: false,
            tops: Rc::new(RefCell::new(Vec::new())),
            head_h: Rc::new(Cell::new(0.)),
            scroll: ScrollHandle::new(),
        }
    }
}

impl CollectionZoom {
    /// Land directly on a measured group, clamped to the scroll range.
    pub(super) fn jump(&mut self, index: usize) {
        let Some(top) = self.tops.borrow().get(index).copied().flatten() else {
            return;
        };
        let target = rail_math::jump_target(top, f32::from(self.scroll.max_offset().y));
        self.scroll.set_offset(point(px(0.), px(target)));
    }
}
