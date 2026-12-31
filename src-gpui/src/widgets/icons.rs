//! One constant per action or visual role. The asset pipeline controls
//! stroke and fill. Motion is keyed by the underlying icon name.

use gpui_kit::SharedString;
use gpui_kit::assets::{IconName, IconNamed};

/// A product glyph as drawn: the outline icon, or the same outline filled
/// (Argus pairs `*Icon`/`*FilledIcon` on one Lucide glyph,
/// `assets.rs:116,169-177`; the shared `Icon` draws any `IconNamed`'s path,
/// so the pair differs only in the path it asks for).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    pub icon: IconName,
    pub filled: bool,
}

impl Glyph {
    /// The catalog's outline.
    pub const fn outline(icon: IconName) -> Self {
        Self {
            icon,
            filled: false,
        }
    }

    /// The same outline, filled (`assets::filled_path`).
    pub const fn filled(icon: IconName) -> Self {
        Self { icon, filled: true }
    }
}

impl IconNamed for Glyph {
    fn path(self) -> SharedString {
        if self.filled {
            crate::assets::filled_path(self.icon)
        } else {
            IconName::path(self.icon)
        }
    }
}

impl From<IconName> for Glyph {
    fn from(icon: IconName) -> Self {
        Self::outline(icon)
    }
}

// -- navigation -----------------------------------------------------------

/// 进度 page entry (Argus `ListIcon`).
pub const NAV_PROGRESS: IconName = IconName::List;
/// 收藏 page entry (StarIcon).
pub const NAV_COLLECTION: IconName = IconName::Star;
/// 时间表 page entry (Argus `CalendarRangeIcon`; `Calendar` is the plain date).
pub const NAV_CALENDAR: IconName = IconName::CalendarRange;
/// 搜索 page entry (SearchIcon).
pub const NAV_SEARCH: IconName = IconName::Search;
/// 章节 temporary entry (Argus `PlayIcon`: the chapter is the play semantic).
pub const NAV_EPISODE: IconName = IconName::Play;
/// 详情 temporary entry (`DocumentIcon`'s FileText; `Info` is "about" alone).
pub const NAV_DETAIL: IconName = IconName::FileText;
/// 设置 page entry (SettingsIcon).
pub const NAV_SETTINGS: IconName = IconName::Settings;
/// 用户 page entry (Argus `UserIcon`).
pub const NAV_USER: IconName = IconName::User;
/// 关于 page entry (`InfoIcon`, "about" alone).
pub const NAV_ABOUT: IconName = IconName::Info;
/// 登录 temporary entry: the same account semantic as the user entry (the
/// two share one glyph until the catalog grows a second one).
pub const NAV_LOGIN: IconName = IconName::User;
/// The navigation's collapse toggle (the ☰ affordance).
pub const NAV_COLLAPSE: IconName = IconName::Menu;

// -- page bar / status bar ------------------------------------------------

/// Back of the page bar (`ArrowLeft`; chevrons are paging/expansion only).
pub const PAGE_BACK: IconName = IconName::ArrowLeft;
/// The page bar's overflow menu (EllipsisIcon).
pub const PAGE_MORE: IconName = IconName::Ellipsis;
/// Refresh of the status bar (RefreshIcon = RotateCw).
pub const REFRESH: IconName = IconName::RotateCw;
/// Offline indicator.
pub const NETWORK_ERROR: IconName = IconName::Network;
/// Collapse/expand control of the navigation (NavSideIcon).
pub const NAV_SIDE_TOGGLE: IconName = IconName::PanelLeft;

// -- window caption -------------------------------------------------------

