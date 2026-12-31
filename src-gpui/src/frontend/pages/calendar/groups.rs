//! Calendar group measurements and scroll anchoring. The canvas reports
//! weekday positions one frame after layout. Keep unknown positions as
//! `None` so startup cannot scroll to a placeholder.
//!
//! Picker jumps are immediate. When cards above the viewport resize,
//! preserve the anchor using `bangumi_view_logic::section_rail` (Argus
//! `section_rail.rs::hold_anchor`).

use super::*;
use bangumi_view_logic::section_rail as rail_math;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The week's groups as the page measured them, and the scroll they ride.
pub struct GroupScroll {
    pub(super) order: bangumi_view_logic::calendar::CalendarOrder,
    /// Use the navigation entry’s scroll handle for picker jumps and history.
    pub(super) scroll: ScrollHandle,
    /// The groups' tops in px from the scroll container's top, as the page
    /// last measured them, or `None` before their probe has run. Indexed
    /// like the groups on screen; a group count change drops them all (new
    /// content, nothing measured for it yet).
    pub(super) tops: Rc<RefCell<Vec<Option<f32>>>>,
    /// One group heading's box height, as last measured: the sticky
    /// heading's push-out line (`sticky_head_shift`).
    pub(super) head_h: Rc<Cell<f32>>,
    /// The group at the top of the view and its top in content space as last
    /// measured (`hold_anchor`), established from a complete measurement
    /// only.
    anchor: Option<(usize, Pixels)>,
}

impl Default for GroupScroll {
    fn default() -> Self {
        Self {
            order: Default::default(),
            scroll: ScrollHandle::new(),
            tops: Rc::new(RefCell::new(Vec::new())),
            head_h: Rc::new(Cell::new(0.)),
            anchor: None,
        }
    }
}

impl GroupScroll {
    /// Land directly on a measured group, clamped to the scroll range.
    pub(super) fn jump(&mut self, index: usize) {
        let Some(top) = self.tops.borrow().get(index).copied().flatten() else {
            return;
        };
        let target = rail_math::jump_target(top, f32::from(self.scroll.max_offset().y));
        self.anchor = None;
        self.scroll.set_offset(point(px(0.), px(target)));
    }

    /// Keeps the group at the top of the view where it is while what is
    /// above it changes height (the cards' enter/leave), as a browser
    /// anchors its scrolling. It reads the last layout, so it follows a
    /// frame late: a step of an animation, not a sudden jump. While a
    /// wheel glide runs the anchor is dropped and the glide owns the
    /// offset; it is re-established from the fresh layout after landing.
    /// An unmeasured frame neither moves the offset nor keeps an anchor
    /// (`hold_anchor_step` and its pure corrections in
    /// `bangumi_view_logic::section_rail`), so the first frame of a page —
    /// or of a restored scroll — is left where it is.
    pub(super) fn hold_anchor(&mut self) {
        // A wheel glide owns the offset until it lands; the anchor is
        // re-established from the fresh layout after it (the settings rail's
        // same busy guard, `SectionRail::hold_anchor`).
        if self.scroll.gliding() {
            self.anchor = None;
            return;
        }
        let measured: Vec<Option<f32>> = self.tops.borrow().clone();
        let (offset, anchor) = rail_math::hold_anchor_step(
            &measured,
            self.anchor.map(|(index, was)| (index, f32::from(was))),
            f32::from(self.scroll.offset().y),
        );
        if offset != f32::from(self.scroll.offset().y) {
            let mut at = self.scroll.offset();
            at.y = px(offset);
            self.scroll.set_offset(at);
        }
        self.anchor = anchor.map(|(index, top)| (index, px(top)));
    }
}
