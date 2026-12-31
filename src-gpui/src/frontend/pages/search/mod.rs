//! 搜索

use super::*;

mod suggest;

/// Start fetching within one card of the end.
const AUTO_LOAD_PREFETCH: f32 = 200.;

impl View {
    pub fn search_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        // The page bar owns the category picker. Suggestions stay with the input.

        let nav_w = self.nav_current_width();
        let card_w = card_column_width_morph(
            self.app.window_size.0,
            nav_w,
            self.nav_morph_draw.unwrap_or(nav_w),
        );
        // Match the suggestion panel to the field after reserving space for
        // the animated side rail, both page gutters, the gap and the search button.
        let field_w = self.app.window_size.0
            - self.nav_morph_draw.unwrap_or(nav_w)
            - 2. * bangumi_view_logic::layout::PAGE_GUTTER
            - 8.
            - 32.;

        let suggestions = self.app.search.suggestions.clone();
        // Edits reopen suggestions even with results on screen. A selection closes them
        // immediately, before the next response arrives.
        let show_suggestions = self.app.search.suggestions_open
            && !suggestions.is_empty()
            && !self.app.search.text.trim().is_empty();
        let search_box = div().relative().flex_1().min_w(px(0.));
        // The search button shares its submit action with the input's Enter handler.
        let query_state = self.search_input.clone();
        // Match the Argus layout.rs tab controls to the 32 px input.
        let query_button = crate::widgets::icon_button(&p, crate::widgets::SEARCH_GLYPH, false)
            .named(&theme::label("common.search"))
            .build_with(crate::widgets::unique_id("btn-search-query"), cx)
            .on_click(cx.listener(move |this, _, window, cx| {
                // A press here is not one in whatever lies under the button.
                cx.stop_propagation();
                // Keep the query editable after submission.
                query_state.read(cx).focus_handle(cx).focus(window, cx);
                this.dispatch(Action::SearchSubmit, cx);
            }));
        let search_box = search_box.child(div().w_full().child(crate::widgets::text_field(
            &self.search_input,
            crate::widgets::input(&self.search_input).cleanable(true),
            theme::label("pages.search.placeholder"),
            true,
            window,
            cx,
        )));
        // Field (the remaining width) + query button right beside it: the
        // shared field+action row gap of 8 (Argus `featured.rs:254-277`).
        let search_row = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(search_box)
            .child(query_button);

        let page = self.app.search.page().clone();
        // Count loaded rows per tab. Preserve the header height while another page loads.
        let count_text = if page.items.is_empty() {
            String::from(" ")
        } else {
            theme::counted("pages.search.resultCount", page.items.len() as i64, &[])
        };