/// Keep-on-top toggle (TrayIcon is PanelBottom; the pin is its own).
pub const PIN_ON_TOP: IconName = IconName::Pin;
/// The filled twin of [`PIN_ON_TOP`] (the window is kept on top): the same
/// outline, filled (Argus `PinIcon`/`PinFilledIcon`, `assets.rs:99` — the
/// icons-fills pipeline draws the pair from one glyph).
pub const PIN_ON_TOP_FILLED: IconName = IconName::Pin;
/// Window minimize glyph.
pub const WINDOW_MINIMIZE: IconName = IconName::WindowMinimize;
/// Window restore glyph.
pub const WINDOW_RESTORE: IconName = IconName::WindowRestore;
/// Window maximize glyph.
pub const WINDOW_MAXIMIZE: IconName = IconName::WindowMaximize;
/// Window close glyph.
pub const WINDOW_CLOSE: IconName = IconName::WindowClose;

// -- settings rows --------------------------------------------------------

/// 主题 (ThemeIcon = Contrast).
pub const SET_THEME: IconName = IconName::Contrast;
/// Language uses Globe, leaving Network for proxy settings.
pub const SET_LANGUAGE: IconName = IconName::Globe;
/// 导航栏位置 · 侧边 (NavSideIcon = PanelLeft).
pub const SET_NAV_SIDE: IconName = IconName::PanelLeft;
/// 导航栏位置 · 顶部 (NavTopIcon = PanelTop).
pub const SET_NAV_TOP: IconName = IconName::PanelTop;
/// 封面形状 (our own settings row, no Argus original; the image semantic
/// of Lucide `image`).
pub const SET_COVER_SHAPE: IconName = IconName::Image;
pub const SET_COVER_SQUARE: IconName = IconName::Square;
pub const SET_COVER_PORTRAIT: IconName = IconName::RectangleVertical;
/// 界面缩放 (Argus `InterfaceScaleIcon` = ZoomIn).
pub const SET_UI_SCALE: IconName = IconName::ZoomIn;
/// 界面字号 (FontIcon family: `FontSizeIcon` = ALargeSmall).
pub const SET_FONT_SIZE: IconName = IconName::ALargeSmall;
/// 界面字体 (Argus `FontFamilyIcon` = Type).
pub const SET_FONT_FAMILY: IconName = IconName::Type;
/// 等宽字体 (Argus `MonoFontIcon` = Code).
pub const SET_MONO_FONT: IconName = IconName::Code;
/// 网络代理 (`Network`; Globe is the language semantic).
pub const SET_PROXY_MODE: IconName = IconName::Network;
#[cfg(debug_assertions)]
pub const SET_NETWORK_DEBUG: IconName = IconName::Network;
/// 自定义代理 (`Network`).
pub const SET_CUSTOM_PROXY: IconName = IconName::Network;
/// 收藏改为看过批量标记 (CheckIcon).
pub const SET_EPS_BATCH: IconName = IconName::Check;
/// 看完弹评价 (StarIcon).
pub const SET_SUBJECT_COMPLETE: IconName = IconName::Star;
/// 按放送时间排序 (Argus `TimerIcon`).
pub const SET_ORDER_BY_AIR_TIME: IconName = IconName::Timer;
/// 使用 bangumi-data (StorageIcon = Database).
pub const SET_USE_BANGUMI_DATA: IconName = IconName::Database;
/// 显示番剧放送网站 (play semantics, MonitorPlay).
pub const SET_AIR_SITES: IconName = IconName::MonitorPlay;
/// B 站链接客户端 (Tv).
pub const SET_BILI_APP: IconName = IconName::Tv;
/// 推测精确放送时间 (Argus `TimerIcon`).
pub const SET_AIR_TIME: IconName = IconName::Timer;
/// Use the tag glyph for a dataset release.
pub const SET_DATA_VERSION: IconName = IconName::Tag;
/// 自动下载更新 (`Download`; SparkleIcon belongs to the motion semantic).
pub const SET_DATA_AUTO_UPDATE: IconName = IconName::Download;
/// 检查更新间隔天数 (Argus `TimerIcon`; RotateCcw is `ResetIcon`).
pub const SET_DATA_INTERVAL: IconName = IconName::Timer;
/// 设置放送站点 (the ordering semantic, ListOrdered; MonitorPlay stays
/// with 显示番剧放送网站).
pub const SET_DATA_SITES: IconName = IconName::ListOrdered;
/// The drag handle of a reorderable row (the six-dot grip; Argus's
/// `GripIcon` in its order-list row margin, `columns/dialog.rs:664-674` —
/// `assets.rs:143` maps `GripIcon` to the lucide GripVertical glyph).
pub const REORDER_HANDLE: IconName = IconName::GripVertical;
/// 界面动画 (Argus `SparkleIcon`, `settings/mod.rs:455`).
pub const SET_UI_MOTION: IconName = IconName::Sparkles;
/// 后台窗口低功耗 (bangumi's own row; power saving, `BatteryLowIcon`).
pub const SET_BACKGROUND_LOW_POWER: IconName = IconName::BatteryLow;
/// 硬件加速 (Argus `GpuIcon` → its Gpu glyph; lucide ships the same
/// semantic now).
pub const SET_HARDWARE_ACCELERATION: IconName = IconName::Gpu;
/// 渲染 GPU (Argus `GpuIcon`, the same glyph as 硬件加速 there).
pub const SET_GRAPHICS_ADAPTER: IconName = IconName::Gpu;
/// 用户缓存 (`StorageIcon` = Database; Archive is "archive").
pub const SET_CACHE: IconName = IconName::Database;
/// 启用 MCP (`Bot`, AI/automation; Shield is privilege).
pub const SET_MCP_ENABLED: IconName = IconName::Bot;
/// 允许写操作 (CheckIcon).
pub const SET_MCP_WRITE: IconName = IconName::Check;
/// 记录调用日志 (`NotesIcon` = ScrollText; FileText is `DocumentIcon`).
pub const SET_MCP_LOG: IconName = IconName::ScrollText;
/// 访问状态 (Argus `PulseIcon` = Activity).
pub const SET_AI_STATUS: IconName = IconName::Activity;
/// 交给 AI 配置 (Argus `ChatIcon` = MessageSquare).
pub const SET_AI_PROMPT: IconName = IconName::MessageSquare;
/// 客户端配置 (Argus `RunTaskIcon` = SquareTerminal).
pub const SET_AI_CLIENT: IconName = IconName::SquareTerminal;
/// 复制按钮 (Argus `CopyIcon` = Copy).
pub const COPY_TEXT: IconName = IconName::Copy;
/// 显示底部状态栏 (`TrayIcon` = PanelBottom; Info is "about").
pub const SET_STATUS_BAR: IconName = IconName::PanelBottom;
/// 显示内存使用量 (Argus `MemoryIcon` = MemoryStick).
pub const SET_MEMORY_USAGE: IconName = IconName::MemoryStick;

