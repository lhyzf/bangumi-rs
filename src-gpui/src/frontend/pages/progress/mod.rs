//! 进度

use super::*;

mod card;
mod input;

impl View {
    pub fn progress_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        if !self.app.is_login() {
            return empty_hint(&p, theme::label("pages.progress.needLogin")).into_any_element();
        }
        if self.app.progress.loading && self.app.progress.items.is_empty() {
            return loading_hint(&p, theme::label("pages.progress.loading")).into_any_element();
        }

        let nav_w = self.nav_current_width();
        let card_w = card_column_width_morph(
            self.app.window_size.0,
            nav_w,
            self.nav_morph_draw.unwrap_or(nav_w),
        );
        // Animate cards by subject ID using Argus flip.rs and cpu_motion.rs. Small
        // additions enter in sequence, large batches appear together, and the empty hint
        // waits for the last exit.
        // The category selector reuses the collection toolbar control. It filters loaded
        // items in page memory without fetching data or changing the counter drafts.
        let filter = self.app.progress.filter;
        let items = bangumi_view_logic::watch::filter_watch_progress(
            self.app.progress.items.as_slice(),
            filter,
        )
        .into_iter()
        .map(|item| (item.subject_id.to_string(), item))
        .collect();
        let built = self.lists.progress.sync(items, cx.reduce_motion());
        if built.is_empty() {
            return if self.app.progress.loading {
                loading_hint(&p, theme::label("pages.progress.loading")).into_any_element()
            } else {
                self.empty_list(theme::label("pages.progress.empty"))
            };
        }
        let mut grid = self.lists.progress.container(adaptive_grid());
        for (rank, entry) in built.into_iter().enumerate() {
            let card = self.progress_card(&entry.value, card_w, window, cx);
            grid = grid.child(if entry.ghost {
                self.lists.progress.ghost(&entry.key, rank, card, cx)
            } else {
                self.lists.progress.item(&entry.key, rank, card, cx)
            });
        }
        div()
            .flex()
            .flex_col()
            .p(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .pb(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .w_full()
            .child(grid)
            .into_any_element()
    }
}
