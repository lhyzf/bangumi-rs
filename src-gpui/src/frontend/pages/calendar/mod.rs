//! Adaptive schedule grids with sticky headings. A heading opens the group
//! picker. Selection jumps immediately using the navigation entry’s scroll
//! handle, so back and forward restore the same viewport.

use super::*;
use crate::widgets::group_sticky;
use crate::widgets::scrollbar;
use bangumi_view_logic::semantic_zoom;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod card;
mod groups;
mod zoom;

pub use groups::GroupScroll;
pub use zoom::ZoomSwap;

impl View {
    pub fn calendar_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        if self.app.calendar.loading && self.app.calendar.groups.iter().all(|g| g.items.is_empty())
        {
            return loading_hint(&p, theme::label("pages.calendar.loading")).into_any_element();
        }
        if self.calendar_groups.order != self.app.calendar.order {
            self.calendar_zoom = ZoomSwap::default();
            self.calendar_groups = GroupScroll::default();
            self.calendar_groups.order = self.app.calendar.order;
            self.page_scroll().set_offset(point(px(0.), px(0.)));
        }
        let calendar = &self.app.calendar;
        let groups =
            calendar
                .order
                .sections(&calendar.groups, &calendar.sorted, calendar.marks_loaded);

        let nav_w = self.nav_current_width();
        // Share grid spacing and frozen column counts with progress and collections.
        let card_w = card_column_width_morph(
            self.app.window_size.0,
            nav_w,
            self.nav_morph_draw.unwrap_or(nav_w),
        );

        // The semantic zoom's swap: 0 = the week grid at rest, 1 = the group
        // picker. `transition` drives it and honours reduced
        // motion by settling at once.
        let zoom_t = gpui_kit::base::motion::transition(
            SharedString::from("calendar-zoom"),
            if self.calendar_zoom.open { 1. } else { 0. },
            theme::fluent(semantic_zoom::ZOOM_MS, theme::settle),
            window,
            cx,
        );

        // A subject can air on multiple days. Keep the same keys in both layouts.
        let key_for =
            |item: &SubjectForCalendar| format!("{}-{}", item.base.air_weekday, item.base.id);
        let items = groups
            .iter()
            .flat_map(|group| group.items.iter())
            .map(|item| (key_for(item), item.clone()))
            .collect();
        let built = self.lists.calendar.sync(items, cx.reduce_motion());
        if built.is_empty() {
            return self.empty_list(theme::label("pages.calendar.empty"));
        }
        let mut content = self
            .lists
            .calendar
            .container(div().flex().flex_col().w_full());

        // The groups' tops and the heading box's height, probed where they
        // lie inside the one content box. The probe reads one frame behind
        // the layout, like the settings rail's `bounds_for_item`; the group's
        // bounds come shifted by the frame's scroll (everything under the
        // scroller does), so it subtracts the shift again to keep the tops
        // in content space. A group the probe has not reached is `None`,
        // never a placeholder top: the anchor holding reads only real
        // measurements (the startup viewport stays at the top of the week).
        // The anchor holding runs before the frame reads them, so its offset
        // correction lands in this frame's poses.
        let scroll = self.page_scroll();
        self.calendar_groups.scroll = scroll.clone();
        let tops = self.calendar_groups.tops.clone();
        {
            let mut measured = tops.borrow_mut();
            // A group count change is new content: drop what was measured
            // for the old week rather than read it as this one's layout.
            if measured.len() != groups.len() {
                measured.clear();
            }
            measured.resize(groups.len(), None);
        }
        self.calendar_groups.hold_anchor();
        let head_h = self.calendar_groups.head_h.clone();
        // The frame's shared heading slots (one view-space box top per
        // group): published by each laid-out twin's own prepaint, read by
        // the sticky twins and the clip line after every group — one
        // spelling of "the group's top less the scroll" for the whole
        // visibility table (`group_sticky::FrameSlots`).
        let slots: group_sticky::FrameSlots = Rc::new(RefCell::new(vec![None; groups.len()]));
        // The card layer's clip line for this frame, posted where the frame
        // paints (`group_sticky::band_line`, mounted after every group) and read
        // at paint (`widgets::clip.rs::visual_clip_below`): cards paint at
        // or below it — the heading-covered run's bottom plus the heading's
        // content gap (`layout::group_head_metrics`), so the strip between
        // the rule and the cards stays clear however the cards scroll — and
        // the heading-covered run above it shows the surface behind.
        let clip_line = Rc::new(Cell::new(0.));
        let head = bangumi_view_logic::layout::group_head_metrics();