// -- settings rail entries -----------------------------------------------

/// Rail entry of 外观与导航 (Argus's language-and-appearance section =
/// GlobeIcon).
pub const SECTION_APPEARANCE: IconName = IconName::Globe;
/// Match the proxy controls in the network section.
pub const SECTION_NETWORK: IconName = SET_PROXY_MODE;
/// Rail entry of 收藏与进度 (collection semantics).
pub const SECTION_COLLECTION: IconName = IconName::Star;
/// Rail entry of 动画 (Argus's motion section = SparkleIcon).
pub const SECTION_MOTION: IconName = IconName::Sparkles;
/// Rail entry of bangumi-data 数据 (dataset = StorageIcon's Database).
pub const SECTION_DATA: IconName = IconName::Database;
/// Rail entry of 缓存 (StorageIcon's Database, the same storage semantic as
/// the row inside; Archive means "archive").
pub const SECTION_CACHE: IconName = IconName::Database;
/// Rail entry of 自动化（MCP） (Argus's AI section = BotIcon).
pub const SECTION_AI: IconName = IconName::Bot;
/// Rail entry of 调试 (Argus has no debug section — its diagnostics live in
/// `about.diagnostics`; Bug is the closest Argus semantic, `BugIcon`).
pub const SECTION_DEBUG: IconName = IconName::Bug;

