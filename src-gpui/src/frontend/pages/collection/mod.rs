//! Collection cards grouped by status. Inline and sticky headings open the shared group
//! picker.

use super::*;
use crate::widgets::group_sticky;
use bangumi_view_logic::semantic_zoom;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod card;
mod zoom;

pub use zoom::CollectionZoom;

impl View {
    pub fn collection_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        if !self.app.is_login() {
            return empty_hint(&p, theme::label("pages.collection.needLogin")).into_any_element();
        }
        let nav_w = self.nav_current_width();
        let card_w = card_column_width_morph(
            self.app.window_size.0,
            nav_w,
            self.nav_morph_draw.unwrap_or(nav_w),
        );
        // A type switch replaces the whole set: the incoming view fades in
        // from 0.985 over 220 ms (Argus `cpu_motion.rs:33-38`) while the old
        // cards go as 83 ms linear ghosts — the swap's outgoing half, at
        // item grain. Within a set the cards glide (220 ms) and come/go
        // (230 ms + 30 ms stagger / 83 ms), keyed by `subject_id`; the
        // entrance plays for small incremental additions only.
        let crossfade = self
            .lists
            .collection_fade
            .sample(self.app.collection.kind_index as u64, cx);
        if !crossfade.done() {
            crate::widgets::flip_frame_soon();
        }
        let mut items = Vec::new();
        for group in &self.app.collection.groups {
            for item in &group.items {
                items.push((item.subject_id.to_string(), item.clone()));
            }
        }
        let built = self.lists.collection.sync(items, cx.reduce_motion());
        if built.is_empty() && !self.app.collection.loading && !self.app.collection.failed {
            return self.empty_list(theme::label("pages.collection.empty"));
        }
        // The whole set fades in as one on a swap; its cards keep their own
        // entrances for the adds and moves within a set.
        if crossfade.incoming < 1. {
            self.lists.collection.prime(&built);
        }

        // Zero shows the grouped grid, one the picker. Reduced motion settles immediately.
        let zoom_t = gpui_kit::base::motion::transition(
            SharedString::from("collection-zoom"),
            if self.collection_zoom.open { 1. } else { 0. },
            theme::fluent(semantic_zoom::ZOOM_MS, theme::settle),
            window,
            cx,
        );
        // The groups' tops, probed where they lie inside the one content
        // box (the schedule's probe: it reads one frame behind the layout,
        // and the group's bounds come shifted by the frame's scroll, so it
        // subtracts the shift again to keep the tops in content space). A
        // group count change is new content: drop what was measured for the
        // old set rather than read it as this one's layout.
        let scroll = self.page_scroll();
        self.collection_zoom.scroll = scroll.clone();
        let tops = self.collection_zoom.tops.clone();
        {
            let mut measured = tops.borrow_mut();
            if measured.len() != self.app.collection.groups.len() {
                measured.clear();
            }
            measured.resize(self.app.collection.groups.len(), None);
        }
        let head_h = self.collection_zoom.head_h.clone();
        // The frame's shared heading slots (one view-space box top per
        // group): published by each laid-out twin's own prepaint, read by
        // the sticky twins and the clip line after every group — one
        // spelling of "the group's top less the scroll" for the whole
        // visibility table (`group_sticky::FrameSlots`, shared with the schedule).
        let slots: group_sticky::FrameSlots =
            Rc::new(RefCell::new(vec![None; self.app.collection.groups.len()]));
        // The grid layer's clip line for this frame, posted where the frame
        // paints (`group_sticky::band_line`, mounted after every group) and
        // read at paint (`widgets::clip.rs::visual_clip_below`): cards paint
        // at or below the heading-covered run's bottom plus the heading's
        // content gap, so the strip between the rule and the cards stays
        // clear however the cards scroll.
        let clip_line = Rc::new(Cell::new(0.));
        let head = bangumi_view_logic::layout::group_head_metrics();