        let mut rank = 0;
        let mut names: Vec<String> = Vec::with_capacity(groups.len());
        for (index, group) in groups.iter().enumerate() {
            let mut grid = adaptive_grid();
            for item in &group.items {
                let item_key = key_for(item);
                let card = self.calendar_card(item, card_w, window, cx);
                grid = grid.child(self.lists.calendar.item(&item_key, rank, card, cx));
                rank += 1;
            }
            let Some(caption) = group.heading.as_deref() else {
                content = content.child(grid);
                continue;
            };
            content = content.child(
                div()
                    .id(SharedString::from(unique_id(format!(
                        "calendar-group-{index}"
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
                    // The laid-out heading twin: its slot and its height
                    // (the probe rides with it). It paints exactly while
                    // its slot is on screen — the visibility table's
                    // in-flow row (`group_sticky::flow_head`, resolved from its
                    // own painted box) — and the sticky twin takes over at
                    // the pin line. Neither twin paints a band: the
                    // background stays the page's own (the material under
                    // Mica), and the cards clip away under the covered run
                    // instead — see the clip line and
                    // `calendar_sticky_head`.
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
                                self.calendar_group_head("head", index, caption, cx),
                                scroll.clone(),
                                index,
                                slots.clone(),
                            )),
                    )
                    // The cards, clipped at the frame's clip line — the
                    // covered band's bottom plus the heading's content gap,
                    // exactly where the cards start at rest: what scrolls
                    // under a pinned heading does not paint (the band shows
                    // the surface behind instead) and the gap strip under
                    // the rule stays clear, the rest draws as laid out.
                    .child(visual_clip_below(
                        grid.mt(px(head.content_gap)).into_any_element(),
                        clip_line.clone(),
                    )),
            );
            names.push(caption.to_owned());
        }
        // The leaving cards fade out over the column where they were —
        // absolutely at their old boxes, so they ride under a pinned
        // heading like any card and clip at the same frame's line.
        for entry in built.iter().filter(|entry| entry.ghost) {
            let card = self.calendar_card(&entry.value, card_w, window, cx);
            content = content.child(visual_clip_below(
                self.lists.calendar.ghost(&entry.key, rank, card, cx),
                clip_line.clone(),
            ));
        }
        // The sticky twins ride over the cards and the ghosts, mounted
        // after every group so their placement resolves from this frame's
        // probed tops (`group_sticky::pinned_head`) — and the clip line lands
        // beside them from the same values (`group_sticky::band_line`): same
        // frame, same geometry, whatever moved last frame.
        for (index, caption) in names.iter().enumerate() {
            content = content.child(self.calendar_sticky_head(caption, index, slots.clone(), cx));
        }
        if !names.is_empty() {
            content = content.child(group_sticky::band_line(
                scroll.clone(),
                slots.clone(),
                head_h.clone(),
                head.content_gap,
                clip_line.clone(),
            ));
        }
        // Scroll to the group before the picker fades away.
        let pick = |this: &mut View, index: usize, cx: &mut Context<View>| {
            this.calendar_groups.jump(index);
            this.calendar_zoom.open = false;
            cx.notify();
        };

        let body = div()
            .id(SharedString::from("calendar-content"))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .flex()
            .flex_col()
            // Use the same page insets as progress and collection. The scrollbar overlays
            // the grid.
            .p(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .pb(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .child(content);
        // The week grid recedes as the picker comes in (the swap's two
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
                    .child(body)
                    // Hide the grid scrollbar while the weekday picker is open.
                    .children(
                        (zoom_t <= 0.).then(|| scrollbar("calendar-content", &scroll, &p, cx)),
                    )
                    .children((zoom_t > 0.).then(|| {
                        crate::widgets::zoom_picker::zoom_picker(
                            &p,
                            "calendar-zoom",
                            zoom_t,
                            &names,
                            pick,
                            |this, cx| {
                                this.calendar_zoom.open = false;
                                cx.notify();
                            },
                            cx,
                        )
                    })),
            )
            .into_any_element()
    }

    /// Tap the heading to toggle the group picker. Give the sticky and inline slots
    /// distinct IDs.
    fn calendar_group_head(
        &mut self,
        slot: &'static str,
        key: usize,
        caption: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        crate::widgets::zoom_picker::zoom_group_head(
            &p,
            SharedString::from(unique_id(format!("calendar-{slot}-{key}"))),
            caption,
            |this, cx| {
                this.calendar_zoom.open = true;
                cx.notify();
            },
            cx,
        )
    }

    /// Resolve the pinned heading in prepaint with `group_sticky::pinned_head`
    /// so wheel glide and the next heading's push-off use this frame's positions.
    ///
    /// Clip the cards below the heading and gap using `group_sticky::band_line`.
    /// Leaving the band unpainted preserves the window surface, including Mica.
    fn calendar_sticky_head(
        &mut self,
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
                    .child(self.calendar_group_head("stick", index, caption, cx)),
                self.calendar_groups.scroll.clone(),
                slots,
                index,
                self.calendar_groups.head_h.clone(),
                bangumi_view_logic::layout::group_head_metrics().content_gap,
            ))
            .into_any_element()
    }
}