// -- episode command bar --------------------------------------------------

/// Episode toolbar favourite action. See [`EP_FAVORITE_FILLED`].
pub const EP_FAVORITE: IconName = IconName::Star;
/// The filled twin of [`EP_FAVORITE`] (the subject is collected): the same
/// outline, filled (Argus `StarIcon`/`StarFilledIcon`, `assets.rs:116`).
pub const EP_FAVORITE_FILLED: IconName = IconName::Star;
/// 详情 of the episode bar (`DocumentIcon`).
pub const EP_DETAIL: IconName = IconName::FileText;
/// 访问网页 of the episode bar (ExternalLinkIcon).
pub const EP_WEB: IconName = IconName::ExternalLink;
/// 分享 of the episode bar (Share2; Layers is the layering semantic).
pub const EP_SHARE: IconName = IconName::Share2;

// -- about page ----------------------------------------------------------

/// 开源地址 row (Github; FileText keeps `DocumentIcon`).
pub const ABOUT_REPO: IconName = IconName::Github;
/// Data source. BookOpen is reserved for the guide.
pub const ABOUT_DATA_SOURCE: IconName = IconName::Database;
/// 许可证 row (`DocumentIcon` = FileText).
pub const ABOUT_LICENSE: IconName = IconName::FileText;
/// The repository link card's mark tile (Github; Argus `about.rs:412-424`).
pub const LINK_GITHUB: IconName = IconName::Github;
/// External-link affordance of a link card (ExternalLinkIcon).
pub const LINK_EXTERNAL: IconName = IconName::ExternalLink;
/// Home page link in the website card.
pub const LINK_HOME: IconName = IconName::Globe;
/// The repository card's foot pages (Argus `IssueIcon`/`ReleaseIcon`,
/// `assets.rs:122,124`).
pub const LINK_ISSUES: IconName = IconName::CircleDot;
pub const LINK_RELEASES: IconName = IconName::Tag;

// -- shared widgets -------------------------------------------------------

/// The search affordance (SearchIcon): empty search states, search boxes.
pub const SEARCH_GLYPH: IconName = IconName::Search;
/// The step-increase button of a counter or number box (Argus `PlusIcon`;
/// the text glyph `+` is gone).
pub const STEP_ADD: IconName = IconName::Plus;
/// The step-decrease button of a number box (the `PlusIcon`'s Minus twin).
pub const STEP_SUB: IconName = IconName::Minus;
/// The move-up button of a list row (the text glyph `↑` is gone).
pub const DIALOG_MOVE_UP: IconName = IconName::ArrowUp;
/// The move-down button of a list row (the text glyph `↓` is gone).
pub const DIALOG_MOVE_DOWN: IconName = IconName::ArrowDown;
/// Toast of a plain message (InfoIcon).
pub const TOAST_MESSAGE: IconName = IconName::Info;
/// Toast of a warning (TriangleAlert; warn and error share the glyph).
pub const TOAST_WARN: IconName = IconName::TriangleAlert;
/// Toast of an error (TriangleAlert, in the danger colour).
pub const TOAST_ERROR: IconName = IconName::TriangleAlert;
/// Toast close (X).
pub const TOAST_CLOSE: IconName = IconName::Close;
/// Menu check mark (CheckIcon).
pub const MENU_CHECK: IconName = IconName::Check;
/// Submenu arrow (ChevronRight).
pub const SUBMENU_ARROW: IconName = IconName::ChevronRight;
/// Drop-down arrow (ChevronDown).
pub const SELECT_ARROW: IconName = IconName::ChevronDown;
