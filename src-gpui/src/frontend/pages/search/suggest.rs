//! Show up to ten suggestions and cap the popup width to fit the available space.

use super::*;

impl View {
    /// Use the shared Argus popup surface. Selecting a name fills the query and submits it.
    /// The search box bounds the available width.
    pub(super) fn search_suggestions(
        &mut self,
        suggestions: Vec<String>,
        field_w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let names: Vec<String> = suggestions.into_iter().take(10).collect();
        // Size to the rows and constrain to the field again at layout time.
        let body = theme::body();
        let row_widths: Vec<f32> = names
            .iter()
            .map(|name| f32::from(theme::text_width(name, body, window, cx).ceil()))
            .collect();
        let drop_w = bangumi_view_logic::menu_layout::flyout_width(&row_widths, 320., field_w);
        let mut drop = crate::widgets::flyout_face(
            div()
                .absolute()
                // The flyout's parent is the page's content box, which now
                // starts at the column's edge: the pinned search row sits
                // 12 px in and 12 px down (its own page margin), so the
                // drop-down carries the same offset to stay under the field.
                .top(px(52.))
                .left(px(bangumi_view_logic::layout::PAGE_GUTTER))
                .w(px(drop_w))
                .max_w_full()
                .flex()
                .flex_col()
                .py(px(4.)),
            &p,
        )
        .swallow();
        for (idx, name) in names.into_iter().enumerate() {
            let fill = Action::SearchText(name.clone());
            let submit = Action::SearchSubmit;
            // The menu-row language (Argus `menus.rs:1292-1329`): 30 px
            // rows, the shared item inset, a 4 px radius on hover.
            drop = drop.child(
                div()
                    .id(("suggestion", idx))
                    .flex()
                    .items_center()
                    .h(px(bangumi_view_logic::menu_layout::ROW))
                    .px(px(bangumi_view_logic::menu_layout::ITEM_PAD_X))
                    .rounded(px(4.))
                    .text_color(p.ink)
                    .hover(move |s| s.bg(p.hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        // Clicking a suggestion fills the input first.
                        let text = fill.clone();
                        if let Action::SearchText(value) = &text {
                            this.search_input.update(cx, |state, cx| {
                                state.set_value(value.clone(), window, cx);
                            });
                        }
                        let effects = reduce(&mut this.app, text);
                        this.run_effects(effects, cx);
                        let effects = reduce(&mut this.app, submit.clone());
                        this.run_effects(effects, cx);
                    }))
                    // Subtract both item insets before truncating the name.
                    .child(
                        div()
                            .min_w(px(0.))
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(name),
                    ),
            );
        }
        drop.into_any_element()
    }
}
