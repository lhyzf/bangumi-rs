//! 章节

use super::*;
use std::cell::Cell;
use std::rc::Rc;

mod book;
mod command_bar;
mod rating;
mod tiles;

/// The episode page's header, clipped to the frame's sticky-heading clip
/// line when the tile groups are in play: the header scrolls under a pinned
/// group heading and must not paint there. The book branch (no sticky
/// headings) passes `None` and keeps its header unclipped.
fn episode_header_clip(child: impl IntoElement, line: &Option<Rc<Cell<f32>>>) -> AnyElement {
    match line {
        Some(line) => visual_clip_below(child.into_any_element(), line.clone()),
        None => child.into_any_element(),
    }
}

impl View {
    pub fn episode_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let Some(subject) = self.app.episode.subject.clone() else {
            return if self.app.episode.loading {
                loading_hint(&p, theme::label("pages.episode.loading")).into_any_element()
            } else {
                empty_hint(&p, theme::label(self.app.subject_hint())).into_any_element()
            };
        };
        // All subject types share the header. Only books and episodic subjects need a body.
        use bangumi_view_logic::episode::EpisodeForm;
        let form = bangumi_view_logic::episode::form_of(subject.base.subject_type());

        // Support both drag selection and per-field copy menus
        // (`widgets/copy.rs`, following Argus `details.rs` and `menus.rs`).
        use crate::actions::{CopyMenu, CopyRow};
        // Cached and freshly loaded subjects share the same title fallback.
        let display_name = self.app.detail.name.clone();
        let original_name = subject.base.name.clone();
        // The cover, typography and histogram all follow the same width tier.
        let nav_w = self.nav_current_width();
        let e = episode_metrics(self.app.window_size.0, nav_w);
        let mut title_rows = vec![CopyRow::new(
            bangumi_core::tr!("actions.copyWhat.title"),
            display_name.clone(),
        )];
        if !original_name.is_empty() && original_name != display_name {
            title_rows.push(CopyRow::new(
                bangumi_core::tr!("actions.copyWhat.original"),
                original_name,
            ));
        }
        let weekday = bangumi_view_logic::domain::label(bangumi_view_logic::domain::weekday_key(
            subject.base.air_weekday,
        ));
        let title = (!display_name.trim().is_empty()).then(|| {
            crate::widgets::copyable(
                "episode-copy-title",
                CopyMenu {
                    all: None,
                    rows: title_rows,
                },
                div()
                    .w_full()
                    .min_w_0()
                    .mb(px(2.))
                    .text_size(theme::text_size(e.title))
                    .font_weight(theme::LABEL_WEIGHT)
                    .text_color(p.accent)
                    .child(crate::widgets::selectable(
                        "episode-title-text",
                        display_name,
                    )),
                cx,
            )
        });
        // The date label depends on whether the subject airs or goes on sale.
        let (date_text, date_label) = match form {
            EpisodeForm::Book => (
                bangumi_core::tr!("pages.episode.saleDate", value = subject.base.air_date),
                bangumi_core::tr!("pages.episode.rowLabel.saleDate"),
            ),
            EpisodeForm::Music => (
                bangumi_core::tr!("pages.episode.releaseDate", value = subject.base.air_date),
                bangumi_core::tr!("pages.episode.rowLabel.releaseDate"),
            ),
            EpisodeForm::Game => (
                bangumi_core::tr!("pages.episode.publishDate", value = subject.base.air_date),
                bangumi_core::tr!("pages.episode.rowLabel.publishDate"),
            ),
            EpisodeForm::Anime => (
                bangumi_core::tr!("pages.episode.startDate", value = subject.base.air_date),
                bangumi_core::tr!("pages.episode.rowLabel.startDate"),
            ),
        };
        let dates = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(crate::widgets::copyable(
                "episode-copy-start",
                CopyMenu {
                    all: None,
                    rows: vec![CopyRow::new(date_label, subject.base.air_date.clone())],
                },
                div()
                    .text_size(theme::text_size(e.air))
                    .text_color(p.muted)
                    .child(crate::widgets::selectable("episode-start-text", date_text)),
                cx,
            ))
            .child({
                // The book/music/game headers keep the date row alone —
                // `BookChapter` / `MusicDisk` / `GameSubject` draw no
                // update-day line at all (only `AnimeEpisode` does).
                if matches!(
                    form,
                    EpisodeForm::Book | EpisodeForm::Music | EpisodeForm::Game
                ) || weekday.is_empty()
                {
                    div().into_any_element()
                } else {
                    crate::widgets::copyable(
                        "episode-copy-updated",
                        CopyMenu {
                            all: None,
                            rows: vec![CopyRow::new(
                                bangumi_core::tr!("pages.episode.rowLabel.updateDay"),
                                weekday.clone(),
                            )],
                        },
                        div()
                            .text_size(theme::text_size(e.air))
                            .text_color(p.muted)
                            .child(crate::widgets::selectable(
                                "episode-updated-text",
                                bangumi_core::tr!("pages.episode.updateDay", value = weekday),
                            )),
                        cx,
                    )
                }
            });

