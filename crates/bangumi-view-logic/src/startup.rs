//! An explicit start page takes priority. Otherwise show the first-launch guide once for
//! users without a session. Later launches start on progress when signed in and the
//! calendar for guests.

use crate::page::Page;

/// Where a startup lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartRoute {
    /// First launch without a session.
    Guide,
    /// A concrete page.
    Page(Page),
}

/// The page a `startPage` preference key names. Only the permanent pages are
/// start pages — the four top tabs and the bottom-group / More pages
/// ([`Page::BOTTOM`]); the temporary tabs (章节/详情/登录) need state a
/// fresh start cannot restore.
pub fn page_for_key(key: &str) -> Option<Page> {
    Page::NAV
        .iter()
        .chain(Page::BOTTOM.iter())
        .copied()
        .find(|page| page.key() == key)
}

/// The startup route (precedence documented on the module). `start_page` is
/// the `startPage` preference as stored (empty = never chosen), `guide_seen`
/// the `loginGuideSeen` ledger, `is_login` the session check.
pub fn startup_route(start_page: &str, guide_seen: bool, is_login: bool) -> StartRoute {
    if let Some(page) = page_for_key(start_page) {
        return StartRoute::Page(page);
    }
    if !guide_seen && !is_login {
        return StartRoute::Guide;
    }
    StartRoute::Page(if is_login {
        Page::Progress
    } else {
        Page::Calendar
    })
}

/// Pages where guest access can resume after dismissing the guide.
pub fn guest_accessible(page: Page) -> bool {
    !matches!(
        page,
        Page::Progress | Page::Collection | Page::User | Page::Login
    )
}

/// Restore the originating page when accessible to guests. Return None to start on the
/// calendar when the origin is absent or requires login.
pub fn guest_exit(origin: Option<Page>) -> Option<Page> {
    match origin {
        Some(page) if guest_accessible(page) => Some(page),
        _ => None,
    }
}

/// Intrinsic size of the welcome artwork.
pub const WELCOME_W: f32 = 915.;
pub const WELCOME_H: f32 = 1493.;

/// Intrinsic size of the expired-session artwork.
pub const UNAUTHORIZED_W: f32 = 1020.;
pub const UNAUTHORIZED_H: f32 = 1360.;

/// Shared height limit for the login illustrations.
pub const WELCOME_MAX_H: f32 = 490.;

/// The welcome figure's drawn size inside an `max_w` × `max_h` slot: the
/// natural aspect kept (`Stretch="Uniform"`), capped at [`WELCOME_MAX_H`].
pub fn welcome_size(max_w: f32, max_h: f32) -> (f32, f32) {
    figure_size(WELCOME_W, WELCOME_H, max_w, max_h)
}