        // Crossfade type changes and stagger only the newly appended cards.
        let crossfade = self
            .lists
            .search_fade
            .sample(self.app.search.category as u64, cx);
        if !crossfade.done() {
            crate::widgets::flip_frame_soon();
        }
        let items = page
            .items
            .iter()
            .map(|item| (item.base.id.to_string(), item.clone()))
            .collect();
        let built = self.lists.search.sync(items, cx.reduce_motion());
        if crossfade.incoming < 1. {
            self.lists.search.prime(&built);
        }
        let mut grid = self.lists.search.container(adaptive_grid());
        // Search results keep compact titles in both card templates.
        let m = self.card_metrics_now();
        // The card rows' one-line clip width (the tooltip's truncation
        // check reads the same number the layout leaves).
        let text_w = bangumi_view_logic::layout::card_text_width(card_w, m);
        for (rank, entry) in built.iter().enumerate() {
            let item = &entry.value;
            let subject_id = item.base.id;
            // Use the same single-line truncation and hover hints as the other grids.
            let mut info = div().flex().flex_col().min_w(px(0.)).child(
                ellipsized_line(
                    item.base.display_name(),
                    theme::subtitle(),
                    theme::LABEL_WEIGHT,
                    text_w,
                    window,
                    cx,
                )
                .text_color(p.accent),
            );
            if !item.base.name_cn.is_empty() && item.base.name_cn != item.base.name {
                info = info.child(
                    ellipsized_line(
                        item.base.name.clone(),
                        theme::text_size(m.sub),
                        gpui_kit::FontWeight::NORMAL,
                        text_w,
                        window,
                        cx,
                    )
                    .text_color(p.muted),
                );
            }
            if self.app.search.category == SearchCategory::All {
                info = info.child(
                    // Include the subject type when showing mixed results.
                    ellipsized_line(
                        theme::label(bangumi_view_logic::domain::subject_type_key(
                            item.base.subject_type(),
                        )),
                        theme::text_size(m.sub),
                        gpui_kit::FontWeight::NORMAL,
                        text_w,
                        window,
                        cx,
                    )
                    .text_color(p.faint),
                );
            }
            if let Some(status) = item.status {
                info = info.child(div().flex().child(status_pill(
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
            let card = adaptive_card(card_w, m)
                .child(cover(&item.base.images.common, m.cover, m.cover_h))
                .child(info)
                .id(("search-card", subject_id as usize))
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
                );
            grid = grid.child(if entry.ghost {
                self.lists.search.ghost(&entry.key, rank, card, cx)
            } else {
                self.lists.search.item(&entry.key, rank, card, cx)
            });
        }
        if crossfade.incoming < 1. {
            grid = grid.paint_transform(crossfade.in_transform());
        }

        // Use the footer to signal loading, completion or a retry.
        let status_text = self.app.search.page().status_text();
        let footer = div()
            .flex()
            // The scroll column is a flex column of fixed viewport height:
            // without `flex_none` this band — its content clipped by
            // `overflow_hidden`, so its automatic minimum height is 0 — is
            // shrunk away as soon as the grid overflows. The footer (loading
            // / no-more line) then sits past the scroll range and is never
            // seen; the grid alone defines the scrollable content.
            .flex_none()
            .justify_center()
            .items_center()
            .mt(px(20.))
            .mb(px(20.))
            .h(px(30.))
            .overflow_hidden()
            .text_size(theme::subtitle())
            .text_color(p.muted)
            .child(if status_text.is_empty() {
                String::from(" ")
            } else {
                status_text
            });

        // History restores each results grid independently.
        let scroll = self.page_scroll();
        // Load near the end until the grid fills or results run out. After a failure,
        // require another scroll before retrying.
        // Scroll geometry is measured in prepaint. When the row count changes, wait one
        // frame before probing to avoid fetching against the shorter grid.
        let viewport_h = scroll.bounds().size.height.as_f32();
        let rows_now = self.app.search.page().items.len();
        if rows_now != self.search_probe_rows {
            self.search_probe_rows = rows_now;
            window.request_animation_frame();
        } else if viewport_h > 0. {
            let content_h = scroll.max_offset().y.as_f32() + viewport_h;
            let scrolled = -scroll.offset().y.as_f32();
            if scrolled != self.search_last_scroll {
                self.search_more_armed = true;
            }
            self.search_last_scroll = scrolled;
            let near = bangumi_view_logic::search::near_bottom(
                content_h,
                viewport_h,
                scrolled,
                AUTO_LOAD_PREFETCH,
            );
            if self
                .app
                .search
                .page()
                .wants_more(near, self.search_more_armed)
                && !self.search_more_pending
            {
                self.search_more_pending = true;
                cx.on_next_frame(window, |this, _window, cx| {
                    this.search_more_pending = false;
                    this.search_more_armed = false;
                    this.dispatch(Action::SearchLoadMore, cx);
                });
            }
        }

        // Pin the search input and counts while only the results scroll.
        let mut content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .relative()
            // The page's 12 px side margin and 8 px bottom padding belong
            // to the pinned rows and the scroll container (not to this
            // outer box): the scroller therefore spans the column's full
            // width and its bar rides the window's right edge, in the
            // schedule's same mounting (`pages/calendar/mod.rs`) — no
            // overlay over the result cards.
            .child(
                div()
                    .w_full()
                    .px(px(bangumi_view_logic::layout::PAGE_GUTTER))
                    .pt(px(bangumi_view_logic::layout::PAGE_GUTTER))
                    .child(search_row)
                    .child(
                        div()
                            .mt(px(14.))
                            .text_size(theme::subtitle())
                            .text_color(p.muted)
                            .child(count_text),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .id("search-results")
                            .h_full()
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            // The schedule's content padding: the 12 px
                            // side margin stays inside the viewport so the
                            // bar beside it lies over the margin, not the
                            // cards.
                            .px(px(bangumi_view_logic::layout::PAGE_GUTTER))
                            .pb(px(bangumi_view_logic::layout::PAGE_GUTTER))
                            // A scroll gesture re-arms the parked auto-load
                            // even where the offset cannot move (already at
                            // the end: "to the bottom again" is the retry
                            // gesture).
                            .on_scroll(cx.listener(|this, _, _, cx| {
                                this.search_more_armed = true;
                                cx.notify();
                            }))
                            .child(grid)
                            .child(footer),
                    )
                    // The self-drawn bar over the column's right edge
                    // (`widgets/scrollbar.rs`).
                    .child(scrollbar("search-results", &scroll, &p, cx)),
            );
        if show_suggestions {
            // The suggestions are an in-page flyout: the shared popup face
            // (Argus `docs/design/window.md`, `widgets.rs:1684-1690`). It is
            // attached LAST so it paints above the count line and the result
            // grid (tree order is paint order in gpui). Its `top`/`left`
            // resolve against this unpadded content box, so they carry the
            // pinned row's own 12 px page margin (see `suggest.rs`) to stay
            // anchored under the field.
            content = content.child(self.search_suggestions(suggestions, field_w, window, cx));
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            // A page that owns its scrolling fills the column's viewport
            // (`frontend/mod.rs::page_owns_scroll`).
            .h_full()
            .min_h(px(0.))
            .child(content)
            .into_any_element()
    }
}
