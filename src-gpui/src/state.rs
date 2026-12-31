//! Application state. Following Argus, one root entity holds grouped inline
//! sub-structures instead of scattering `Entity` indirections across hot
//! paths; overlays and modals are routed through enums.

use bangumi_core::models::*;
use bangumi_view_logic::prefs::{Prefs, Settings};
use bangumi_view_logic::search::SearchState as SearchLogic;
use bangumi_view_logic::watch::WatchProgress;

use crate::service_holder::ServiceHandle;

/// How a notification toast looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyType {
    Message,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct Toast {
    /// A stable key prevents timer ticks from restarting the entrance animation.
    pub id: u64,
    /// A heading over the text, for a notice that says more than a line
    /// (Argus `dialogs/toasts.rs:311-324`).
    pub title: Option<String>,
    pub message: String,
    pub kind: NotifyType,
    /// Buttons under the text (Argus `toasts.rs:325-334`).
    pub actions: Vec<(String, crate::actions::Action)>,
    pub born: std::time::Instant,
    /// Automatic dismissal deadline. Hover pauses it and leaving resets it to
    /// 2.5 s (Argus `dialogs/toasts.rs:290-303`). Errors require manual dismissal
    /// instead of the five-second timeout in Argus.
    pub expires: Option<std::time::Instant>,
    /// When the exit began; the element is retained 170 ms more so the fade
    /// can finish (Argus `toasts.rs:190-196`).
    pub leaving: Option<std::time::Instant>,
}

/// The dialog currently open, if any.
#[derive(Debug, Clone, PartialEq)]
pub enum ModalKind {
    None,
    /// 评分和吐槽 — the collection editor.
    CollectionEdit(CollectionEdit),
    /// 设置站点 — the bangumi-data site list.
    Sites,
    /// 注销确认.
    LogoutConfirm,
    /// 登录 — the web-login round trip: waiting for the browser
    /// redirect, the token exchange, or a retryable failure.
    Login,
    /// The font family choice dialog (Argus `ModalKind::Fonts`).
    Fonts(FontChoice),
    /// The rich per-episode panel (status buttons + episode details).
    EpisodePop(EpisodePop),
}

/// Stable identity of one dialog panel: the entrance (presence) clock is
/// keyed to it, exactly as Argus keys its `dialog_shown` map by dialog id
/// (`dialogs/frame.rs:807-821`). In-panel state changes — the collection
/// editor's status/privacy toggles — keep the identity, so they can never
/// restart the entrance; a different panel (or the same editor on another
/// subject) is a new identity and enters again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalKey(u8, i64);

impl ModalKind {
    /// Episode popovers share the page's layer. Kit dialogs own a layer.
    pub(crate) fn dialog_key(&self) -> Option<ModalKey> {
        match self {
            Self::None | Self::EpisodePop(_) => None,
            _ => Some(self.presence_key()),
        }
    }

    /// The panel identity this dialog presents under.
    pub fn presence_key(&self) -> ModalKey {
        match self {
            ModalKind::None => ModalKey(0, 0),
            ModalKind::CollectionEdit(edit) => ModalKey(1, edit.subject_id),
            ModalKind::Sites => ModalKey(2, 0),
            ModalKind::LogoutConfirm => ModalKey(3, 0),
            ModalKind::Login => ModalKey(4, 0),
            ModalKind::Fonts(fonts) => ModalKey(6, fonts.role.index() as i64),
            ModalKind::EpisodePop(pop) => ModalKey(5, pop.ep.id),
        }
    }
}

/// Stable identity of one page-level popover — the episode panel (keyed to
/// its episode) and the share menu. Its presence clock is keyed the same
/// way [`ModalKey`] keys a dialog's, so in-panel changes never replay the
/// entrance and a different panel enters again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopKey {
    /// The episode panel of this episode.
    Episode(i64),
    /// The share menu of the command bar.
    Share,
}

/// State of the font choice dialog (Argus `pages/settings/fonts.rs` keeps
/// the same three in its dialog arguments: `role`, `picked`, `query`).
#[derive(Debug, Clone, PartialEq)]
pub struct FontChoice {
    /// The family is chosen for this role.
    pub role: bangumi_view_logic::fonts::FontRole,
    /// The family picked in the list (`None` = the theme's own).
    pub picked: Option<String>,
    /// The search box text.
    pub query: String,
}

/// The episode popup panel anchored at its tile (the popover positions
/// itself from the measured trigger).
#[derive(Debug, Clone, PartialEq)]
pub struct EpisodePop {
    pub ep: bangumi_view_logic::watch::EpisodeForSort,
    /// The tile sits too high for an upward flyout: open below it instead.
    pub flip_down: bool,
    /// A status save is in flight: the segmented bar shows a spinner and
    /// ignores presses until the job lands.
    pub loading: bool,
}

