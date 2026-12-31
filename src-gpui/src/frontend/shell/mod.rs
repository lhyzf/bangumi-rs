//! Window chrome: the five-zone shell of Argus `layout.rs:2195-2330` — the
//! title row (`caption.rs`), the navigation rail/tabs (`nav.rs`), the page
//! bar (`page_bar.rs`) and the status bar (`statusbar.rs`). This module
//! holds the zone assembly and the navigation-width judgments the zones
//! share.

use super::*;

mod caption;
mod keep_on_top;
mod nav;
mod page_bar;
mod statusbar;

use bangumi_view_logic::nav_layout;

/// The caption controls, unlike the brand, only occupy the top 32 px.
pub(super) const BUTTON_HEIGHT: f32 = 32.;

/// A running splitter drag: where the pointer went down, the width it
/// started at, and the width it carries now (the pref is written once, on
/// release).
pub struct NavDrag {
    pub origin: gpui_kit::Point<gpui_kit::Pixels>,
    pub resize: nav_layout::NavResize,
}

/// The page bar's compact level and what it learned (the interface's
/// `fitToolbar`, Argus `frontend/widgets.rs:163-178`): 1 folds the labelled
/// choices into drop-downs, 2 shows the top tabs as their icons, 3 moves
/// the page's controls to a row of their own. `need[level]` is the room the
/// bar wanted when that level stopped fitting; the bar returns to a level
/// once it has that room again.
#[derive(Default)]
pub struct ToolbarFit {
    /// What the levels are learned for (page, font epoch, navigation).
    pub key: String,
    pub level: u8,
    pub need: [f32; 4],
    /// The level the bar was last drawn at: its probes measure that one.
    pub drawn: Option<u8>,
    /// What the other keys' levels needed, kept for when they come back: a
    /// page seen before draws at its level from its first frame.
    pub learned: std::collections::HashMap<String, [f32; 4]>,
}

impl View {
    /// The Toolbar zone (Argus `Desktop::toolbar`, `layout.rs:826-887`): the
    /// title row from `caption.rs`.
    pub(super) fn toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.title_row(window, cx)
    }

    /// Applies the saved keep-on-top preference to the platform window.
    pub(super) fn apply_keep_on_top(&self) {
        keep_on_top::set(self.app.prefs.always_on_top);
    }

    /// Whether the page bar's back arrow has somewhere to go: the temporary
    /// pages (章节/详情/登录) keep theirs unconditionally, and any other page
    /// with recorded history can retrace it too.
    fn can_go_back(&self) -> bool {
        self.app.page.is_temp() || self.app.nav.can_back()
    }

    /// The page bar's compact level to draw (chosen by `fit_toolbar`,
    /// page_bar.rs).
    fn bar_level(&self) -> u8 {
        self.toolbar_fit.borrow().level
    }

    /// Combine the saved sidebar choice with automatic collapse at narrow widths. Persist
    /// only the user's choice.
    fn nav_collapsed_now(&self) -> bool {
        if let Some(drag) = &self.nav_drag {
            return !drag.resize.expanded;
        }
        self.app.prefs.nav_collapsed
            || nav_layout::nav_auto_collapses(
                self.app.prefs.nav_on_side(),
                self.app.window_size.0,
                nav_layout::clamp_nav_width(self.app.prefs.nav_width),
            )
    }

    /// The same target drives the page grids and the sidebar. The layout
    /// follows the pointer even between the rail and the first labelled width.
    pub(super) fn nav_current_width(&self) -> f32 {
        let viewport = self.app.window_size.0;
        let width = match &self.nav_drag {
            Some(drag) => drag.resize.width,
            None => bangumi_view_logic::layout::nav_width(
                self.app.prefs.nav_on_side(),
                self.nav_collapsed_now(),
                self.app.prefs.nav_width,
            ),
        };
        if nav_layout::navigation_at_top(
            !self.app.prefs.nav_on_side(),
            viewport,
            nav_layout::NAV_RAIL,
        ) {
            return 0.;
        }
        nav_layout::visible_nav_width(width, viewport)
    }

    /// Clamp the target before interpolation. The drawn width may be
    /// smaller than the rail while changing navigation positions.
    pub(super) fn visible_side_nav_width(&self, window: &Window) -> f32 {
        self.nav_morph_draw
            .unwrap_or_else(|| self.nav_current_width())
            .min(window.viewport_size().width.as_f32())
    }

    /// Whether the navigation renders at the top: the user's choice, or a
    /// window too narrow even for the icon rail beside the page (Argus
    /// `layout.rs:162-167`; the expanded pane already gave way to the rail
    /// per [`Self::nav_collapsed_now`], so only below the rail's own floor
    /// does the top remain). The choice stays the user's (`nav_position`);
    /// this judgment is render-only.
    pub(super) fn navigation_at_top(&self, window: &Window) -> bool {
        nav_layout::navigation_at_top(
            !self.app.prefs.nav_on_side(),
            window.viewport_size().width.as_f32(),
            nav_layout::NAV_RAIL,
        )
    }

    /// The page bar's room: the window, less the side navigation beside it
    /// (Argus `layout.rs:1599-1606` `page_bar_width`).
    pub(super) fn page_bar_width(&self, window: &Window) -> f32 {
        window.viewport_size().width.as_f32() - self.visible_side_nav_width(window)
    }
}
