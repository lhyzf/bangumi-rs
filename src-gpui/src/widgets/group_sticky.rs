//! Shared sticky headers for calendar, collection and episode groups.
//! Calendar and collection headers also open the zoom picker.
//!
//! During prepaint each inline header records its view-space top in
//! [`FrameSlots`]. Resolve pinned headers and the clip line after all groups
//! have registered. Reading last frame's offsets can duplicate headers.
//! Recomputing a slot from the scroll offset can hide both copies at fractional
//! DPI. `bangumi_view_logic::layout::mount_table` uses one slot for both.
//!
//! Move hit testing with the pinned header via `Window::with_element_offset`.
//! Clip cards below [`band_line`] so the window backdrop remains visible.
//! Native sticky positioning can replace this when GPUI resolves the pin
//! line using the same frame's layout and scroll offset.

use super::*;
use bangumi_view_logic::layout::{HeadMount, StickyFrame, in_flow_mount, mount_table};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The frame's shared heading slots: one view-space box top per group,
/// published by the laid-out twin's own prepaint and read by the sticky
/// twins and the clip line after every group. Created fresh per render, so
/// a value can never leak across frames; `None` while a group's laid-out
/// twin has not painted yet (the mount stays hidden for that one frame).
pub type FrameSlots = Rc<RefCell<Vec<Option<f32>>>>;

/// The laid-out heading's visibility gate (the visibility table's in-flow
/// row): the twin paints exactly while its slot is at or below the view
/// top — the moment it scrolls out, the sticky twin takes over. The
/// decision comes from the element's own painted box, and that same number
/// is published to the frame's [`FrameSlots`] so the sticky row of the
/// table cannot spell the slot a different way; hidden, the child draws
/// nothing and takes no hitbox (its layout box still holds the group's
/// heading slot).
pub fn flow_head(
    child: impl IntoElement,
    scroll: ScrollHandle,
    index: usize,
    slots: FrameSlots,
) -> FlowHead {
    FlowHead {
        child: child.into_any_element(),
        scroll,
        index,
        slots,
    }
}

pub struct FlowHead {
    child: AnyElement,
    scroll: ScrollHandle,
    index: usize,
    slots: FrameSlots,
}

impl Element for FlowHead {
    type RequestLayoutState = ();
    /// Whether the twin painted this frame.
    type PrepaintState = bool;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> bool {
        let slot = f32::from(bounds.origin.y) - f32::from(self.scroll.bounds().top());
        if let Some(published) = self.slots.borrow_mut().get_mut(self.index) {
            *published = Some(slot);
        }
        let shown = in_flow_mount(slot);
        if shown {
            self.child.prepaint(window, cx);
        }
        shown
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        shown: &mut bool,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) {
        if *shown {
            self.child.paint(window, cx);
        }
    }
}

/// One group's sticky resolution from the frame's shared slots (its own
/// and the next group's, published this frame — `None` before the first
/// publish lands; the mount stays hidden for that one startup frame).
/// `content_gap` is the strip between the heading-covered band and the
/// content (`layout::group_head_metrics().content_gap` for the schedule and
/// collection headings; the episode tiles' 6 px gap below the ruler for
/// `pages/episode/tiles.rs`).
pub fn frame_of(
    slots: &FrameSlots,
    index: usize,
    head_h: f32,
    content_gap: f32,
) -> Option<StickyFrame> {
    mount_table(&slots.borrow()[..], head_h, content_gap)
        .get(index)
        .copied()
        .flatten()
}

/// `child` drawn at its group's pinned-heading line — or not at all, when
/// the visibility table has the laid-out twin drawing this frame. Mounted
/// after every group (`mod.rs`), so the slot it resolves from is this
/// frame's published value; the shift lands in the frame's prepaint,
/// moving drawing and hit testing together.
pub fn pinned_head(
    child: impl IntoElement,
    scroll: ScrollHandle,
    slots: FrameSlots,
    index: usize,
    head_h: Rc<Cell<f32>>,
    content_gap: f32,
) -> PinnedHead {
    PinnedHead {
        child: child.into_any_element(),
        scroll,
        slots,
        index,
        head_h,
        content_gap,
    }
}

pub struct PinnedHead {
    child: AnyElement,
    scroll: ScrollHandle,
    slots: FrameSlots,
    index: usize,
    head_h: Rc<Cell<f32>>,
    content_gap: f32,
}

impl Element for PinnedHead {
    type RequestLayoutState = ();
    /// The drawn view-space top, when the sticky twin paints this frame.
    type PrepaintState = Option<f32>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> Option<f32> {
        let frame = frame_of(&self.slots, self.index, self.head_h.get(), self.content_gap)?;
        let HeadMount::Pinned { y } = frame.mount else {
            return None;
        };
        // The pinned line in window space, from this frame's shared slot —
        // the element mounts anywhere in the content, so shift by the
        // distance between its laid-out box and the line.
        let target = f32::from(self.scroll.bounds().top()) + y;
        let shift = target - f32::from(bounds.origin.y);
        window.with_element_offset(point(px(0.), px(shift)), |window| {
            self.child.prepaint(window, cx);
        });
        Some(y)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        drawn: &mut Option<f32>,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) {
        if drawn.is_some() {
            self.child.paint(window, cx);
        }
    }
}

/// The content layer's clip line for the frame: the bottom of the
/// heading-covered run nearest the view top, the heading's content gap
/// lower (the `clip_line` values of `layout::sticky_frame`) — the highest
/// line that keeps every pixel of every drawn band free of content and the
/// strip between the rules and the content clear. Published from the same
/// frame's shared slots the pinned twins resolve from, after all groups,
/// and read at paint (`widgets/clip.rs`).
pub fn band_line(
    scroll: ScrollHandle,
    slots: FrameSlots,
    head_h: Rc<Cell<f32>>,
    content_gap: f32,
    line: Rc<Cell<f32>>,
) -> impl IntoElement {
    canvas(
        move |_, _window, _| {
            let scroll_top = f32::from(scroll.bounds().top());
            let table = {
                let slots = slots.borrow();
                mount_table(&slots[..], head_h.get(), content_gap)
            };
            let mut covered: f32 = 0.;
            for frame in table.iter().flatten() {
                if let Some(bottom) = frame.clip_line {
                    covered = covered.max(bottom);
                }
            }
            // A frame no run covers leaves the line at the view top:
            // nothing above it to take away.
            line.set(scroll_top + covered);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}