/// State of the collection edit dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct CollectionEdit {
    pub subject_id: i64,
    pub subject_name: String,
    /// A card may already have a title. A successful detail response is
    /// still required before an edit can submit.
    pub detail_pending: bool,
    pub kind: SubjectType,
    pub status: CollectionStatusType,
    /// New entries open with no status selected.
    pub has_status: bool,
    pub rating: i64,
    pub comment: String,
    pub privacy: bool,
    pub saving: bool,
    /// Loaded current entry (for the initial values).
    pub loaded: bool,
}

/// Progress page state.
#[derive(Debug, Clone, Default)]
pub struct ProgressState {
    pub items: Vec<WatchProgress>,
    pub loading: bool,
    /// A late profile response must not retry even a failed first pull.
    /// Successful loads still have their own ledger for subsequent navigation.
    pub(crate) requested: bool,
    pub(crate) air_time_revision: u64,
    pub(crate) air_time_pending: bool,
    pub edits_during_load: Vec<i64>,
    /// The page's local subject-type filter (全部 / 书籍 / 动画 / 三次元).
    /// Page memory only: not a setting, not persisted, and never sent
    /// anywhere — switching it filters the already-loaded list in place.
    pub filter: bangumi_view_logic::watch::ProgressFilter,
}

/// Collection page state.
#[derive(Debug, Clone, Default)]
pub struct CollectionState {
    pub kind_index: usize,
    pub groups: Vec<CollectionGroup>,
    pub loading: bool,
    pub failed: bool,
}

/// Calendar page state.
#[derive(Debug, Clone, Default)]
pub struct CalendarState {
    pub groups: Vec<Calendar>,
    pub loading: bool,
    pub marks_loaded: bool,
    pub order: bangumi_view_logic::calendar::CalendarOrder,
    pub sorted: Vec<(usize, usize)>,
}

impl CalendarState {
    pub fn set_groups(&mut self, mut groups: Vec<Calendar>) {
        // Duplicate weekdays would also duplicate the sticky header ids.
        let mut taken = [false; 8];
        groups.retain(|group| {
            let id = group.weekday.id;
            (1..=7).contains(&id) && !std::mem::replace(&mut taken[id as usize], true)
        });
        for group in &mut groups {
            let mut subjects = std::collections::HashSet::new();
            group.items.retain_mut(|item| {
                item.base.air_weekday = group.weekday.id;
                subjects.insert(item.base.id)
            });
        }
        self.groups = groups;
        self.set_order(self.order);
    }

    pub fn set_order(&mut self, order: bangumi_view_logic::calendar::CalendarOrder) {
        self.order = order;
        self.sorted = order.indices(&self.groups);
    }
}

/// Episode page state.
#[derive(Debug, Clone, Default)]
pub struct EpisodeState {
    /// The id the navigation instance was opened on — the requested one,
    /// which a merged subject's 301 redirect may differ from.
    pub subject_id: i64,
    /// Canonical ID from the cache or API. Zero means unresolved.
    pub canonical_id: i64,
    pub subject: Option<SubjectLarge>,
    pub collection_status: Option<CollectionStatusE>,
    pub progress: Progress,
    /// The chapter page edits local counters until submission. When present, the progress
    /// card's counters take precedence in [`App::book_counters`].
    pub book_chap: i64,
    pub book_vol: i64,
    pub loading: bool,
    pub load_failed: bool,
    pub status_loading: bool,
    pub updating: bool,
    /// Selected streaming site index (bangumi-data).
    pub site_index: usize,
    pub sites: Vec<(String, String)>,
    /// The derived tile model of the episode grid, rebuilt whenever the
    /// episode data changes (`crate::reduce::episode_tiles_refresh`): the
    /// frame draws it, it never rebuilds it (先 reduce 后绘制).
    pub tiles: Vec<(
        bangumi_core::models::EpisodeType,
        Vec<std::rc::Rc<bangumi_view_logic::episode::EpisodeTile>>,
    )>,
    /// The derived EpColor half of the counter rows (`Pink` when the next
    /// unmarked main episode has aired, `bangumi_view_logic::watch::ep_pink`),
    /// rebuilt with the tile model in `crate::reduce::episode_tiles_refresh`.
    pub ep_pink: bool,
    /// A panel requested before the episode data existed (`--modal ep:N`,
    /// the screenshot workflow's pose): the tile label (sort) to open the
    /// pop panel on the moment the tile model first carries it
    /// (`crate::reduce::open_episode_panel_preset`, hooked at the tail of
    /// `crate::reduce::episode_tiles_refresh`).
    pub pending_panel: Option<f64>,
}

