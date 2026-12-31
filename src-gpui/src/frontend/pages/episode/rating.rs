//! The rating block of the episode page: score, vote count, score label and
//! the histogram of the votes (the collection spread rides the header's
//! bottom line in `episode/mod.rs`).

use super::*;

impl View {
    /// The right-aligned rating block with its histogram.
    pub(super) fn episode_rating(
        &self,
        subject: &SubjectLarge,
        e: bangumi_view_logic::layout::EpisodeMetrics,
    ) -> Div {
        let p = self.palette();
        // Use a dash and no description for an unrated subject. The vote count comes from
        // Rating.Total.
        let rating = subject.rating.clone();
        // Reserve the ten-column histogram for the widest layout.
        let mut hist = div().flex().items_end().gap(px(8.));
        if e.histogram {
            let total = rating
                .count
                .descending()
                .iter()
                .map(|(_, c)| *c)
                .sum::<i64>()
                .max(1) as f32;
            for (score, count) in rating.count.descending() {
                let fill_h = count as f32 / total * 100.;
                hist = hist.child(
                    div()
                        // Keep the two-digit tick from widening the first column.
                        .w(px(10.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .w_full()
                                .h(px(100.))
                                .flex()
                                .items_end()
                                .rounded(px(2.))
                                .bg(p.card)
                                .child(div().w_full().h(px(fill_h)).rounded(px(2.)).bg(p.muted)),
                        )
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_center()
                                .text_size(theme::micro())
                                .text_color(p.muted)
                                .child(score.to_string()),
                        ),
                );
            }
        }
        // Align the score group along its bottom edge while keeping the vote count on the
        // score baseline.
        div()
            .flex()
            .flex_none()
            .max_w_full()
            .flex_wrap()
            .justify_end()
            .items_end()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .items_baseline()
                    .mb(px(e.score_bottom_gap))
                    .gap(px(5.))
                    .child(
                        // Center both lines in a block as wide as the longer one.
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(theme::text_size(e.score))
                                    .font_weight(theme::LABEL_WEIGHT)
                                    .text_color(p.accent)
                                    .child(format::score_text(rating.score)),
                            )
                            .child(
                                div()
                                    .text_size(theme::text_size(e.score_desc))
                                    .when(
                                        e.score_desc
                                            == bangumi_view_logic::layout::TextSize::Subtitle,
                                        |d| d.font_weight(theme::LABEL_WEIGHT),
                                    )
                                    .text_color(p.accent)
                                    .child(format::rate_desc(rating.score.round() as i64)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme::text_size(e.count))
                            .text_color(p.muted)
                            .child(format::rating_total(rating.total)),
                    ),
            )
            .when(e.histogram, |d| {
                d.child(div().flex().flex_col().items_end().child(hist))
            })
    }
}
