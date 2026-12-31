//! Measure notifications in the dialog pass so their hitboxes follow the cards.

use super::*;
use crate::state::ModalKey;
use bangumi_view_logic::toast_layout::{GAP, RIGHT, ToastSpace};

#[derive(Default)]
pub(super) struct DialogToasts {
    pub(super) body_top: Rc<Cell<Pixels>>,
    pub(super) footer: Rc<Cell<Option<Bounds<Pixels>>>>,
    generation: Option<(ModalKey, u64)>,
    scroll: ScrollHandle,
}

impl View {
    pub(super) fn toast_layer(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.app.toasts.is_empty() {
            self.dialog_toasts.generation = None;
            return None;
        }
        let Some(key) = self.app.modal.dialog_key() else {
            self.dialog_toasts.generation = None;
            return Some(toast_stack(&self.app, p, window, cx).into_any_element());
        };

        let viewport = window.viewport_size();
        let width = toast_width(window);
        let left = viewport.width - px(RIGHT) - width;
        let multiple = self.app.toasts.len() > 1;
        let cards = toast_cards(&self.app, p, window, cx, width, true);
        let state = &mut self.dialog_toasts;
        let generation = (key, self.app.next_toast_id);
        if state.generation != Some(generation) {
            state.generation = Some(generation);
            state.scroll = ScrollHandle::new();
        }
        let scroll = state.scroll.clone();
        let bar = scrollbar("dialog-toasts-scrollbar", &scroll, p, cx);
        let footer = state.footer.clone();
        let body_top = state.body_top.clone();
        // Argus v0.10.1 dialogs/toasts.rs measures after Kit has placed the
        // footer. Moving cards in paint alone would leave their buttons behind.
        let layer = canvas(
            move |_, window, cx| {
                let protected = footer
                    .get()
                    .filter(|bounds| bounds.right() + px(GAP) > left)
                    // Kit measures the padding box, excluding the footer's top stroke.
                    .map(|bounds| ((bounds.top() - px(1.)).into(), bounds.bottom().into()));
                let space = ToastSpace::new(
                    viewport.height.into(),
                    shell::BUTTON_HEIGHT,
                    body_top.get().into(),
                    protected,
                );
                // A wheel notch starts a glide before the offset changes.
                // Pin only while at rest so the first step can leave the bottom.
                let previous_max = scroll.max_offset().y;
                // A single oversized message opens at its text and close button.
                if multiple && !scroll.gliding() && previous_max + scroll.offset().y <= px(0.5) {
                    scroll.scroll_to_bottom();
                }
                let mut stack = div()
                    .relative()
                    .w(width)
                    .child(
                        div()
                            .id("dialog-toasts")
                            .debug_selector(|| "dialog-toasts".into())
                            .occlude()
                            .w(width)
                            .max_h(px(space.max_height))
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .child(cards),
                    )
                    .child(bar)
                    .into_any_element();
                let extent = stack.layout_as_root(
                    size(AvailableSpace::Definite(width), AvailableSpace::MaxContent),
                    window,
                    cx,
                );
                let origin = point(left, px(space.top(extent.height.into())));
                stack.prepaint_at(origin, window, cx);
                // The thumb was built from the previous layout, including
                // under reduced motion when no animation will redraw it.
                if previous_max != scroll.max_offset().y {
                    window.request_animation_frame();
                }
                stack
            },
            |_, mut stack, window, cx| stack.paint(window, cx),
        )
        .size_full();
        Some(
            deferred(
                anchored()
                    .position(point(px(0.), px(0.)))
                    .child(div().w(viewport.width).h(viewport.height).child(layer)),
            )
            .with_priority(gpui_kit::base::TOP_PRIORITY - 1)
            .into_any_element(),
        )
    }
}