/// Detail page data, derived from a loaded subject (no extra requests).
#[derive(Debug, Clone, Default)]
pub struct DetailState {
    pub name: String,
    /// The original name is distinct from the chapter header's display name.
    pub original: String,
    pub name_cn: String,
    pub info: String,
    /// The info rows as (menu label, bare value) pairs — what the copy menu's
    /// named entries copy; `info` stays the shown lines.
    pub info_rows: Vec<(String, String)>,
    pub summary: String,
    pub characters: Vec<Character>,
    pub staff: Vec<Person>,
    pub blogs: Vec<Blog>,
    pub topics: Vec<Topic>,
    pub kind: SubjectType,
}

impl DetailState {
    pub fn from_subject(s: &SubjectLarge) -> Self {
        use bangumi_view_logic::domain;
        use bangumi_view_logic::format::string_one_or_two;
        let kind = s.base.subject_type();
        // Each row is pushed twice: the (label, value) pair feeds the copy
        // menu, the composed line is what the page shows (and what the block
        // copy carries).
        let mut info_rows: Vec<(String, String)> = Vec::new();
        let mut info_lines: Vec<String> = Vec::new();
        // Only a supplied translation gets a separate metadata row, even if the header uses
        // a fallback.
        let name_cn = s.base.name_cn.trim();
        if !name_cn.is_empty() {
            info_rows.push((
                bangumi_core::tr!("pages.detail.rowLabel.nameCn"),
                name_cn.to_owned(),
            ));
            info_lines.push(bangumi_core::tr!(
                "pages.detail.row.nameCn",
                value = name_cn
            ));
        }
        info_rows.push((
            bangumi_core::tr!("pages.detail.rowLabel.type"),
            domain::label(domain::subject_type_key(kind)),
        ));
        info_lines.push(bangumi_core::tr!(
            "pages.detail.row.type",
            value = domain::label(domain::subject_type_key(kind))
        ));
        match kind {
            SubjectType::Anime | SubjectType::Real => {
                if !s.base.air_date.is_empty() && s.base.air_date != "0000-00-00" {
                    info_rows.push((
                        bangumi_core::tr!("pages.detail.rowLabel.airStart"),
                        s.base.air_date.clone(),
                    ));
                    info_lines.push(bangumi_core::tr!(
                        "pages.detail.row.airStart",
                        value = s.base.air_date
                    ));
                }
                if s.base.air_weekday != 0 {
                    info_rows.push((
                        bangumi_core::tr!("pages.detail.rowLabel.airWeekday"),
                        domain::label(domain::weekday_key(s.base.air_weekday)),
                    ));
                    info_lines.push(bangumi_core::tr!(
                        "pages.detail.row.airWeekday",
                        value = domain::label(domain::weekday_key(s.base.air_weekday))
                    ));
                }
                let eps = s.eps.as_ref().map(|e| e.len()).unwrap_or(0);
                info_rows.push((
                    bangumi_core::tr!("pages.detail.rowLabel.eps"),
                    eps.to_string(),
                ));
                info_lines.push(bangumi_core::tr!("pages.detail.row.eps", value = eps));
            }
            SubjectType::Book => {
                info_rows.push((
                    bangumi_core::tr!("pages.detail.rowLabel.saleDate"),
                    s.base.air_date.clone(),
                ));
                info_lines.push(bangumi_core::tr!(
                    "pages.detail.row.saleDate",
                    value = s.base.air_date
                ));
            }
            SubjectType::Music => {
                info_rows.push((
                    bangumi_core::tr!("pages.detail.rowLabel.releaseDate"),
                    s.base.air_date.clone(),
                ));
                info_lines.push(bangumi_core::tr!(
                    "pages.detail.row.releaseDate",
                    value = s.base.air_date
                ));
            }
            SubjectType::Game => {
                info_rows.push((
                    bangumi_core::tr!("pages.detail.rowLabel.issueDate"),
                    s.base.air_date.clone(),
                ));
                info_lines.push(bangumi_core::tr!(
                    "pages.detail.row.issueDate",
                    value = s.base.air_date
                ));
            }
        }
        // Render the complete summary when present. Empty summaries hide the heading as
        // well.
        Self {
            name: string_one_or_two(name_cn, &s.base.name),
            original: s.base.name.clone(),
            name_cn: name_cn.to_owned(),
            info: info_lines.join("\n"),
            info_rows,
            summary: s.base.summary.clone(),
            characters: s.characters.clone(),
            staff: s.staff.clone(),
            blogs: s.blogs.clone(),
            topics: s.topics.clone(),
            kind,
        }
    }
}