        // The main button opens the displayed site. The chevron lists alternatives.
        let sites = self.app.episode.sites.clone();
        let site_bar = if sites.is_empty() {
            div().into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .child(crate::widgets::site_split_button(&self.app, &p, window, cx))
                .into_any_element()
        };

        let rating_block = self.episode_rating(&subject, e);

        // Align the collection summary and site button with the cover's bottom edge.
        // Reserve the button width before testing for text truncation.
        let collection = subject.collection.clone();
        let collection_text = bangumi_core::tr!(
            "pages.episode.interest",
            wish = collection.wish,
            collect = collection.collect,
            doing = collection.doing,
            onHold = collection.on_hold,
            dropped = collection.dropped
        );
        let site_w = if sites.is_empty() {
            0.
        } else {
            crate::widgets::site_split_button_width(&self.app, window, cx)
        };
        let room = bangumi_view_logic::layout::episode_collection_room(
            self.page_bar_width(window) - 2. * bangumi_view_logic::layout::PAGE_GUTTER,
            e.cover_w,
            e.min_col_w,
            site_w,
        );
        let natural = f32::from(theme::text_width(
            &collection_text,
            theme::text_size(e.collection),
            window,
            cx,
        ));
        let collection_text_div = div()
            .id(crate::widgets::unique_id("episode-collection-line"))
            .mt(px(2.))
            .flex_1()
            .min_w(px(0.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_right()
            .text_size(theme::text_size(e.collection))
            .text_color(p.muted)
            .child(collection_text.clone());
        let collection_text_div = if natural > room {
            let tip: gpui_kit::SharedString = collection_text.into();
            collection_text_div.tooltip(move |window, cx| {
                crate::widgets::wrapping_tooltip(
                    tip.clone(),
                    px(crate::widgets::WRAP_WIDTH),
                    window,
                    cx,
                )
            })
        } else {
            collection_text_div
        };
        let collection_line = div()
            .flex()
            .items_end()
            .flex_none()
            .w_full()
            .child(site_bar)
            .child(collection_text_div);

        // The episode tile groups' sticky headings share one clip line with
        // the page header: the header scrolls under a pinned heading and must
        // not paint there. The book/music/game branches have no sticky
        // headings (the book has one short reading-progress heading), so
        // their header stays unclipped.
        let mut sticky_clip: Option<Rc<Cell<f32>>> = None;
        let page_body = match form {
            EpisodeForm::Book => self.book_chapter_content(&subject, window, cx),
            EpisodeForm::Music | EpisodeForm::Game => div().into_any_element(),
            EpisodeForm::Anime => {
                let line = Rc::new(Cell::new(0.));
                sticky_clip = Some(line.clone());
                self.episode_tiles(window, cx, line).into_any_element()
            }
        };

        div()
            .flex()
            .flex_col()
            // The command bar participates in layout, so the page needs no extra bottom
            // clearance.
            .p(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .pb(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .w_full()
            .child(episode_header_clip(
                // Only the dates share a row with the rating. Let the title use the width
                // above the histogram before wrapping.
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(px(bangumi_view_logic::layout::EPISODE_HEADER_GAP))
                    .child(div().flex_none().child(cover(
                        &subject.base.images.common,
                        e.cover_w,
                        e.cover_h,
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(e.min_col_w))
                            .min_h(px(e.cover_h))
                            .children(title)
                            .child(
                                div()
                                    .flex()
                                    .flex_grow_1()
                                    .flex_wrap()
                                    .justify_end()
                                    .content_stretch()
                                    .gap(px(5.))
                                    .child(dates.flex_1().min_w(px(e.min_col_w)).self_start())
                                    .child(rating_block.self_end()),
                            )
                            .child(collection_line),
                    ),
                &sticky_clip,
            ))
            .child(page_body)
            .into_any_element()
    }
}
