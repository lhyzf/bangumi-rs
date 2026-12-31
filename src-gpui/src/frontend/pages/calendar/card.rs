//! Calendar cards give the full text width to the titles. The status overlay leaves the
//! rating baseline and card height unchanged.

use super::*;

impl View {
    /// One card of a weekday group's grid.
    pub(super) fn calendar_card(
        &mut self,
        item: &SubjectForCalendar,
        card_w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let subject_id = item.base.id;
        let m = self.card_metrics_now();
        // Trim names to a single line across the available width beside the cover.
        let text_w = bangumi_view_logic::layout::card_text_width(card_w, m);
        let mut info = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            // Use the cover height as a minimum so a taller text stack can grow the card.
            .min_h(px(m.cover_h))
            // Use default line boxes and reveal clipped titles in a tooltip.
            .child(
                ellipsized_line(
                    item.base.display_name(),
                    theme::text_size(m.title),
                    theme::LABEL_WEIGHT,
                    text_w,
                    window,
                    cx,
                )
                .text_color(p.accent),
            );
        // Show a subtitle only when the translated title occupies the first row.
        let subtitle = if item.base.name_cn.is_empty() {
            ""
        } else {
            &item.base.name
        };
        let subtitle =
            if self.app.calendar.order != bangumi_view_logic::calendar::CalendarOrder::Weekday {
                let day = bangumi_view_logic::calendar::weekday_name(item.base.air_weekday);
                if subtitle.is_empty() {
                    day
                } else {
                    format!("{day} · {subtitle}")
                }
            } else {
                subtitle.to_owned()
            };
        if !subtitle.is_empty() {
            info = info.child(
                ellipsized_line(
                    subtitle,
                    theme::text_size(m.sub),
                    gpui_kit::FontWeight::NORMAL,
                    text_w,
                    window,
                    cx,
                )
                .text_color(p.muted),
            );
        }

        // Align the score and vote count along their bottom edges. Hide both without a
        // rating.
        let score_line = div()
            .flex()
            .flex_none()
            .items_end()
            .gap(px(6.))
            .child(
                div()
                    .text_size(theme::text_size(m.title))
                    .font_weight(theme::LABEL_WEIGHT)
                    .text_color(p.accent)
                    .child(format::score_text(item.rating.score)),
            )
            .child(
                div()
                    .text_size(theme::text_size(m.sub))
                    .text_color(p.muted)
                    .child(format::rating_total(item.rating.total)),
            );

        // Keep the watching count and rank on one line.
        let mut watching = theme::counted("pages.calendar.watching", item.collection.doing, &[]);
        if item.rank != 0 {
            watching.push_str(&format!("  #{}", item.rank));
        }
        let bottom_line = ellipsized_line(
            watching,
            theme::text_size(m.sub),
            gpui_kit::FontWeight::NORMAL,
            text_w,
            window,
            cx,
        )
        .text_color(p.muted)
        .text_right();

        // Anchor the pill below the subtitle without reserving space. Clicks still bubble
        // to the card.
        let mut below = div().relative().flex().flex_col().flex_1().w_full();
        if let Some(status) = item.status {
            below = below.child(div().absolute().top_0().left_0().child(status_pill(
                &p,
                bangumi_view_logic::domain::label(
                    bangumi_view_logic::domain::collection_status_key(
                        status,
                        bangumi_core::models::SubjectType::Anime,
                    ),
                ),
                p.status_color(status),
                m,
            )));
        }
        // Anchor both rows at the bottom right. A taller block still grows the card.
        let bottom = div()
            .flex()
            .flex_col()
            .w_full()
            .items_end()
            .child(score_line)
            .child(bottom_line);
        below = below.child(div().flex_1()).child(bottom);
        info = info.child(below);

        adaptive_card(card_w, m)
            .relative()
            .child(cover(&item.base.images.common, m.cover, m.cover_h))
            .child(info)
            .id(SharedString::from(unique_id(format!(
                "cal-card-{}-{subject_id}",
                item.base.air_weekday
            ))))
            .on_click(cx.listener(move |this, _, _, cx| {
                // Through the dispatch bridge: the page entrance
                // choreography arms there (`frontend/mod.rs::dispatch`).
                this.dispatch(Action::OpenSubject(subject_id), cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let pos = event.position;
                    let effects = reduce(
                        &mut this.app,
                        Action::OpenCollectionMenu(pos.x.as_f32(), pos.y.as_f32(), subject_id),
                    );
                    this.run_effects(effects, cx);
                }),
            )
            .into_any_element()
    }
}