/// State of the bangumi-data site dialog: the panel's staging rows
/// (`bangumi_view_logic::sites_dialog::SiteRow`, one per `siteMeta` site
/// with its enable checkbox). Staging only — nothing reaches the saved
/// `sites_enabled_order` until 保存 (the pure model is
/// `bangumi_view_logic::sites_dialog`).
#[derive(Debug, Clone, Default)]
pub struct SitesState {
    pub rows: Vec<bangumi_view_logic::sites_dialog::SiteRow>,
}

/// The installed font families the choice dialog lists, and the interface
/// language their names were read in (Argus `overlay.fonts`). The text
/// system enumerates them when the dialog opens; the dialog's searches keep
/// using the list until a new one is read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FontsCatalog {
    /// The locale tag the names were read in ("" = none read yet).
    pub read_in: String,
    pub families: std::rc::Rc<Vec<bangumi_view_logic::fonts::Family>>,
}

/// A drop-down list that is open, and what its trigger chose (Argus
/// `src-gpui/src/frontend/widgets.rs:41-97`).
#[derive(Debug, Clone)]
pub struct OpenSelect {
    pub kind: crate::actions::SelectKind,
    /// Label and what choosing it does (reducer-assembled).
    pub options: Vec<(String, crate::actions::Action)>,
    pub selected: Option<usize>,
    /// The row the keyboard rides (and where the list opens).
    pub active: usize,
    /// The press height (window content coordinates) that anchors the list:
    /// the trigger's box is measured at render where GPUI offers no
    /// probe.
    pub press_y: f32,
    /// The entrance clock: 167 ms `ease_out` unroll (Argus `widgets.rs:1630-1644`).
    pub opened: std::time::Instant,
}

/// A popup menu anchored at a point in the window.
#[derive(Debug, Clone)]
pub struct PopupMenu {
    /// Where the menu opens from (window content coordinates): the pointer
    /// for a context menu, the trigger's corner for a button menu. The panel
    /// is placed against it at render (Argus `menus.rs:386-410`).
    pub anchor: (f32, f32),
    pub title: Option<String>,
    pub items: Vec<MenuItem>,
    /// The entrance clock (`flyout-in`, Argus `menus.rs:24`).
    pub opened: std::time::Instant,
    /// Where the keyboard sits (Argus `menus.rs:31-39`).
    pub focus: bangumi_view_logic::menu_layout::MenuFocus,
    /// Menus reveal focus on key movement. A picker starts on its selection.
    pub focus_visible: bool,
    /// The open submenu, if any (`menus.rs:53-77`).
    pub sub: Option<OpenSubmenu>,
    /// The entry the pointer is on; what the hover delay will open/close.
    pub hover: Vec<usize>,
    /// Generation of the hover schedule. Each top-entry hover queues a
    /// submenu timer under a new generation, and entering a menu surface
    /// supersedes whatever was pending (Argus `menus.rs:898-921, 1392-1394`).
    pub hover_epoch: u64,
}

/// A submenu opened beside its owner (Argus `menus.rs:53-77`). `origin` and
/// `on_left` are what the renderer measured last frame — placement is layout
/// and stays out of the reducer, the same way the segment pill rides its
/// measured track.
#[derive(Debug, Clone)]
pub struct OpenSubmenu {
    /// The top-level item that owns it.
    pub owner: usize,
    pub opened: std::time::Instant,
    pub origin: Option<(f32, f32)>,
    pub on_left: bool,
}

/// Popup menu entry (Argus `src-gpui/src/frontend.rs:270-285`).
#[derive(Debug, Clone)]
pub struct MenuItem {
    pub label: String,
    /// What choosing it does; none for separators and submenu owners.
    pub action: Option<crate::actions::Action>,
    pub icon: Option<gpui_kit::assets::IconName>,
    pub disabled: bool,
    /// A persistent toggle shows a check, a single choice shows a leading bar.
    pub checked: bool,
    pub danger: bool,
    /// Short trailing note (`font(12)`, Argus `menus.rs:1292-1329`).
    pub hint: Option<String>,
    /// Trailing detail, e.g. a `n/m` count beside a submenu owner.
    pub detail: Option<String>,
    pub stay: bool,
    pub separator: bool,
    pub children: Vec<MenuItem>,
}

