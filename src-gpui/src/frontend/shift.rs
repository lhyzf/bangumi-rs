//! A visual move and fade of a laid-out subtree (`Window::with_visual_transform`):
//! layout, hit testing and element bounds stay at the final place, so only
//! the paint moves (copied from Argus `src-gpui/src/frontend/shift.rs:11-105`,
//! minus the chart-layer viewport variant this app has no consumer for).
//!
//! The page entrance draws through this element: the incoming page is laid
//! out where it will rest and slides in over the paint transform, on whole
//! device pixels, reporting its moving region so the renderer can copy what
//! only moved between frames.

use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;

/// `child` drawn `offset` away from where it is laid out, at `opacity`.
pub(super) fn shifted(child: impl IntoElement, offset: Point<Pixels>, opacity: f32) -> Shifted {
    Shifted {
        child: child.into_any_element(),
        offset,
        opacity,
        motion: None,
        unseen: None,
    }
}

pub(super) struct Shifted {
    child: AnyElement,
    offset: Point<Pixels>,
    opacity: f32,
    motion: Option<usize>,
    /// The entrance's presentation probe: set when this frame is only
    /// measured and not presented (Argus `widgets.rs:1795-1805`).
    unseen: Option<Rc<Cell<bool>>>,
}

impl Shifted {
    /// Reports the move to the renderer under `id`, to be copied from frame
    /// to frame where it only moved (`Window::report_moving_region`).
    pub(super) fn reports_motion(mut self, id: usize) -> Self {
        self.motion = Some(id);
        self
    }

    /// Sets `unseen` while frames are only measured (they present nothing,
    /// so the entrance waits for the first presented one).
    pub(super) fn probes_presentation(mut self, unseen: Rc<Cell<bool>>) -> Self {
        self.unseen = Some(unseen);
        self
    }
}

impl Element for Shifted {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Layout-only frames present nothing. Start the slide on the first visible frame.
        if let Some(unseen) = &self.unseen
            && window.is_layout_only()
        {
            unseen.set(true);
        }
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(id) = self.motion
            && self.opacity >= 1.
        {
            window.report_moving_region(id, bounds, self.offset);
        }
        if self.offset == Point::default() && self.opacity >= 1. {
            self.child.paint(window, cx);
        } else {
            window.with_visual_transform(self.offset, self.opacity, |window| {
                self.child.paint(window, cx)
            });
        }
    }
}
