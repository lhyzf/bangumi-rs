//! Stretch the cover and name column with the grid. Hover changes only the card border.

use super::*;

impl View {
    /// One card of a collection group's grid.
    pub(super) fn collection_card(
        &mut self,
        item: &SubjectBaseE,
        card_w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let subject_id = item.subject_id;
        let m = self.card_metrics_now();
        // The names' one-line clip width: the card's `Padding="5"`, the
        // cover and its right `Margin` out of the card width.
        let text_w = bangumi_view_logic::layout::card_text_width(card_w, m);
        adaptive_card(card_w, m)
            .child(cover(&item.subject.images.common, m.cover, m.cover_h))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    // Keep both names on one line each and provide tooltips for clipped
                    // text.
                    .child(
                        ellipsized_line(
                            item.subject.display_name(),
                            theme::text_size(m.title),
                            theme::LABEL_WEIGHT,
                            text_w,
                            window,
                            cx,
                        )
                        .text_color(p.accent),
                    )
                    .child(
                        ellipsized_line(
                            item.subject.name.clone(),
                            theme::text_size(m.sub),
                            gpui_kit::FontWeight::NORMAL,
                            text_w,
                            window,
                            cx,
                        )
                        .text_color(p.muted),
                    ),
            )
            .id(("collect-card", subject_id as usize))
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