impl MenuItem {
    /// A plain entry: choosing it runs `action` and closes the menu.
    pub fn item(label: impl Into<String>, action: crate::actions::Action) -> Self {
        Self {
            label: label.into(),
            action: Some(action),
            icon: None,
            disabled: false,
            checked: false,
            danger: false,
            hint: None,
            detail: None,
            stay: false,
            separator: false,
            children: Vec::new(),
        }
    }

    /// A separator line (kept only between entries — `menu_layout::tidy_keep`).
    pub fn separator() -> Self {
        Self {
            label: String::new(),
            action: None,
            icon: None,
            disabled: false,
            checked: false,
            danger: false,
            hint: None,
            detail: None,
            stay: false,
            separator: true,
            children: Vec::new(),
        }
    }

    pub fn heading(label: String) -> Self {
        Self {
            label,
            disabled: true,
            separator: false,
            ..Self::separator()
        }
    }

    pub fn is_heading(&self) -> bool {
        self.disabled && !self.separator && self.action.is_none() && self.children.is_empty()
    }

    pub(crate) fn is_calendar_choice(&self) -> bool {
        matches!(self.action, Some(crate::actions::Action::CalendarOrder(_)))
    }

    /// A submenu owner: its children open beside it (Argus `menus.rs:901`).
    pub fn parent(label: impl Into<String>, children: Vec<MenuItem>) -> Self {
        Self {
            label: label.into(),
            action: None,
            icon: None,
            disabled: false,
            checked: false,
            danger: false,
            hint: None,
            detail: None,
            stay: false,
            separator: false,
            children,
        }
    }

    /// A checkable entry that stays open (`stay`) and flips where it is drawn.
    pub fn check(label: impl Into<String>, action: crate::actions::Action, checked: bool) -> Self {
        Self {
            checked,
            stay: true,
            ..Self::item(label, action)
        }
    }

    /// Marks the entry as a destructive action (Argus `frontend.rs:275`).
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// The keyboard-relevant shape (Argus `menus.rs:163-169`).
    pub fn entry(&self) -> bangumi_view_logic::menu_layout::Entry {
        bangumi_view_logic::menu_layout::Entry {
            separator: self.separator,
            disabled: self.disabled,
            has_children: !self.children.is_empty(),
        }
    }
}

/// The keyboard shapes of one level of entries (Argus `menus.rs:163-169`).
pub fn menu_entries(items: &[MenuItem]) -> Vec<bangumi_view_logic::menu_layout::Entry> {
    items.iter().map(MenuItem::entry).collect()
}

/// Separators only between items, one at a time, at every level (Argus
/// `menus.rs:172-185`; the rule lives in `menu_layout::tidy_keep`).
pub fn tidy_menu(items: Vec<MenuItem>) -> Vec<MenuItem> {
    let keep = bangumi_view_logic::menu_layout::tidy_keep(
        &items.iter().map(|item| item.separator).collect::<Vec<_>>(),
    );
    items
        .into_iter()
        .zip(keep)
        .filter(|(_, keep)| *keep)
        .map(|(mut item, _)| {
            item.children = tidy_menu(item.children);
            item
        })
        .collect()
}

impl PopupMenu {
    /// A menu opened at `anchor`, taking the keyboard on the first entry that
    /// can have it (Argus `menus.rs:31-32`).
    pub fn open(anchor: (f32, f32), title: Option<String>, items: Vec<MenuItem>) -> Self {
        let items = tidy_menu(items);
        let first = bangumi_view_logic::menu_layout::enabled(&menu_entries(&items))
            .first()
            .copied();
        Self {
            anchor,
            title,
            items,
            opened: std::time::Instant::now(),
            focus: first
                .map(bangumi_view_logic::menu_layout::MenuFocus::Top)
                .unwrap_or(bangumi_view_logic::menu_layout::MenuFocus::None),
            focus_visible: false,
            sub: None,
            hover: Vec::new(),
            hover_epoch: 0,
        }
    }

    /// The entries of the level the keyboard sits in (Argus `menus.rs:1051`).
    pub fn focus_entries(&self) -> Vec<bangumi_view_logic::menu_layout::Entry> {
        let in_sub = matches!(
            self.focus,
            bangumi_view_logic::menu_layout::MenuFocus::Tab
                | bangumi_view_logic::menu_layout::MenuFocus::Sub(_)
        ) && self.sub.is_some();
        if in_sub {
            self.sub
                .as_ref()
                .and_then(|sub| self.items.get(sub.owner))
                .map(|owner| menu_entries(&owner.children))
                .unwrap_or_default()
        } else {
            menu_entries(&self.items)
        }
    }