        let mut content = self
            .lists
            .collection
            .container(div().flex().flex_col().w_full());
        if self.app.collection.loading && self.app.collection.groups.is_empty() {
            content = content.child(loading_hint(&p, theme::label("pages.collection.loading")));
        }
        let mut rank = 0;
        let mut names: Vec<String> = Vec::with_capacity(self.app.collection.groups.len());
        // The stable element-id key of each group (its status id), indexed
        // like the groups — never the list position, which shifts when a
        // status change adds or removes a group.
        let mut keys: Vec<String> = Vec::with_capacity(self.app.collection.groups.len());
        for (index, group) in self.app.collection.groups.clone().into_iter().enumerate() {
            let key = bangumi_view_logic::collection::group_key(&group);
            keys.push(key.clone());
            // Use the server count in both the heading and picker, even when only part of a
            // group is loaded.
            let caption = bangumi_view_logic::collection::group_title(&group);
            names.push(caption.clone());
            let mut grid = adaptive_grid();
            for item in group.items.clone() {
                let item_key = item.subject_id.to_string();
                let card = self.collection_card(&item, card_w, window, cx);
                grid = grid.child(self.lists.collection.item(&item_key, rank, card, cx));
                rank += 1;
            }
            content = content.child(
                div()
                    .id(SharedString::from(unique_id(format!(
                        "collection-group-{key}"
                    ))))
                    .relative()
                    .w_full()
                    .child(
                        canvas(
                            {
                                let tops = tops.clone();
                                let scroll = scroll.clone();
                                move |bounds, window, _| {
                                    let top = f32::from(bounds.origin.y)
                                        - f32::from(scroll.bounds().top())
                                        - f32::from(window.pixel_snap(scroll.offset().y));
                                    if let Some(slot) = tops.borrow_mut().get_mut(index) {
                                        *slot = Some(top);
                                    }
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    // The laid-out heading twin: its slot and its height (the
                    // probe rides with it). It paints exactly while its slot
                    // is on screen — the visibility table's in-flow row
                    // (`group_sticky::flow_head`, resolved from its own
                    // painted box) — and the sticky twin takes over at the
                    // pin line. Neither twin paints a band: the background
                    // stays the page's own, and the cards clip away under the
                    // covered run instead (see the clip line and
                    // `collection_sticky_head`).
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .child(
                                canvas(
                                    {
                                        let head_h = head_h.clone();
                                        move |bounds, _, _| {
                                            head_h.set(f32::from(bounds.size.height));
                                        }
                                    },
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .child(group_sticky::flow_head(
                                self.collection_group_head("head", &key, &caption, cx),
                                scroll.clone(),
                                index,
                                slots.clone(),
                            )),
                    )
                    // The cards, clipped at the frame's clip line — the
                    // covered band's bottom plus the heading's content gap,
                    // exactly where the cards start at rest (the schedule's
                    // card layer).
                    .child(visual_clip_below(
                        grid.mt(px(head.content_gap)).into_any_element(),
                        clip_line.clone(),
                    )),
            );
        }
        // The leaving cards fade out over the column where they were.
        for entry in built.iter().filter(|entry| entry.ghost) {
            let card = self.collection_card(&entry.value, card_w, window, cx);
            content = content.child(visual_clip_below(
                self.lists.collection.ghost(&entry.key, rank, card, cx),
                clip_line.clone(),
            ));
        }
        // The sticky twins ride over the cards and the ghosts, mounted after
        // every group so their placement resolves from this frame's probed
        // slots (`group_sticky::pinned_head`) — and the clip line lands
        // beside them from the same values (`group_sticky::band_line`): same
        // frame, same geometry, whatever moved last frame.
        for (index, key) in keys.iter().enumerate() {
            content = content.child(self.collection_sticky_head(
                key,
                &names[index],
                index,
                slots.clone(),
                cx,
            ));
        }
        content = content.child(group_sticky::band_line(
            scroll.clone(),
            slots.clone(),
            head_h.clone(),
            head.content_gap,
            clip_line.clone(),
        ));
        if !self.app.collection.loading && self.app.collection.failed && built.is_empty() {
            content = content.child(empty_hint(&p, theme::label("pages.collection.failed")));
        }
        // Create transform nodes only during a swap.
        if crossfade.incoming < 1. {
            content = content.paint_transform(crossfade.in_transform());
        }

        // Scroll to the group before the picker fades away.
        let pick = |this: &mut View, index: usize, cx: &mut Context<View>| {
            this.collection_zoom.jump(index);
            this.collection_zoom.open = false;
            cx.notify();
        };

        let body = div()
            .id(SharedString::from("collection-content"))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .flex()
            .flex_col()
            .p(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .pb(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .child(content);
        // The grouped grid recedes as the picker comes in (the swap's two
        // poses); at rest the grid draws as laid out.
        let poses = semantic_zoom::swap(zoom_t);
        let body = body.when(zoom_t > 0., |body| {
            body.paint_transform(gpui_kit::LiveTransformValue::zoom(
                poses.0.scale,
                poses.0.opacity,
            ))
        });
        div()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(crate::frontend::bounce::bouncing(
                        "collection-scroll-bounce",
                        &scroll,
                        body,
                    ))
                    // Hide the grid scrollbar while the picker is open.
                    .children(
                        (zoom_t <= 0.).then(|| scrollbar("collection-content", &scroll, &p, cx)),
                    )
                    // Paint the picker over both the grid and its scrollbar.
                    .children((zoom_t > 0.).then(|| {
                        crate::widgets::zoom_picker::zoom_picker(
                            &p,
                            "collection-zoom",
                            zoom_t,
                            &names,
                            pick,
                            |this, cx| {
                                this.collection_zoom.open = false;
                                cx.notify();
                            },
                            cx,
                        )
                    })),
            )
            .into_any_element()
    }

    /// Include the status and mounting slot in the ID to distinguish sticky and inline
    /// headings across reorders.
    fn collection_group_head(
        &mut self,
        slot: &'static str,
        key: &str,
        caption: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        crate::widgets::zoom_picker::zoom_group_head(
            &p,
            SharedString::from(unique_id(format!("collection-{slot}-{key}"))),
            caption,
            |this, cx| {
                this.collection_zoom.open = true;
                cx.notify();
            },
            cx,
        )
    }

    /// The group heading that sticks: the laid-out heading's twin, drawn at
    /// the pinned line so the cards scroll under it and the next group's
    /// heading pushes it out — the schedule's `calendar_sticky_head`, on the
    /// collection's heading geometry. Where it draws — and whether it draws
    /// at all (the visibility table: the laid-out twin covers the in-flow
    /// states) — is resolved in the frame's prepaint from this frame's
    /// shared slots (`group_sticky::pinned_head`).
    fn collection_sticky_head(
        &mut self,
        key: &str,
        caption: &str,
        index: usize,
        slots: group_sticky::FrameSlots,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .absolute()
            .top(px(0.))
            .left_0()
            .right_0()
            .child(group_sticky::pinned_head(
                div()
                    .w_full()
                    .child(self.collection_group_head("stick", key, caption, cx)),
                self.collection_zoom.scroll.clone(),
                slots,
                index,
                self.collection_zoom.head_h.clone(),
                bangumi_view_logic::layout::group_head_metrics().content_gap,
            ))
            .into_any_element()
    }
}