/// Fit the image inside the available slot while preserving its aspect ratio and height
/// limit.
pub fn figure_size(w: f32, h: f32, max_w: f32, max_h: f32) -> (f32, f32) {
    let max_w = max_w.max(0.);
    let max_h = max_h.clamp(0., WELCOME_MAX_H);
    let scale = (max_w / w).min(max_h / h);
    (w * scale, h * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_explicit_start_page_beats_everything() {
        // The user's own choice wins, even on the first launch (口径).
        assert_eq!(
            startup_route("collection", false, false),
            StartRoute::Page(Page::Collection)
        );
        assert_eq!(
            startup_route("settings", false, true),
            StartRoute::Page(Page::Settings)
        );
    }

    #[test]
    fn the_first_launch_without_a_session_opens_the_guide() {
        // 首次启动: no login record and the guide never shown.
        assert_eq!(startup_route("", false, false), StartRoute::Guide);
    }

    #[test]
    fn later_launches_follow_the_login_state() {
        assert_eq!(
            startup_route("", true, true),
            StartRoute::Page(Page::Progress)
        );
        assert_eq!(
            startup_route("", true, false),
            StartRoute::Page(Page::Calendar)
        );
    }

    #[test]
    fn a_restored_session_is_not_a_first_launch() {
        // 无登录记录 is half the condition: a login record skips the guide
        // and lands on the logged-in default.
        assert_eq!(
            startup_route("", false, true),
            StartRoute::Page(Page::Progress)
        );
    }

    #[test]
    fn unknown_and_temporary_page_keys_stay_unset() {
        // A hand-edited key can never stick (matches `coverShape` handling):
        // only permanent navigation entries are start pages.
        assert_eq!(page_for_key("nonsense"), None);
        assert_eq!(page_for_key(""), None);
        assert_eq!(page_for_key("login"), None);
        assert_eq!(page_for_key("episode"), None);
        assert_eq!(page_for_key("detail"), None);
        // So the route falls through to the login-state default.
        assert_eq!(
            startup_route("nonsense", true, false),
            StartRoute::Page(Page::Calendar)
        );
    }

    #[test]
    fn every_navigation_page_is_a_start_page() {
        for page in Page::NAV.into_iter().chain(Page::BOTTOM) {
            assert_eq!(page_for_key(page.key()), Some(page));
        }
    }

    #[test]
    fn the_guest_exit_restores_a_source_a_guest_can_enter() {
        // 游客访问 returns to the guide's entry source (时间表/搜索/关于/
        // 设置/条目详情/章节 …) instead of the fixed 时间表 landing.
        for page in [
            Page::Calendar,
            Page::Search,
            Page::About,
            Page::Settings,
            Page::Detail,
            Page::Episode,
        ] {
            assert!(guest_accessible(page), "{page:?} is guest-accessible");
            assert_eq!(guest_exit(Some(page)), Some(page), "{page:?} is restored");
        }
    }

    #[test]
    fn a_gated_or_missing_source_falls_back_to_the_calendar() {
        // A restricted page or first launch has no guest-accessible return target.
        for page in [Page::Progress, Page::Collection, Page::User] {
            assert!(!guest_accessible(page), "{page:?} is login-gated");
            assert_eq!(guest_exit(Some(page)), None, "{page:?} falls back");
        }
        assert_eq!(guest_exit(Some(Page::Login)), None, "the guide itself too");
        assert_eq!(guest_exit(None), None, "no source falls back");
    }

    #[test]
    fn the_welcome_figure_keeps_its_aspect_and_ceiling() {
        // The ordinary window: the 490 px ceiling binds (915:1493).
        let (w, h) = welcome_size(1132., 636.);
        assert_eq!(h, WELCOME_MAX_H);
        assert!((w - 490. * 915. / 1493.).abs() < 0.01);
        // A narrow window binds on the width instead.
        let (w, h) = welcome_size(120., 636.);
        assert!((w - 120.).abs() < 0.01);
        assert!((h - 120. * 1493. / 915.).abs() < 0.01);
        // A short window shrinks below the ceiling; nothing goes negative.
        let (w, h) = welcome_size(1132., 100.);
        assert!((h - 100.).abs() < 0.01);
        assert!((w - 100. * 915. / 1493.).abs() < 0.01);
        assert_eq!(welcome_size(-5., -5.), (0., 0.));
    }

    /// The expired-session illustration keeps its 3:4 aspect ratio.
    #[test]
    fn the_unauthorized_figure_keeps_its_own_aspect_under_the_same_ceiling() {
        let (w, h) = figure_size(UNAUTHORIZED_W, UNAUTHORIZED_H, 1132., 636.);
        assert!((h - WELCOME_MAX_H).abs() < 0.01);
        assert!((w - 490. * 1020. / 1360.).abs() < 0.01);
        // A narrow window binds on the width instead.
        let (w, h) = figure_size(UNAUTHORIZED_W, UNAUTHORIZED_H, 120., 636.);
        assert!((w - 120.).abs() < 0.01);
        assert!((h - 120. * 1360. / 1020.).abs() < 0.01);
    }
}