    /// The focused index in its level, if any.
    pub fn focus_index(&self) -> Option<usize> {
        match self.focus {
            bangumi_view_logic::menu_layout::MenuFocus::Top(index)
            | bangumi_view_logic::menu_layout::MenuFocus::Sub(index) => Some(index),
            _ => None,
        }
    }

    /// Whether the keyboard sits in the open submenu.
    pub fn in_sub(&self) -> bool {
        matches!(
            self.focus,
            bangumi_view_logic::menu_layout::MenuFocus::Tab
                | bangumi_view_logic::menu_layout::MenuFocus::Sub(_)
        ) && self.sub.is_some()
    }

    /// The focused entry as a path (top index, then submenu index).
    pub fn focus_path(&self) -> Option<Vec<usize>> {
        match self.focus {
            bangumi_view_logic::menu_layout::MenuFocus::Top(index) => Some(vec![index]),
            bangumi_view_logic::menu_layout::MenuFocus::Sub(index) => {
                self.sub.as_ref().map(|sub| vec![sub.owner, index])
            }
            _ => None,
        }
    }

    /// The entry at `path`, one or two levels deep.
    pub fn entry_at(&self, path: &[usize]) -> Option<&MenuItem> {
        let [first, rest @ ..] = path else {
            return None;
        };
        let item = self.items.get(*first)?;
        match rest {
            [] => Some(item),
            [second] => item.children.get(*second),
            _ => None,
        }
    }

    /// The entry at `path`, mutable.
    pub fn entry_at_mut(&mut self, path: &[usize]) -> Option<&mut MenuItem> {
        let [first, rest @ ..] = path else {
            return None;
        };
        let item = self.items.get_mut(*first)?;
        match rest {
            [] => Some(item),
            [second] => item.children.get_mut(*second),
            _ => None,
        }
    }
}

/// What the settings page knows of recorded AI accesses (Argus
/// `held.ai_access: Heard<AccessStatus>`, `frontend/held.rs:123`): the
/// audit-log poll lands with the settings page's arrival, so `Unchecked`
/// stands until then ("正在检查", Argus `settings.ai.state.checking`).
#[derive(Debug, Clone, PartialEq)]
pub enum McpAccess {
    /// No poll has landed yet.
    Unchecked,
    /// The poll landed with the last recorded activity, if any.
    Checked(Option<bangumi_view_logic::ai_access::Activity>),
}

/// Select the welcome or expired-session illustration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GuideImage {
    #[default]
    Welcome,
    Unauthorized,
}

/// The whole desktop state of the application.
pub struct App {
    pub service: ServiceHandle,
    pub settings: Settings,
    pub prefs: Prefs,
    /// Dataset version displayed in settings.
    pub data_version: bangumi_view_logic::data_version::DataVersion,
    /// The selectable hardware graphics adapters the 渲染 GPU list shows
    /// (设置-动画; listed in the background as the settings page opens, Argus
    /// `held.settings.graphics_adapters`).
    pub graphics_adapters: Vec<bangumi_view_logic::graphics::SelectedAdapter>,
    /// The AI access status card's reading of the audit log (Argus
    /// `settings/ai.rs::ai_status_card` polls it while shown).
    pub mcp_access: McpAccess,
    pub page: bangumi_view_logic::Page,
    /// Where the back/forward gestures can retrace, and the temporary tab
    /// whose lifecycle follows them.
    pub nav: bangumi_view_logic::nav_history::NavHistory,
    /// Where the login guide was entered from (the 游客出口 restore path):
    /// recorded on arrival — before the guide clears the navigation history
    /// — so 游客访问 can restore the source page instead of landing on a
    /// fixed one. `None` = no real page behind the guide (首启引导).
    pub login_guide_origin: Option<bangumi_view_logic::nav_history::NavEntry>,
    /// The figure this guide presentation shows (default: welcome art).
    pub login_guide_image: GuideImage,
    pub progress: ProgressState,
    pub collection: CollectionState,
    pub calendar: CalendarState,
    /// Successful initial page loads in this session.
    pub pulled: bangumi_view_logic::first_open::PulledSets,
    pub search: SearchLogic,
    pub episode: EpisodeState,
    /// Session-local refusals also gate collection actions on search cards.
    pub unavailable_subjects: std::collections::HashSet<i64>,
    pub detail: DetailState,
    /// The book progress pushes in flight (`Action::UpdateBook` runs one
    /// per subject at a time) and the subjects whose counters stepped
    /// again while their push was still flying — the landing pushes the
    /// latest counters once more, so a fast repeat of the `+` mark never
    /// drops a step. The set doubles as the book pages' busy flag.
    pub book_pushing: std::collections::HashSet<i64>,
    pub book_push_queued: std::collections::HashSet<i64>,
    /// The counters the server last accepted, per subject (Chap., Vol.):
    /// seeded with the collection entry / progress list and re-stamped on
    /// every landing. The API rejects a push that repeats them, so an
    /// update that changes nothing is answered with its own notice before
    /// any request goes out.
    pub book_saved: std::collections::HashMap<i64, (i64, i64)>,
    /// The web-login attempt in flight: the dialog behind the
    /// login screen reads its phase.
    pub login: bangumi_view_logic::login::LoginFlow,
    pub modal: ModalKind,
    pub sites: SitesState,
    /// Installed families for the font choice dialog.
    pub fonts: FontsCatalog,
    pub menu: Option<PopupMenu>,
    /// The open drop-down list (Argus `widgets.rs:41-55`).
    pub select: Option<OpenSelect>,
    /// A list still rolling up (83 ms — Argus `widgets.rs:1632-1644`).
    pub select_leaving: Option<(OpenSelect, std::time::Instant)>,
    /// The share popover (anchored to the share button) is open.
    pub share_menu_open: bool,
    pub toasts: Vec<Toast>,
    /// Monotonic toast ids: the element key must be stable across frames.
    pub next_toast_id: u64,
    pub user: Option<User>,
    pub offline: bool,
    pub loading: bool,
    /// A manual refresh (the page-bar button) is in flight: its
    /// completion gets the toast, an automatic cache-first load stays quiet.
    pub manual_refresh: bool,
    /// Force refresh on the next page visit (F5).
    pub dirty: bool,
    /// Current window size, used to clamp popup placement.
    pub window_size: (f32, f32),
    /// The demo-schedule fallback has been explained this session.
    pub calendar_fallback_notified: bool,
}

