//! Progress cards keep pink titles and use broadcast status for episode labels, counters
//! and stars. Text inputs retain their default colors. Hover changes borders and
//! backgrounds only.
//! Show tooltips for clipped text, star actions and progress values. A pending mark
//! replaces the button with a spinner while the reducer rejects duplicate requests.

use super::*;

impl View {
    /// One card of the progress grid.
    pub(super) fn progress_card(
        &mut self,
        item: &WatchProgress,
        card_w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let subject_id = item.subject_id;
        let is_book = item.kind == SubjectType::Book;
        let has_next = item.next_ep().is_some();
        let next_desc = item.next_ep_desc();
        let ep_pink = item.ep_color() == EpColor::Pink;
        // Books track chapters. Other cards track watched episodes. Share denominator
        // handling with the view logic.
        let ratio = item.progress_ratio();
        // Always expose the current and total counts on hover.
        let bar_tip = item.progress_bar_tip();
        let m = self.card_metrics_now();
        let sub = theme::text_size(m.sub);
        // The title's one-line clip width: the card's `Padding="5"`, the
        // cover and its right `Margin` out of the card width.
        let text_w = bangumi_view_logic::layout::card_text_width(card_w, m);
        let ep_line = if ep_pink { p.accent } else { p.ep_gray };

        let cover_slot = div()
            .flex()
            .flex_col()
            .flex_none()
            .child(cover(&item.image, m.cover, m.cover_h))
            .child(div().h(px(1.)))
            .child(
                // Match the bar width to the cover and round both ends of the track and
                // fill.
                div()
                    .w(px(m.cover))
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(p.stroke)
                    .id(crate::widgets::unique_id(format!(
                        "progress-bar-tip-{subject_id}"
                    )))
                    .tooltip(move |window, cx| crate::widgets::tooltip(bar_tip.clone(), window, cx))
                    .child(
                        div()
                            .h(px(4.))
                            .w(px((ratio * m.cover).min(m.cover)))
                            .rounded(px(2.))
                            .bg(p.accent),
                    ),
            );

        let mut info = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            // Include the bar below the cover so the actions share the
            // card's bottom and right inset even when the cover is taller.
            .self_stretch()
            .child(
                ellipsized_line(
                    item.display_name(),
                    theme::text_size(m.title),
                    theme::LABEL_WEIGHT,
                    text_w,
                    window,
                    cx,
                )
                .text_color(p.accent),
            );

        // Only episodic subjects show the weekday and episode counts here.
        if !is_book {
            info = info
                .child(
                    ellipsized_line(
                        format!(
                            "{}{}",
                            format::air_weekday_name(&item.air_time),
                            format::time_part(&item.air_time)
                        ),
                        sub,
                        gpui_kit::FontWeight::NORMAL,
                        text_w,
                        window,
                        cx,
                    )
                    .text_color(ep_line),
                )
                .child(
                    ellipsized_line(
                        item.watched_and_air_desc(),
                        sub,
                        gpui_kit::FontWeight::NORMAL,
                        text_w,
                        window,
                        cx,
                    )
                    .text_color(ep_line),
                );
        }

        if is_book {
            let chap_total = item.chap_count_string();
            let vol_total = item.vol_count_string();
            // Measure the widest label across both counter rows to align the inputs.
            let label_w = theme::text_width("Chap.", sub, window, cx)
                .max(theme::text_width("Vol.", sub, window, cx));
            // Reserve both counters' widest figures so stepping either one
            // keeps the columns still (Argus `tables/widths.rs:310-315`).
            let count_w = theme::figures_width(&format!("8{chap_total}"), sub, window, cx)
                .max(theme::figures_width(
                    &format!("8{vol_total}"),
                    sub,
                    window,
                    cx,
                ))
                .max(px(52.));
            // Reserve space for the wider total so both increment buttons align.
            let chap_slash = format!("/ {chap_total}");
            let vol_slash = format!("/ {vol_total}");
            let slash_w = theme::text_width(&chap_slash, sub, window, cx)
                .max(theme::text_width(&vol_slash, sub, window, cx));
            let mut rows = div().flex().flex_col().gap(px(1.));
            for (is_chap, label, value, total) in [
                (true, "Chap.", item.chap_status, chap_slash),
                (false, "Vol.", item.vol_status, vol_slash),
            ] {
                rows = rows.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(4.))
                        .text_size(sub)
                        // The field keeps its default ink inside the coloured row.
                        .text_color(ep_line)
                        .child(
                            div()
                                .flex_none()
                                .w(label_w)
                                .whitespace_nowrap()
                                .child(label),
                        )
                        .child(self.book_count_field(
                            subject_id, is_chap, value, count_w, sub, false, window, cx,
                        ))
                        .child(
                            div()
                                .flex_none()
                                .w(slash_w)
                                .whitespace_nowrap()
                                .child(total),
                        )
                        .child(self.step_button(subject_id, is_chap, ep_line, cx)),
                );
            }
            info = info.child(rows);
        }

        // Show the full next episode text in a tooltip only when clipped.
        let next_label: SharedString = if has_next {
            next_desc.into()
        } else {
            theme::label("pages.progress.watchedDone").into()
        };
        let next_tip = next_label.clone();
        // Always name the icon action on hover.
        let heart_tip = theme::label("pages.progress.collectTip");

        // Preserve the button footprint while busy.
        let mark_busy = || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .w(px(m.btn_h))
                .h(px(m.btn_h))
                .child(crate::widgets::card_spinner(m.btn_h < 28.))
        };

        let bottom = div().flex().items_end().justify_between().w_full().child(
            // Keep both buttons the same height and the icon button square.
            heart_button(&p, ep_pink)
                .dispatch_on(Action::EditCollectionOpen(subject_id), cx)
                .h(px(m.btn_h))
                .w(px(m.btn_h))
                .tooltip(move |window, cx| crate::widgets::tooltip(heart_tip.clone(), window, cx)),
        );
        let bottom = if is_book {
            if item.is_updating {
                bottom.child(mark_busy())
            } else {
                bottom.child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(m.btn_h))
                        .text_size(sub)
                        .font_weight(theme::LABEL_WEIGHT)
                        .text_color(ep_line)
                        // Change only the background on hover to preserve the broadcast
                        // color.
                        .rounded(px(4.))
                        .px(px(8.))
                        .hover(move |s| s.bg(p.hover))
                        // Submit both drafts in one request without opening the card.
                        .id(crate::widgets::unique_id(format!(
                            "book-update-{subject_id}"
                        )))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.book_count_commit(subject_id, window, cx);
                        }))
                        // Same clip wrapper as the EP line: an ellipsis, not a
                        // hard clip, should the label ever outgrow the button.
                        .child(clip_line().child(theme::label("pages.progress.update"))),
                )
            }
        } else if item.is_updating {
            bottom.child(mark_busy())
        } else {
            // The line's clip budget: the row less the ♥ square and the
            // button's `Padding="8,3"` horizontal pair (the label shrinks
            // into the right-hand button).
            let ep_text_w = (text_w - m.btn_h - 16.).max(0.);
            let truncated =
                line_truncated(&next_label, sub, theme::LABEL_WEIGHT, ep_text_w, window, cx);
            let ep_button = div()
                // Allow this flex child to shrink before applying the ellipsis.
                .flex()
                .items_center()
                .h(px(m.btn_h))
                .flex_shrink(1.)
                .min_w(px(0.))
                .text_size(sub)
                .font_weight(theme::LABEL_WEIGHT)
                .text_color(ep_line)
                .rounded(px(4.))
                .px(px(8.))
                .hover(move |s| s.bg(p.hover))
                .dispatch_on(Action::MarkNextEp(subject_id), cx);
            // Reveal the full chapter line only when clipped.
            let ep_button = if truncated {
                ep_button.tooltip(move |window, cx| {
                    crate::widgets::wrapping_tooltip(
                        next_tip.clone(),
                        px(crate::widgets::WRAP_WIDTH),
                        window,
                        cx,
                    )
                })
            } else {
                ep_button
            };
            bottom.child(ep_button.child(clip_line().text_right().child(next_label)))
        };
        // Let taller content grow the card without reserving a fixed gap.
        info = info.child(div().flex_1()).child(bottom);

        adaptive_card(card_w, m)
            .child(cover_slot)
            .child(info)
            .id(("progress-card", subject_id as usize))
            .on_click(cx.listener(move |this, _, _, cx| {
                // Through the dispatch bridge: the page entrance
                // choreography arms there (`frontend/mod.rs::dispatch`).
                this.dispatch(Action::OpenSubject(subject_id), cx);
            }))
            // Reserve the context menu for broadcast sites. Use the star for collection
            // status.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let pos = event.position;
                    let effects = reduce(
                        &mut this.app,
                        Action::OpenProgressSitesMenu(pos.x.as_f32(), pos.y.as_f32(), subject_id),
                    );
                    this.run_effects(effects, cx);
                }),
            )
            .into_any_element()
    }

    /// A click saves one increment without auto-repeat. Only `book_count_commit` reads both
    /// drafts.
    fn step_button(
        &self,
        subject_id: i64,
        is_chap: bool,
        tint: Hsla,
        cx: &mut Context<Self>,
    ) -> gpui_kit::base::Button {
        let p = self.palette();
        gpui_kit::base::Button::new(crate::widgets::unique_id(format!(
            "book-step-{subject_id}-{is_chap}"
        )))
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(24.))
        .h(px(26.))
        .rounded(px(4.))
        .text_color(tint)
        .hover(move |s| s.bg(p.hover))
        .active(move |s| s.bg(p.press))
        // The glyph is an icon at its fixed slot size (a bare `IconName`
        // renders at the inherited text size), as `widgets::spin` draws it.
        .child(gpui_kit::component::Icon::new(STEP_ADD).size(px(14.)))
        .accessibility_label("+")
        .on_click(cx.listener(move |this, _, window, cx| {
            // A step button inside a card must not open the card.
            cx.stop_propagation();
            this.book_count_mark(subject_id, is_chap, window, cx);
        }))
    }
}
