//! 详情

use super::*;

mod people;
mod threads;

/// Keep the detail page's tighter spacing around the shared section style.
fn detail_section_title(p: &theme::Palette, text: impl Into<String>) -> Div {
    div()
        .flex()
        .items_center()
        .mt(px(15.))
        .mb(px(8.))
        .text_size(theme::subtitle())
        .font_weight(theme::LABEL_WEIGHT)
        .text_color(p.accent)
        .child(text.into())
}

impl View {
    pub fn detail_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        // The subject record has not arrived yet: the shared loading state
        // stands in — never the empty one (the flash of
        // 「暂无条目」 was the un-loaded state drawing as empty).
        if self.app.episode.subject.is_none() {
            return if self.app.episode.loading {
                loading_hint(&p, theme::label("pages.episode.loading")).into_any_element()
            } else {
                empty_hint(&p, theme::label(self.app.subject_hint())).into_any_element()
            };
        }
        let d = self.app.detail.clone();
        // The title and info join the window's drag selection and carry their
        // own right-click copy menu (Argus `details.rs:1957
        // selectable()` values + `menus.rs::open_row_menu` copies — the row
        // copy offers the bare value, the aggregate the shown lines).
        use crate::actions::{CopyMenu, CopyRow};
        // The name row always displays the subject's source-language title.
        let show_title = !d.original.trim().is_empty();
        let title_value = d.original.clone();
        let mut title_rows = vec![CopyRow::new(
            bangumi_core::tr!("actions.copyWhat.original"),
            title_value.clone(),
        )];
        if !d.name.is_empty() && d.name != title_value {
            title_rows.push(CopyRow::new(
                bangumi_core::tr!("actions.copyWhat.title"),
                d.name.clone(),
            ));
        }
        let nav_w = self.nav_current_width();
        let item_w = wrap_item_width_morph(
            self.app.window_size.0,
            nav_w,
            self.nav_morph_draw.unwrap_or(nav_w),
            // Keep the gap consistent with detail/people.rs. Each item supplies its own
            // padding, so a second gap would change the number of columns that fit.
            0.,
            260.,
        );
        let mut content = div().flex().flex_col().w_full();
        if show_title {
            // Argus frontend/inline.rs highlights UTF-8 byte ranges in one wrapping run.
            let label = theme::label("pages.detail.nameLabel");
            let title = gpui_kit::base::SelectableText::new(
                "detail-title-text",
                format!("{label}{title_value}"),
            )
            .highlights([(
                0..label.len(),
                gpui_kit::HighlightStyle {
                    color: Some(p.accent),
                    ..Default::default()
                },
            )]);
            content = content.child(crate::widgets::copyable(
                "detail-copy-title",
                CopyMenu {
                    all: None,
                    rows: title_rows,
                },
                div()
                    .w_full()
                    .min_w(px(0.))
                    .text_size(theme::title())
                    .font_weight(theme::LABEL_WEIGHT)
                    .child(title),
                cx,
            ));
        }
        if !d.info.is_empty() {
            content = content
                .child(detail_section_title(&p, theme::label("pages.detail.info")))
                .child(crate::widgets::copyable(
                    "detail-copy-info",
                    CopyMenu {
                        all: Some(CopyRow::new(
                            bangumi_core::tr!("actions.copyWhat.info"),
                            d.info.clone(),
                        )),
                        rows: d
                            .info_rows
                            .iter()
                            .map(|(label, value)| CopyRow::new(label.clone(), value.clone()))
                            .collect(),
                    },
                    div().text_size(theme::content()).text_color(p.ink).child(
                        crate::widgets::selectable("detail-info-text", d.info.clone()),
                    ),
                    cx,
                ));
        }
        // Omit the entire section when the subject has no summary.
        if !d.summary.is_empty() {
            content = content
                .child(detail_section_title(
                    &p,
                    theme::label("pages.detail.summary"),
                ))
                .child(div().text_size(theme::content()).text_color(p.ink).child(
                    crate::widgets::selectable("detail-summary-text", d.summary.clone()),
                ));
        }
        if !d.characters.is_empty() {
            content = content
                .child(detail_section_title(
                    &p,
                    theme::label("pages.detail.characters"),
                ))
                .child(self.detail_characters(&d.characters, item_w, cx));
        }
        if !d.staff.is_empty() {
            content = content
                .child(detail_section_title(&p, theme::label("pages.detail.staff")))
                .child(self.detail_staff(&d.staff, item_w, cx));
        }
        if !d.blogs.is_empty() {
            content = content
                .child(detail_section_title(&p, theme::label("pages.detail.blogs")))
                .child(self.detail_blogs(&d.blogs, cx));
        }
        if !d.topics.is_empty() {
            content = content
                .child(detail_section_title(
                    &p,
                    theme::label("pages.detail.topics"),
                ))
                .child(self.detail_topics(&d.topics, cx));
        }
        div()
            .flex()
            .flex_col()
            .p(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .pb(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .w_full()
            .child(content)
            .into_any_element()
    }
}