impl App {
    pub fn new(service: ServiceHandle) -> Self {
        let settings = service.read(|s| s.load_settings());
        let prefs = service.read(|s| s.load_prefs());
        let user = service.read(|s| s.current_user());
        // Initialize version, date and availability from disk. Later checks refresh them
        // through JobResult::BangumiData.
        let data_version = service.read(|s| {
            let config = s.load_data_config();
            bangumi_view_logic::data_version::DataVersion {
                version: config.version,
                has_data: s.dataset_present(),
                latest: None,
                last_update: config.last_update,
            }
        });
        // In top navigation mode 用户/设置/关于 are temporary tabs of the
        // More menu, same as 章节/详情; the side rail's bottom group keeps
        // them ordinary pages. The history decides by the mode it is told.
        let mut nav = bangumi_view_logic::nav_history::NavHistory::new();
        nav.set_top_nav(!prefs.nav_on_side());
        Self {
            service,
            settings,
            prefs,
            data_version,
            graphics_adapters: Vec::new(),
            mcp_access: McpAccess::Unchecked,
            page: bangumi_view_logic::Page::Calendar,
            nav,
            login_guide_origin: None,
            login_guide_image: GuideImage::default(),
            progress: ProgressState::default(),
            collection: CollectionState::default(),
            calendar: CalendarState::default(),
            pulled: bangumi_view_logic::first_open::PulledSets::default(),
            search: SearchLogic::default(),
            episode: EpisodeState::default(),
            unavailable_subjects: Default::default(),
            detail: DetailState::default(),
            book_pushing: Default::default(),
            book_push_queued: Default::default(),
            book_saved: Default::default(),
            login: bangumi_view_logic::login::LoginFlow::default(),
            modal: ModalKind::None,
            sites: SitesState::default(),
            fonts: FontsCatalog::default(),
            menu: None,
            select: None,
            select_leaving: None,
            share_menu_open: false,
            toasts: Vec::new(),
            next_toast_id: 0,
            user,
            offline: false,
            loading: false,
            manual_refresh: false,
            dirty: true,
            window_size: (1060., 720.),
            calendar_fallback_notified: false,
        }
    }

    /// The temporary tab on show (章节/详情/登录); it lingers across ordinary
    /// navigation and closes when the back gesture steps out of it.
    pub fn temp_tab(&self) -> Option<bangumi_view_logic::page::Page> {
        self.nav.temp_tab()
    }

    /// Whether the visible page should show the refresh spinner.
    pub fn page_busy(&self) -> bool {
        use bangumi_view_logic::page::Page;
        self.loading
            || match self.page {
                Page::Progress => self.progress.loading,
                Page::Collection => self.collection.loading,
                Page::Calendar => self.calendar.loading,
                Page::Search => self.search.page().loading,
                Page::Episode | Page::Detail => self.episode.loading,
                _ => false,
            }
    }

