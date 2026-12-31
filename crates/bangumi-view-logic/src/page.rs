//! The pages of the window. Branching always matches on this enum, so adding
//! a page makes the compiler point at every place that must be updated.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Page {
    /// 收视进度 (watching list).
    Progress,
    /// 收藏 (user collections).
    Collection,
    /// 时间表 (weekly calendar).
    Calendar,
    /// 搜索 (subject search).
    Search,
    /// 章节 (subject episodes).
    Episode,
    /// 详情 (subject details).
    Detail,
    /// 设置 (settings).
    Settings,
    /// 关于 (about).
    About,
    /// 用户信息 (user info).
    User,
    /// 登录 (login).
    Login,
}

impl Page {
    /// Pages always present in the top tab strip, in order: the four main
    /// pages. 用户/设置/关于 left the top strip for the More menu; they stay
    /// in the side rail's bottom group ([`Self::BOTTOM`]), so both entries
    /// reach them in either navigation mode.
    pub const NAV: [Page; 4] = [
        Page::Progress,
        Page::Collection,
        Page::Calendar,
        Page::Search,
    ];

    /// The side rail's bottom group, in order, and the three page entries in
    /// the More menu. They remain permanent pages (start-page eligible)
    /// while no longer being top tabs.
    pub const BOTTOM: [Page; 3] = [Page::User, Page::Settings, Page::About];

    /// Temporary pages shown after a separator while open.
    pub const TEMP: [Page; 3] = [Page::Episode, Page::Detail, Page::Login];

    /// Position in the navigation order: the four main tabs, then the
    /// temporary tab while open (after 搜索), then 用户/设置/关于 — the rail's
    /// arrangement. The page slide takes its direction from the sign of the
    /// index difference (Argus `frontend/backend.rs:1256-1260` indexes its
    /// pages the same way).
    pub fn index(self) -> usize {
        match self {
            Self::Progress => 0,
            Self::Collection => 1,
            Self::Calendar => 2,
            Self::Search => 3,
            Self::Episode => 4,
            Self::Detail => 5,
            Self::Login => 6,
            Self::User => 7,
            Self::Settings => 8,
            Self::About => 9,
        }
    }

    /// Whether the page is a permanent entry of the bottom group.
    pub fn is_bottom(self) -> bool {
        matches!(self, Page::User | Page::Settings | Page::About)
    }

    /// Whether the page is a temporary entry in the navigation.
    pub fn is_temp(self) -> bool {
        Self::TEMP.contains(&self)
    }

    /// The catalog key of the navigation label (`pages.name.*`).
    pub fn title_key(self) -> &'static str {
        match self {
            Self::Progress => "pages.name.progress",
            Self::Collection => "pages.name.collection",
            Self::Calendar => "pages.name.calendar",
            Self::Search => "pages.name.search",
            Self::Episode => "pages.name.episode",
            Self::Detail => "pages.name.detail",
            Self::Settings => "pages.name.settings",
            Self::About => "pages.name.about",
            Self::User => "pages.name.user",
            Self::Login => "pages.name.login",
        }
    }

    /// Navigation label.
    pub fn title(self) -> String {
        crate::domain::label(self.title_key())
    }

    /// Whether the page participates in F5 refresh.
    pub fn refreshable(self) -> bool {
        matches!(
            self,
            Self::Progress | Self::Collection | Self::Calendar | Self::Search | Self::Episode
        )
    }

    /// Stable identifier for preference keys and fixtures.
    pub fn key(self) -> &'static str {
        match self {
            Self::Progress => "progress",
            Self::Collection => "collection",
            Self::Calendar => "calendar",
            Self::Search => "search",
            Self::Episode => "episode",
            Self::Detail => "detail",
            Self::Settings => "settings",
            Self::About => "about",
            Self::User => "user",
            Self::Login => "login",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Page;

    #[test]
    fn the_slide_direction_follows_the_navigation_order() {
        // Main tabs advance left to right; the temp tab sits after 搜索 and
        // before the bottom group, so leaving it slides the other way.
        assert!(Page::Progress.index() < Page::Collection.index());
        assert!(Page::Search.index() < Page::Episode.index());
        assert!(Page::Detail.index() < Page::User.index());
        assert!(Page::User.index() < Page::Settings.index());
        assert!(Page::Login.index() < Page::About.index());
    }

    #[test]
    fn every_page_has_its_own_place_in_the_navigation_order() {
        // The slide direction is the sign of the index difference
        // (`frontend/mod.rs::dispatch`), so the order must be one-to-one and
        // cover every page exactly once.
        let all: Vec<Page> = Page::NAV
            .iter()
            .chain(Page::TEMP.iter())
            .chain(Page::BOTTOM.iter())
            .copied()
            .collect();
        assert_eq!(all.len(), 10);
        let mut slots: Vec<usize> = all.iter().map(|page| page.index()).collect();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(
            slots.len(),
            all.len(),
            "two pages share a navigation position"
        );
    }
}
