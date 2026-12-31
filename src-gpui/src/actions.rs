//! Actions, background jobs and effects — the message vocabulary of the UI.
//!
//! Interactions are routed through [`Action`]; [`reduce`](crate::reduce::reduce)
//! turns them into state changes plus [`Effect`]s. Work that must leave the UI
//! thread is described as a [`Job`] and executed by the shell.

use bangumi_core::models::*;
use bangumi_view_logic::page::Page;
use bangumi_view_logic::search::SearchCategory;

/// One named text a copy menu offers. The label both names the
/// entry ("复制{what}", Argus's `复制…` item family) and fills the
/// `actions.copied` toast ("已复制{what}。", Argus `actions.json::copied`).
#[derive(Debug, Clone, PartialEq)]
pub struct CopyRow {
    pub label: String,
    pub text: String,
}

impl CopyRow {
    pub fn new(label: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            text: text.into(),
        }
    }
}

/// The copy entries a right-click menu assembles: static GPUI
/// text holds no selection of its own, so a context menu carries the quick
/// whole-value copies beside the drag selection of `SelectableText` — the
/// pair Argus runs (`tables/display.rs::cell_copy` menus next to
/// `details.rs:1958 selectable()`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CopyMenu {
    /// An optional aggregate entry placed first (e.g. the whole info block).
    pub all: Option<CopyRow>,
    /// Named entries in reading order; an empty `text` renders disabled
    /// (Argus `list_copy.rs::add_column`'s `nothing` flag).
    pub rows: Vec<CopyRow>,
}