    /// A drop-down (including its closing animation) belongs to the layer
    /// that opened it. A new dialog must not inherit its input or choices.
    pub(crate) fn set_modal(&mut self, modal: ModalKind) {
        if self.modal.dialog_key() != modal.dialog_key() {
            self.select = None;
            self.select_leaving = None;
        }
        self.modal = modal;
    }

    pub fn notify(&mut self, message: impl Into<String>, kind: NotifyType) {
        let born = std::time::Instant::now();
        // At most four on screen: the oldest goes before a new one comes
        // (Argus `dialogs/toasts.rs:135-155` marks it leaving, so its exit
        // plays out under the newcomer).
        if self.toasts.iter().filter(|t| t.leaving.is_none()).count() >= 4 {
            // Errors stay until their close button, so the cap
            // evicts the oldest notice that leaves on its own anyway first
            // and touches an error only when all four are errors — the cap
            // itself still holds.
            let oldest_plain = self
                .toasts
                .iter()
                .enumerate()
                .filter(|(_, t)| t.leaving.is_none() && t.kind != NotifyType::Error)
                .min_by_key(|(_, t)| t.born)
                .map(|(i, _)| i);
            let oldest = oldest_plain.or_else(|| {
                self.toasts
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.leaving.is_none())
                    .min_by_key(|(_, t)| t.born)
                    .map(|(i, _)| i)
            });
            if let Some(i) = oldest {
                self.toasts[i].leaving = Some(born);
            }
        }
        self.toasts.push(Toast {
            id: self.next_toast_id,
            title: None,
            message: message.into(),
            kind,
            actions: Vec::new(),
            born,
            // Errors never expire automatically.
            expires: match kind {
                NotifyType::Error => None,
                NotifyType::Message | NotifyType::Warn => {
                    Some(born + std::time::Duration::from_millis(2500))
                }
            },
            leaving: None,
        });
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
    }

    /// The close button: the notice starts leaving now (Argus
    /// `toasts.rs:361-368`).
    pub fn dismiss_toast(&mut self, id: u64) {
        if let Some(toast) = self
            .toasts
            .iter_mut()
            .find(|t| t.id == id && t.leaving.is_none())
        {
            toast.leaving = Some(std::time::Instant::now());
        }
    }

    /// The quarter-second clock: notices that are due leave, and gone ones
    /// (170 ms after their exit began) are dropped (Argus
    /// `dialogs/toasts.rs:180-196`).
    pub fn tick_toasts(&mut self) -> bool {
        let now = std::time::Instant::now();
        let mut changed = false;
        for toast in &mut self.toasts {
            if toast.leaving.is_none() && toast.expires.is_some_and(|at| at <= now) {
                toast.leaving = Some(now);
                changed = true;
            }
        }
        let before = self.toasts.len();
        self.toasts.retain(|t| {
            t.leaving
                .is_none_or(|at| now.duration_since(at) < std::time::Duration::from_millis(170))
        });
        changed || before != self.toasts.len()
    }

    pub fn subject_blocked(&self, id: i64) -> bool {
        self.unavailable_subjects.contains(&id)
            || (self.episode.subject_id == id
                && self.episode.load_failed
                && self.episode.subject.is_none())
    }

    pub fn subject_hint(&self) -> &'static str {
        if self.unavailable_subjects.contains(&self.episode.subject_id) {
            "pages.episode.unavailable"
        } else if self.episode.load_failed {
            "pages.episode.failed"
        } else {
            "pages.episode.empty"
        }
    }

    pub fn detail_ready(&self) -> bool {
        self.episode.subject.is_some()
            && !self.episode.loading
            && !self.subject_blocked(self.episode.subject_id)
    }

    pub fn is_login(&self) -> bool {
        self.service.read(|s| s.is_login())
    }

    /// The local book counters of `subject_id` — `(Chap., Vol.)` — as one
    /// read rule for every surface that shows them (the progress card's
    /// fields, the book chapter page's edit rows) and for the 更新 button's
    /// submit gather (`Action::UpdateBook`): the progress list's card item
    /// comes first (it is the same user datum the collection entry carries),
    /// and the episode page's counters stand in for a subject with no card
    /// (a collected book outside the watching list). `None` = neither store
    /// knows the subject.
    pub fn book_counters(&self, subject_id: i64) -> Option<(i64, i64)> {
        if let Some(item) = self
            .progress
            .items
            .iter()
            .find(|i| i.subject_id == subject_id)
        {
            return Some((item.chap_status, item.vol_status));
        }
        (self.episode.subject_id == subject_id)
            .then_some((self.episode.book_chap, self.episode.book_vol))
    }
}
