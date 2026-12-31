//! A paint clip at the element's own box ([`visual_clip`]): its child paints
//! clipped to the wrapper's bounds in **output** space
//! (`Window::with_visual_clip`), so an enlarged child
//! (`Styled::paint_transform`) closes in from outside the box instead of
//! spilling over the window around it. [`visual_clip_below`] narrows the
//! clip with a per-frame line: only the box at or below the line paints.
//!
//! Why not `overflow_hidden`: an overflow clip's content mask rides the
//! paint transform with the primitives it clips (`vendor/gpui/src/
//! scene/argus_transform.rs::mask` maps the mask by the same transform), so
//! it cannot hold a scaled subtree — the clip lens scales away exactly when
//! it matters. `with_visual_clip` is the paint API's one fixed-rect clip and
//! nests with transforms ("clips nest, with transforms too"). Self-drawn
//! because there is no element for it in Argus, the kit or upstream GPUI;
//! replaceable with an upstream clip element that keeps its rect in output
//! space. Layout and hit testing are unaffected (`with_visual_clip`
//! documents both), so a clipped control stays clickable where it draws.
//!
//! Consumers: the schedule's zoomed-out picker (`pages/calendar/zoom.rs`),
//! which keeps its enlarged grab pose inside the content column; and the
//! schedule's card layer (`pages/calendar/mod.rs`), which clips away the
//! cards that scroll under a pinned group heading so a heading with the
//! page's own transparent background never shows content through it — the
//! clipped region shows the window surface (or the system material, Mica)
//! instead. The line comes from the frame's prepaint
//! (`widgets/group_sticky.rs`: the pinned band's bottom), read at paint —
//! after the whole tree's prepaint, so it is this frame's value.

use super::*;
use std::cell::Cell;
use std::rc::Rc;

/// Paints `child` clipped to the box it is laid out in.
pub fn visual_clip(child: AnyElement) -> AnyElement {
    VisualClip { child, line: None }.into_any_element()
}

/// Paints `child` clipped to the box it is laid out in **and** to the
/// half-plane at or below `line` — an absolute y in the space the paint
/// bounds are in, resolved per frame. Everything above the line paints
/// nothing, as if scrolled out from under whatever rides there.
pub fn visual_clip_below(child: AnyElement, line: Rc<Cell<f32>>) -> AnyElement {
    VisualClip {
        child,
        line: Some(line),
    }
    .into_any_element()
}

/// A child painted inside [`Window::with_visual_clip`]; laid out exactly as
/// its child is (the `FlipItem` transparent-wrapper shape, `flip.rs`).
struct VisualClip {
    child: AnyElement,
    line: Option<Rc<Cell<f32>>>,
}

impl Element for VisualClip {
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
        cx: &mut gpui_kit::App,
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
        cx: &mut gpui_kit::App,
    ) {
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
        cx: &mut gpui_kit::App,
    ) {
        // The clip rect is the box, cut down to the line when there is one.
        let mut rect = bounds;
        if let Some(line) = &self.line {
            let bottom = f32::from(bounds.origin.y) + f32::from(bounds.size.height);
            let top = line.get().max(f32::from(bounds.origin.y)).min(bottom);
            rect.origin.y = px(top);
            rect.size.height = px(bottom - top);
        }
        window.with_visual_clip(rect, |window| {
            self.child.paint(window, cx);
        });
    }
}