/// Which drop-down list a trigger opens (the options come from the reducer —
/// Argus `widgets.rs:41-97` `OpenSelect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectKind {
    /// 设置-网络代理：不使用 / 系统代理 / 自定义.
    ProxyMode,
    /// 设置-界面语言：跟随系统 / 简体中文 / English.
    Language,
    /// 收藏类型（进度/收藏页的类型选择）.
    SubjectType,
    /// 进度页的本地类型过滤（全部 / 书籍 / 动画 / 三次元）.
    ProgressFilter,
    /// Saved order shared by the progress menu and collection settings.
    ProgressOrder,
    /// 搜索分类.
    SearchCategory,
    /// 放送站点（章节页）.
    AirSites,
    /// 设置-动画渲染 GPU：自动 / 每块显卡（Argus `settings/animation.rs`
    /// `GPU_SELECT`）.
    GraphicsAdapter,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    ExternalChange(bangumi_app::protocol::AccountChange),
    // Navigation
    Navigate(Page),
    /// Retrace the navigation path one page back (the page bar's arrow and
    /// the mouse back button).
    Back,
    /// Walk forward again over the pages stepped back from (the mouse
    /// forward button).
    Forward,
    Refresh,
    OpenSearch,
    OpenSettings,
    OpenSubject(i64),
    OpenDetail,
    /// 游客访问 (the guide's guest exit): restore the page the guide was
    /// entered from when a guest may enter it (the 游客出口 restore path),
    /// else the fixed 时间表 landing.
    GuestAccess,

    // Session
    StartLogin,
    /// A `bangumi-rs://authorize?…` redirect arrived from the browser (the
    /// scheme callback, forwarded by a freshly launched process, or the
    /// `openURLs` event on macOS).
    LoginRedirect(String),
    /// Walk away from the login dialog; the page behind keeps its place.
    LoginCancel,
    /// Open the full-window login guide at a session boundary. Discard history from the
    /// previous session, as for [`Action::GuestAccess`].
    OpenLoginGuide,
    LogoutConfirm,
    Logout,
    CloseModal,

    // Progress page
    MarkNextEp(i64),
    MarkNextChap(i64, i64),
    MarkNextVol(i64, i64),
    UpdateBook(i64),
    OpenAirSite(String),
    #[cfg(debug_assertions)]
    OpenNetworkDebug,
    /// 进度页类型过滤：只改页面内存里的选择，不请求、不持久化.
    ProgressFilter(bangumi_view_logic::watch::ProgressFilter),
    CalendarOrder(bangumi_view_logic::calendar::CalendarOrder),

    // Collection page
    CollectionType(usize),

    // Collection status (context menus and the editor dialog)
    EditCollectionOpen(i64),
    QuickCollectionStatus(i64, CollectionStatusType),
    EditStatus(CollectionStatusType),
    EditRating(i64),
    EditComment(String),
    EditPrivacy(bool),
    EditSubmit,

    // Episode page
    SetEpStatus(i64, EpStatusType),
    BatchSeen(i64),
    ShareLink,
    CopySubjectId,
    OpenSubjectWeb,
    /// Open the system share panel with the subject link. [`Action::OpenSubjectWeb`] opens
    /// it in a browser.
    ShareOther,

    // Search page
    SearchText(String),
    SearchSubmit,
    SearchCategory(SearchCategory),
    SearchLoadMore,

    // Settings page
    ProxyMode(&'static str),
    ProxyUrl(String),
    /// Appearance: "light" | "dark" | "system".
    ThemeMode(&'static str),
    /// Appearance: the item cards' cover frame shape ("square" |
    /// "portrait", the `coverShape` preference).
    CoverShape(&'static str),
    /// Appearance: the committed interface font size (11–20 px).
    SetFontSize(i64),
    /// One step of the font-size box (its spin button or ↑/↓): the reducer
    /// applies the Argus `Setting::spin` semantics to the stored value.
    FontSizeSpin(bool),
    /// Appearance: "system" or a locale tag (界面语言).
    SetLanguage(String),
    /// Appearance: the committed interface scale (80–150 %).
    SetUiScale(i64),
    /// One step of the scale box (its spin button or ↑/↓), as
    /// [`Action::FontSizeSpin`] steps the font size.
    UiScaleSpin(bool),
    /// Open the font family dialog for this role (界面字体 / 等宽字体).
    ChooseFont(bangumi_view_logic::fonts::FontRole),
    /// A row of the font dialog was picked (`None` = the theme's family).
    FontPick(Option<String>),
    /// The font dialog's search box changed (its pick follows the results).
    FontQuery(String),
    /// Save the family picked in the font dialog and close it.
    FontApply,
    /// Back to the theme's own family for this role (恢复默认).
    FontReset(bangumi_view_logic::fonts::FontRole),
    /// Debug: show the memory figure in the status bar.
    ToggleShowMemory,
    /// 界面动画 (设置-动画): set the reduce-motion switch explicitly on or
    /// off (Argus `settings/animation.rs::motion_toggle`; the system default
    /// stands until the first choice, `Settings::ui_motion`).
    UiMotion(bool),
    /// 后台窗口低功耗 (设置-动画): toggle the GPUI inactive-window frame
    /// limit (`Prefs::background_low_power`; on throttles an inactive window
    /// to ~30 fps, off — the default — keeps full frame rate, as Argus's
    /// window does).
    ToggleBackgroundLowPower,
    /// 硬件加速 (设置-动画): toggle GPU rendering of the interface
    /// (`Settings::hardware_acceleration`; Argus
    /// `AppCommand::SetHardwareAcceleration`).
    ToggleHardwareAcceleration,
    /// 渲染 GPU (设置-动画): pin the card that draws while hardware
    /// acceleration is on (`Settings::graphics_adapter`; Argus
    /// `AppCommand::SetGraphicsAdapter`).
    SetGraphicsAdapter(bangumi_view_logic::graphics::GraphicsAdapter),
    /// MCP automation switches (设置-自动化（MCP）).
    ToggleMcpEnabled,
    ToggleMcpWrite,
    ToggleMcpLog,
    OpenMcpLogFolder,
    ToggleStatusBar,
    ToggleEpsBatch,
    ToggleSubjectComplete,
    SetOrderByAirTime(bool),
    ToggleUseBangumiData,
    ToggleAirSites,
    ToggleBiliApp,
    ToggleAirTime,
    /// Enable periodic checks and downloads of the broadcast dataset together.
    ToggleDataAutoUpdate,
    DataInterval(i64),
    /// One step of the check-interval box (its spin button or ↑/↓), as
    /// [`Action::FontSizeSpin`] steps the font size.
    DataIntervalSpin(bool),
    ClearCache,
    UpdateBangumiData(bool),
    /// Open the sites dialog: stage every `siteMeta` site as one panel
    /// list, the enabled rows first in the saved order.
    SitesOpen,
    /// Set the staging row `usize`'s enable checkbox to `bool`.
    SitesToggle(usize, bool),
    /// Drag reorder in the staging panel: move the row at `from` to `to`.
    SitesMove(usize, usize),
    /// Save the staging's enabled keys to `sites_enabled_order` and close.
    SitesSave,
    /// Restage the default panel (every `onair` site, dataset order) — a
    /// staging-only reset: nothing is written until 保存.
    SitesReset,

    // Popup menus & panels
    OpenCollectionMenu(f32, f32, i64),
    /// Show broadcast sites at the pointer. The star on the card opens the status editor.
    OpenProgressSitesMenu(f32, f32, i64),
    /// Open the episode panel for this episode; `f32` is the press height
    /// (window content coordinates) used to pick the flyout direction.
    OpenEpisodePanel(f32, i64),
    /// Close the episode panel only while the panel of this episode is open
    /// (popover dismissal must not race a panel switch to another tile).
    DismissEpisodePanel(i64),
    CloseMenu,

    // Navigation
    ToggleNavPosition,
    SetNavSide,
    SetNavTop,
    ToggleNavCollapse,
    /// The nav splitter settled at this width (clamped on reduce).
    SetNavWidth(f32),
    /// Keep the window above other windows (caption pin).
    ToggleAlwaysOnTop,

    // Menus
    ToggleSitesMenu(f32, f32),
    /// Open the share popover anchored to the share button.
    OpenShareMenu,
    OpenTypeMenu(f32, f32),
    OpenSearchCatMenu(f32, f32),
    OpenCalendarOrderMenu(f32, f32),
    /// Open the page bar's "More" menu hanging from the trigger's bottom-right
    /// corner at (x, y) (measured, not the press position); `bool` marks the
    /// page's controls folded into it (the compact level).
    OpenMoreMenu(f32, f32, bool),
    /// Open the text cluster’s [`CopyMenu`] at the pointer.
    OpenCopyMenu(f32, f32, CopyMenu),
    /// Put `text` on the clipboard, confirmed as `label` ("已复制{label}。").
    CopyText(String, String),
    /// A menu entry was chosen: its path (top index, then submenu indices).
    MenuClick(Vec<usize>),
    /// A key press in the open menu (gpui key name: "up", "enter", …).
    MenuKey(&'static str),
    /// The pointer moved onto this entry (its path; empty off the menu).
    MenuHover(Vec<usize>),
    /// The hover delay elapsed: open (or replace) the submenu of this path.
    /// `u64` is the hover schedule generation it was queued under — a stale
    /// one has been superseded and does nothing (Argus `menus.rs:898-921`
    /// replaces or cancels its `popup.timer` the same way).
    MenuHoverOpen(Vec<usize>, u64),
    /// The pointer entered a menu surface (rows, padding and the gap beside
    /// an open submenu alike): any pending submenu timer is superseded, so
    /// an open submenu only gives way to a hover on another top entry (Argus
    /// `menus.rs:1392-1394` cancels `popup.timer` on the panel's own hover).
    MenuHoverInterrupt,
    /// Toggle the drop-down list of this trigger (`press_y` anchors it).
    OpenSelectMenu(SelectKind, f32),
    /// A key press in the open drop-down list (Argus `select_key`).
    SelectKey(&'static str),
    /// Choose this option of the open drop-down list.
    SelectPick(usize),
    /// The pointer moved onto this option (the active row follows it).
    SelectHover(usize),
    /// Close the open drop-down list (scrim press, page change).
    CloseSelect,
    /// The notice's close button: it starts leaving.
    DismissToast(u64),

    // Tick
    Tick,
    /// The system network probe changed state. A true value means offline.
    NetworkStatus(bool),
}

/// Work that must run off the UI thread.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Session,
    RefreshProgress,
    /// Recompute just the clock labels from the local dataset and cache.
    ProgressAirTimes(u64),
    SyncCard(i64),
    LoadCollections(SubjectType),
    LoadCalendar,
    LoadSubject(i64),
    /// Load collection status separately so the collection command can become available
    /// independently of the subject details.
    LoadSubjectStatus(i64),
    /// The streaming-site links computable from the local bangumi-data
    /// dataset and the persisted season cache (no network) — the local-first
    /// half of the air-sites stream.
    AirSitesLocal(i64),
    /// The air-sites increment: fetch the bilibili season ids the cache
    /// cannot answer yet (`BiliSeasonIdMapper`) and re-resolve the links.
    AirSiteSeasons(i64),
    LoadSearch(String, SearchCategory, i64),
    SetEpStatus(i64, EpStatusType),
    SetEpStatusBatch(i64, Vec<i64>),
    UpdateCollection(i64, CollectionStatusType, String, i64, bool),
    UpdateBook(i64, i64, i64),
    UpdateBangumiData(bool),
    /// The silent startup pass of the 自动下载更新 switch: check the
    /// bangumi-data dataset on the configured interval and download a newer
    /// one when found (the job no-ops when off, in demo, or not due).
    AutoUpdateBangumiData,
    ClearCache,
    /// Exchange the authorization code from the redirect for a token.
    LoginCode(String),
    Logout,
    /// Check token status daily and renew before expiry.
    RenewSession,
    /// Re-read the AI access audit tail (`mcp.jsonl`) for the settings page
    /// (Argus's settings poll of `AccessStatus`, `pages.rs::poll_settings`).
    McpAccess,
    /// List the selectable hardware graphics adapters for the settings page
    /// (设置-动画渲染 GPU; Argus `list_graphics_adapters` on its background
    /// executor).
    ListGraphicsAdapters,
}

/// Skip reads silently to keep cached content visible. Warn before declining a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfflineSkip {
    Silently,
    WithWarning,
}

impl Job {
    /// What the offline gate does with this job (`None` = local work that
    /// runs regardless). Every network job answers here — the match is
    /// exhaustive on purpose.
    pub fn offline_skip(&self) -> Option<OfflineSkip> {
        use OfflineSkip::{Silently, WithWarning};
        match self {
            // Reads: skipped silently while the OS says offline.
            Job::Session
            | Job::RenewSession
            | Job::RefreshProgress
            | Job::SyncCard(_)
            | Job::LoadCollections(_)
            | Job::LoadCalendar
            | Job::LoadSubject(_)
            | Job::LoadSubjectStatus(_)
            | Job::AirSiteSeasons(_)
            | Job::LoadSearch(..)
            | Job::AutoUpdateBangumiData => Some(Silently),
            // Mutations and the manual data update: warned and dropped.
            Job::SetEpStatus(..)
            | Job::SetEpStatusBatch(..)
            | Job::UpdateCollection(..)
            | Job::UpdateBook(..)
            | Job::UpdateBangumiData(_) => Some(WithWarning),
            // Local work runs offline; the login exchange keeps its own
            // failure UX (the guide's 登录 button opens the browser).
            Job::AirSitesLocal(_)
            | Job::ProgressAirTimes(_)
            | Job::ClearCache
            | Job::LoginCode(_)
            | Job::Logout
            | Job::McpAccess
            | Job::ListGraphicsAdapters => None,
        }
    }
}

/// What a finished job carries back to the UI thread.
#[derive(Debug, Clone)]
// A job answer travels once per job; boxing for a smaller enum would only
// add churn to every producer and consumer.
#[allow(clippy::large_enum_variant)]
pub enum JobResult {
    Session(User),
    Progress {
        items: Vec<bangumi_view_logic::watch::WatchProgress>,
        order_by_air_time: bool,
    },
    ProgressAirTimes(u64, std::collections::HashMap<i64, String>),
    SyncedCard(i64, Option<bangumi_view_logic::watch::WatchProgress>),
    Collections(SubjectType, Vec<CollectionGroup>),
    CollectionsFailed(SubjectType),
    CollectionUnavailable(i64),
    Calendar {
        groups: Vec<Calendar>,
        live: bool,
        marks_loaded: bool,
    },
    Subject(i64, SubjectLarge, Progress),
    /// The flag distinguishes a missing/withheld record from a transient failure.
    SubjectFailed(i64, bool),
    /// Collection status for one subject, delivered independently of
    /// [`JobResult::Subject`].
    SubjectStatus(i64, Option<CollectionStatusE>),
    /// Streaming-site links for one subject (bangumi-data): the local-first
    /// pass (`AirSitesLocal`) and the season-id increment (`AirSiteSeasons`),
    /// `bool` = the season-id lookup half has run (increment done).
    AirSites(i64, Vec<(String, String)>, bool),
    Search(String, SearchCategory, i64, SearchResult),
    /// A search page's load failed: the query, category and `start` offset
    /// the load was issued for (the tab's own identity — the generic
    /// `Failed` carries none and would clear the wrong flags), plus the
    /// error text for the toast.
    SearchFailed(String, SearchCategory, i64, String),
    EpStatusDone(i64, EpStatusType),
    EpBatchDone(Vec<i64>),
    CollectionDone(i64, CollectionStatusType),
    /// A book progress push landed: subject id and the accepted counters
    /// (the re-stamp for `App::book_saved`).
    BookDone(i64, i64, i64),
    /// The bangumi-data update finished: the toast text and the refreshed
    /// version row of the settings page (数据版本).
    BangumiData(String, bangumi_view_logic::data_version::DataVersion),
    /// The auto pass landed: `None` means nothing to say (up to date, or a
    /// background check failed quietly), `Some` is worth a toast.
    BangumiDataAuto(
        Option<String>,
        bangumi_view_logic::data_version::DataVersion,
    ),
    /// The auto pass did not run (switch off, demo mode, or not due yet).
    BangumiDataAutoSkipped,
    /// The session expired during a request. Clear account data and reopen the login guide.
    AuthExpired(String),
    /// Daily identity renewal completes without a notification.
    SessionRenewed,
    /// The offline gate dropped a read: nothing asked the network and
    /// nothing is said (the cache on screen stands).
    OfflineSkipped,
    /// The offline gate dropped a write: 「无网络连接！」
    OfflineBlocked,
    CacheCleared,
    /// The last recorded MCP activity, if the audit log has one.
    McpAccess(Option<bangumi_view_logic::ai_access::Activity>),
    /// The selectable hardware graphics adapters (设置-动画渲染 GPU).
    GraphicsAdapters(Vec<bangumi_view_logic::graphics::SelectedAdapter>),
    LoggedIn(User),
    LoggedOut,
    /// The login exchange failed; the message is the toast text and the
    /// dialog switches to its retry state.
    LoginFailed(String),
    Failed(String),
}

/// Immediate UI effects produced by reducing an action or result.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    None,
    Toast(String, crate::state::NotifyType),
    Run(Job),
    CloseModal,
    OpenUrl(String),
    OpenMcpLogFolder,
    #[cfg(debug_assertions)]
    OpenNetworkDebug,
    Copy(String),
    /// Hand this URL to the system share panel (where the platform has one;
    /// the handler reports whether it ran).
    Share(String),
    /// Dispatch `Action` after a delay (hover-to-open submenus, repeat).
    After(std::time::Duration, Action),
    /// Re-render after a state change (implicit; kept for clarity).
    Notify,
    /// Apply the interface-motion choice to the runtime (Argus
    /// `apply_motion`, `charts.rs:2064-2071`): `true` reduces motion.
    SetReduceMotion(bool),
}
