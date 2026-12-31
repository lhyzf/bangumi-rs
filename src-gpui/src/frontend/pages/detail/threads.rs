//! Blog and topic rows. Keep counts outside translated labels so they can
//! be styled independently without parsing localized text.

use super::*;

impl View {
    /// Blog rows keyed by ID to preserve list state across updates.
    pub(super) fn detail_blogs(&self, blogs: &[Blog], cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        self.lists
            .blogs
            .reset_on(self.app.episode.subject_id as u64);
        let items = blogs
            .iter()
            .map(|b| (b.id.to_string(), b.clone()))
            .collect();
        self.lists.blogs.sync(items, cx.reduce_motion());
        let mut rows = self.lists.blogs.container(div().flex().flex_col());
        for (rank, b) in blogs.iter().enumerate() {
            let key = b.id.to_string();
            let url = b.url.clone();
            let entry = div()
                .id(format!("blog-{}", b.id))
                .flex()
                .flex_col()
                // Row padding provides all separation between consecutive entries.
                .p(px(5.))
                // The hover face is the template panel's own (`Padding="5"`
                // `CornerRadius="2"` + `ListViewItemBackgroundPointerOver`).
                .rounded(px(2.))
                .hover(move |s| s.bg(p.hover))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let effects = reduce(&mut this.app, Action::OpenAirSite(url.clone()));
                    this.run_effects(effects, cx);
                }))
                .child(
                    // Align the nickname and date with the top of the avatar.
                    div()
                        .flex()
                        .items_start()
                        .child(
                            div()
                                .flex_none()
                                .mr(px(5.))
                                .mb(px(5.))
                                .child(portrait(&b.user.avatar.small, 32.)),
                        )
                        .child(
                            div()
                                .mt(px(-3.))
                                .min_w(px(0.))
                                .text_size(theme::content())
                                .child(div().text_color(p.ink).child(b.user.nickname.clone()))
                                .child(
                                    // Keep the date and highlighted reply count together.
                                    div()
                                        .flex()
                                        .items_baseline()
                                        .text_size(theme::content())
                                        .child(div().text_color(p.muted).child(b.dateline.clone()))
                                        .child(
                                            div()
                                                .text_color(p.danger)
                                                .child(format!("(+{})", b.replies)),
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .pb(px(3.))
                        .text_size(theme::subtitle())
                        .font_weight(theme::LABEL_WEIGHT)
                        .text_color(p.link)
                        .child(b.title.clone()),
                )
                .child(
                    div()
                        .w_full()
                        .text_size(theme::content())
                        .text_color(p.ink)
                        .child(b.summary.clone()),
                );
            rows = rows.child(self.lists.blogs.item(&key, rank, entry, cx));
        }
        rows
    }

    /// The "讨论版" rows: title, author and time, last reply on the right —
    /// entering with the page's data (keyed by `topic_id`).
    pub(super) fn detail_topics(&self, topics: &[Topic], cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        self.lists
            .topics
            .reset_on(self.app.episode.subject_id as u64);
        let items = topics
            .iter()
            .map(|t| (t.id.to_string(), t.clone()))
            .collect();
        self.lists.topics.sync(items, cx.reduce_motion());
        let mut rows = self.lists.topics.container(div().flex().flex_col());
        for (rank, t) in topics.iter().enumerate() {
            let key = t.id.to_string();
            let url = t.url.clone();
            let entry = div()
                .id(format!("topic-{}", t.id))
                .flex()
                .flex_col()
                // Same 5 px item padding as the blog rows above.
                .p(px(5.))
                // The hover face is the template panel's own.
                .rounded(px(2.))
                .hover(move |s| s.bg(p.hover))
                // A discussion row jumps to the topic page (the
                // discussion link takes the pointer cursor).
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let effects = reduce(&mut this.app, Action::OpenAirSite(url.clone()));
                    this.run_effects(effects, cx);
                }))
                .child(
                    div()
                        .w_full()
                        .pb(px(3.))
                        .text_size(theme::subtitle())
                        .font_weight(theme::LABEL_WEIGHT)
                        .text_color(p.link)
                        .child(t.title.clone()),
                )
                .child(
                    div()
                        .flex()
                        .w_full()
                        .min_w(px(0.))
                        .items_baseline()
                        .child(
                            // Allow the author and posting time their natural width up to
                            // the row limit.
                            div()
                                .flex()
                                .flex_shrink_0()
                                .max_w_full()
                                .min_w(px(0.))
                                .items_baseline()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .min_w(px(0.))
                                        .truncate()
                                        .text_size(theme::content())
                                        .text_color(p.ink)
                                        .child(t.user.nickname.clone()),
                                )
                                .child(
                                    div()
                                        .min_w(px(0.))
                                        .truncate()
                                        .text_size(theme::content())
                                        .text_color(p.muted)
                                        .child(format::format_js_datetime(t.timestamp)),
                                ),
                        )
                        .child(
                            // Trim the last reply and count together in the remaining
                            // space.
                            {
                                let label = bangumi_core::tr!(
                                    "pages.detail.lastReply",
                                    time = format::format_js_datetime(t.lastpost),
                                );
                                let count = format!("(+{})", t.replies);
                                let mut label_run =
                                    theme::text_run(&label, gpui_kit::FontWeight::NORMAL, cx);
                                label_run.color = p.muted;
                                let mut count_run =
                                    theme::text_run(&count, gpui_kit::FontWeight::NORMAL, cx);
                                count_run.color = p.danger;
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_right()
                                    .text_size(theme::content())
                                    .text_color(p.muted)
                                    .child(
                                        gpui_kit::gpui::StyledText::new(format!("{label}{count}"))
                                            .with_runs(vec![label_run, count_run]),
                                    )
                            },
                        ),
                );
            rows = rows.child(self.lists.topics.item(&key, rank, entry, cx));
        }
        rows
    }
}
