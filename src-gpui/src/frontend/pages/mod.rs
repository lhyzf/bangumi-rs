//! Page renderers, shared grid helpers and view context.

use crate::actions::Action;
use crate::frontend::View;
use crate::reduce::reduce;
use crate::state::{CollectionEdit, ModalKind};
use crate::theme;
use crate::widgets::*;
use bangumi_core::models::*;
use bangumi_view_logic::format;
use bangumi_view_logic::layout::{
    card_column_width_morph, card_metrics, episode_metrics, wrap_item_width_morph,
};
use bangumi_view_logic::prefs::{
    DATA_INTERVAL_DEFAULT, DATA_INTERVAL_MAX, DATA_INTERVAL_MIN, FONT_SIZE_DEFAULT, FONT_SIZE_MAX,
    FONT_SIZE_MIN,
};
use bangumi_view_logic::search::SearchCategory;
use bangumi_view_logic::watch::{EpColor, WatchProgress, trim_sort};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::*;

mod about;
pub mod calendar;
mod collection;
mod detail;
mod dialogs;
mod episode;
mod grid;
mod login;
mod progress;
mod search;
pub mod section_rail;
mod settings;
mod user;

pub use collection::CollectionZoom;
pub use grid::{adaptive_card, adaptive_grid, clip_line, ellipsized_line, line_truncated};

impl View {
    /// Leave the localized hint in flow so short windows shrink the illustration first.
    fn empty_list(&self, text: String) -> AnyElement {
        let nav_w = self
            .nav_morph_draw
            .unwrap_or_else(|| self.nav_current_width());
        let (w, h) = bangumi_view_logic::layout::empty_image_slot(self.app.window_size.0, nav_w);
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .gap(px(8.))
            .text_color(self.palette().faint)
            .child(
                img(crate::assets::artwork::EMPTY)
                    .w(px(w))
                    .max_w_full()
                    .h(px(h))
                    .min_h_0()
                    .flex_shrink(1.)
                    .object_fit(ObjectFit::Contain),
            )
            .child(div().w_full().flex_shrink_0().text_center().child(text))
            .into_any_element()
    }

    /// Choose the narrow template below 420 px after subtracting the target sidebar width.
    /// Hold that choice throughout the sidebar animation.
    pub(super) fn card_metrics_now(&self) -> bangumi_view_logic::layout::CardMetrics {
        let nav_w = self.nav_current_width();
        card_metrics(
            self.app.window_size.0,
            nav_w,
            self.app.prefs.cover_shape_portrait(),
        )
    }
}
