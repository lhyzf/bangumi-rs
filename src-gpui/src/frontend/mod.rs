//! The GPUI interface shell: Argus-style navigation (top or side, switchable),
//! temporary page entries after a separator, a thin status bar carrying the
//! user info, and the overlay layer (menus, dialogs, episode panel).
//!
//! Motion: page content slides in from the new tab's direction without fading
//! (`shift.rs`), dialogs carry the WinUI presence pose about their centre
//! (`widgets/modal.rs`), toasts slide in and out on the quarter-second clock,
//! and the side rail morphs its width (all curves from `theme::motion`).

use crate::actions::{Action, Effect, Job, JobResult, OfflineSkip};
use crate::reduce::{apply_result, reduce, run_job};
use crate::state::{App, ModalKind, PopKey};
use crate::theme::{self, Palette};
use crate::widgets::*;
use bangumi_view_logic::page::Page;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use self::pages::CollectionZoom;
use self::pages::calendar::{GroupScroll, ZoomSwap};
use self::pages::section_rail::SectionRail;

/// A dialog that was closed and is playing its exit (Argus
/// `dialogs/frame.rs`'s `dialog_leaving`): its kind, when it first showed and
/// when the exit began. The pose resumes from where the entrance had got to.
#[derive(Clone)]
pub struct LeavingModal {
    pub kind: ModalKind,
    pub shown: Instant,
    pub leaving: Instant,
}

/// A page-level popover that was closed and is playing its exit — the
/// episode panel and the share menu, under the same rule as
/// [`LeavingModal`] (Argus `dialogs/presence.rs`'s `dialog_leaving`): its
/// identity, when it first showed and when the exit began. The pose
/// resumes from where the entrance had got to. `flip_down` freezes the
/// episode panel's anchor flip so the leaving panel keeps the side it
/// opened on.
#[derive(Clone)]
pub struct LeavingPop {
    pub key: PopKey,
    pub shown: Instant,
    pub leaving: Instant,
    pub flip_down: bool,
}

/// One frame of a page-level popover's presence ([`View::pop_presence`]):
/// whether the popover stays mounted, the pose to paint it with (`None` at
/// rest and under reduced motion — whole pixels) and the anchor flip to
/// place it by (frozen through the exit).
pub(in crate::frontend) struct PopPresence {
    pub mounted: bool,
    pub pose: Option<gpui_kit::LiveTransformValue>,
    pub flip_down: bool,
}

/// How long a page takes to enter after a page change, as long as the
/// navigation's selection takes to glide to its tab (`theme::ease_enter`).
/// Argus `frontend/widgets.rs:1855`.
pub(crate) const PAGE_ENTER: Duration = Duration::from_millis(250);

/// The page lists' choreography (`widgets::flip::KeyedList`): one keyed list
/// per animated page list, each keeping the data of the keys still fading
/// out — the flip ghosts — until `sync` drops them. Keys are stable data ids
/// (`subject_id`, `ep_id`, site keys), never frame-derived (the element-id
/// rule), so a ghost keeps its element identity to its last frame.
pub struct PageLists {
    pub progress: KeyedList<bangumi_view_logic::watch::WatchProgress>,
    pub collection: KeyedList<bangumi_core::models::SubjectBaseE>,
    pub calendar: KeyedList<bangumi_core::models::SubjectForCalendar>,
    pub search: KeyedList<bangumi_core::models::SubjectForSearch>,
    pub tiles: KeyedList<std::rc::Rc<bangumi_view_logic::episode::EpisodeTile>>,
    pub sites: KeyedList<(String, String)>,
    pub characters: KeyedList<bangumi_core::models::Character>,
    pub staff: KeyedList<bangumi_core::models::Person>,
    pub blogs: KeyedList<bangumi_core::models::Blog>,
    pub topics: KeyedList<bangumi_core::models::Topic>,
    /// The whole-view crossfades of the two pages whose set is swapped by a
    /// choice (the collection type, the search category).
    pub collection_fade: ViewCrossfade,
    pub search_fade: ViewCrossfade,
}

impl Default for PageLists {
    fn default() -> Self {
        Self {
            progress: KeyedList::new("progress"),
            collection: KeyedList::new("collection"),
            calendar: KeyedList::new("calendar"),
            search: KeyedList::new("search"),
            // Show the full episode set without staggering hundreds of tiles.
            tiles: KeyedList::with_policy("episode-tiles", EnterPolicy::Never),
            sites: KeyedList::new("sites"),
            characters: KeyedList::new("detail-characters"),
            staff: KeyedList::new("detail-staff"),
            blogs: KeyedList::new("detail-blogs"),
            topics: KeyedList::new("detail-topics"),
            collection_fade: ViewCrossfade::new(),
            search_fade: ViewCrossfade::new(),
        }
    }
}

/// The id the entering page reports its slide under: scroll containers use
/// the address of their state, which is never 1 (Argus `widgets.rs:1858`).
const PAGE_MOTION: usize = 1;

pub struct View {
    pub app: App,
    pub search_input: Entity<InputState>,
    /// The font dialog's search box (Argus `appearance::FONT_SEARCH`).
    pub font_search_input: Entity<InputState>,
    /// The font dialog's family list scroll (Argus `overlay.fonts.scroll`).
    pub font_list_scroll: gpui_kit::UniformListScrollHandle,
    pub comment_input: Entity<TextareaState>,
    pub subs: Vec<Subscription>,
    /// When the current page switch happened: the entrance clock. It is
    /// re-timed until the page has been presented (`hold_entrance`).
    pub page_switched: Instant,
    /// Which way the current page slid in: sign of the nav-order difference
    /// with the previous page (0 on startup: no entrance).
    pub page_direction: f32,
    /// Set by the entrance probe whenever a frame only measured layout; the
    /// slide waits for the first presented frame (Argus `widgets.rs:1795-1805`).
    pub page_unseen: Rc<Cell<bool>>,
    /// A page change needs `hold_entrance` armed at the next render.
    pub page_enter_pending: bool,
    /// This window's Kit dialog, retained through the exit animation.
    modal_host: Option<gpui_kit::component::dialog::DialogId>,
    dialog_toasts: toasts::DialogToasts,
    /// When the current dialog first rendered (its presence clock, Argus
    /// `dialogs/frame.rs:807-845` `dialog_shown`), keyed to the panel it
    /// belongs to: in-panel state changes share the clock and never restart
    /// the entrance (Argus keys its map by dialog id the same way).
    pub modal_shown: Option<(crate::state::ModalKey, Instant)>,
    /// The dialog playing its exit, if any.
    pub modal_leaving: Option<LeavingModal>,
    /// When each open page-level popover first rendered (its presence
    /// clock), keyed to the panel it belongs to: the dialogs' `modal_shown`
    /// rule applied to the episode panel and the share menu. One entry per
    /// open popover at most (they can coexist).
    pub pop_shown: Vec<(PopKey, Instant)>,
    /// The page-level popovers playing their exits (at most one per popover
    /// identity; a re-open cancels its own exit).
    pub pop_leaving: Vec<LeavingPop>,
    /// The dim shared by all dialogs (Argus `dialogs/scrim.rs`).
    pub scrim: ScrimState,
    /// Content size requested at startup; used to measure the window frame.
    pub expected_content: (f32, f32),
    /// Outer-vs-content difference measured on the first frame.
    pub frame_delta: Option<(f32, f32)>,
    pub last_saved_bounds: (f32, f32, f32, f32),
    /// Whether the window was maximized the last frame — the `window` bag's
    /// `maximized`, with the bounds above the *normal* placement (Argus
    /// `window_state.rs`).
    pub last_saved_maximized: bool,
    /// Whether the viewport changed size this frame (a live window resize):
    /// the nav marker must track its target 1:1 instead of gliding.
    pub viewport_resized: bool,
    /// One handle per permanent page or temporary visit, owned by navigation.
    pub page_scrollers: bangumi_view_logic::scroll_slots::SlotMap<gpui_kit::ScrollHandle>,
    /// Interval input of the settings page.
    pub interval_input: Option<Entity<InputState>>,
    /// Font-size input of the settings page (its number box).
    pub font_size_input: Option<Entity<InputState>>,
    /// Interface-scale input of the settings page (its number box).
    pub ui_scale_input: Option<Entity<InputState>>,
    /// Custom proxy URL input.
    pub proxy_input: Option<Entity<InputState>>,
    /// The book card's editable Chap./Vol. fields — one input per card and
    /// counter, keyed `(subject_id, is_chap)`. They mirror the committed
    /// counter whenever they are not being edited (`pages/progress/input.rs`).
    /// Drafts belong to one page *instance* and are dropped when the nav slot
    /// below moves on.
    pub book_count_inputs: std::collections::HashMap<(i64, bool), Entity<InputState>>,
    /// The navigation instance [`Self::book_count_inputs`] was built for
    /// (`bangumi_view_logic::nav_history`'s slot). A different slot clears
    /// the drafts — the one cleanup point of both surfaces
    /// (`pages/progress/input.rs`, `Self::sync_book_count_drafts`).
    pub book_count_instance: Option<bangumi_view_logic::scroll_slots::ScrollSlot>,
    /// The settings page's section rail: its scroll, the section marked and
    /// the search filter (`pages/section_rail.rs`).
    pub settings_rail: SectionRail,
    /// Calendar geometry for sticky headings and weekday jumps. Keep the
    /// scroll handle tied to the current navigation entry.
    pub calendar_groups: GroupScroll,
    /// The schedule's zoomed-out group picker (
    /// `pages/calendar/zoom.rs`).
    pub calendar_zoom: ZoomSwap,
    /// Zoom out to pick a collection status group.
    pub collection_zoom: CollectionZoom,
    /// The page lists' choreography (`widgets::flip`, [`PageLists`]).
    pub lists: PageLists,
    /// The search page's result-grid auto-load bookkeeping
    /// (`pages/search/mod.rs`): `search_more_armed` — the scroller has
    /// moved since the last page request (the fresh bottom gesture that
    /// re-tries a parked failure); `search_more_pending` — a next-frame
    /// dispatch is already scheduled (requests never stack);
    /// `search_last_scroll` — the offset last probed, so a scrollbar drag
    /// or keyboard scroll counts as the gesture too.
    pub search_more_armed: bool,
    pub search_more_pending: bool,
    pub search_last_scroll: f32,
    /// The result count the auto-load probe last saw: the bounds it reads
    /// are measured a frame behind, so the probe waits one frame after the
    /// rows change before judging them (`pages/search/mod.rs`).
    pub search_probe_rows: usize,
    /// Where the episode grid's group row-blocks were drawn last frame
    /// (`pages/episode/tiles.rs`): `y0 = window y + scroll` per group, the
    /// rows the window shows follow from it exactly.
    pub tile_row_probes: Rc<RefCell<Vec<f32>>>,
    /// The episode panel tile last open (and when): its row keeps drawing
    /// for the flyout's exit after the panel closes.
    pub ep_pop_recent: Option<(i64, Instant)>,
    /// Resident memory of the app (bytes), sampled for the status bar.
    pub memory: u64,
    /// Only one audit tail read can be outstanding, even on slow storage.
    mcp_poll_pending: bool,
    pub last_bounds_save: Instant,
    /// The OS appearance last seen (for the "system" theme mode).
    pub system_dark: bool,
    /// The screenshot workflow's offline pose (`--modal offline`): mutes
    /// the network probe so the indicator holds still for the camera.
    pub pose_offline: bool,
    /// Unix timestamp in seconds of the last daily identity check.
    pub last_session_renew: i64,
    /// The appearance currently applied to the UI and component theme.
    pub last_theme: Option<theme::ThemeMode>,
    /// The font size currently applied to the type scale.
    pub last_font_size: Option<i64>,
    /// The font families currently applied to the theme.
    pub last_families: Option<(Option<String>, Option<String>)>,
    /// The language setting currently applied to the catalogs.
    pub last_language: Option<String>,
    /// The interface scale currently applied to the window's content zoom.
    pub last_ui_scale: Option<i64>,
    /// The title row's drag gesture is armed (a press no control took;
    /// `caption.rs` turns the first motion into a window move).
    pub title_drag_armed: bool,
    /// The nav splitter's drag: where it started and the width it carries.
    pub nav_drag: Option<shell::NavDrag>,
    /// The side rail's width transition, sampled once per frame by `render`.
    pub nav_morph: gpui_kit::base::motion::TransitionState<f32>,
    /// Animated sidebar width for this frame. Grids use the target width
    /// for column counts. Direct splitter drags bypass the animation.
    pub nav_morph_draw: Option<f32>,
    /// The back arrow's show/hide morph (page-bar leading, `page_bar.rs`):
    /// the slot's width fraction on `transition_slow` and the glyph's fade
    /// on its linear twin (Argus `layout.rs:274-300` width-morph pair).
    /// Caller-owned so the morph survives the slot unmounting while hidden.
    pub back_morph: gpui_kit::base::motion::TransitionState<f32>,
    pub back_morph_fade: gpui_kit::base::motion::TransitionState<f32>,
    /// The page bar's measured end controls, bar and drag stretch (Argus
    /// `layout.rs:2436-2468` `track_bar`): recorded from the paint pass,
    /// read by `fit_toolbar` on the next frame.
    pub bar_regions: Rc<RefCell<[gpui_kit::Bounds<gpui_kit::Pixels>; 3]>>,
    /// The "More" button's measured bounds (Argus `anchor_probe(MORE, …)`,
    /// `layout.rs:1298`): its menu hangs from the button's corner, not from
    /// the pointer.
    pub more_bounds: Rc<RefCell<gpui_kit::Bounds<gpui_kit::Pixels>>>,
    /// The page bar's compact level and what it learned (Argus
    /// `widgets.rs:163-178`).
    pub toolbar_fit: Rc<RefCell<shell::ToolbarFit>>,
    /// While the bar settles on a level, a frame that does not fit is only
    /// measured (Argus `track_bar`, `defer_presentation_until_layout`).
    pub bar_settling: Rc<Cell<bool>>,
    /// The window's key focus, tracked on the root (Argus `nav.focus`,
    /// `frontend.rs:708`, tracked on `argus-root`, `layout.rs:2361`): with
    /// nothing focused gpui dispatches keys and actions only to the
    /// synthetic dispatch root, and everything below — the copy chord and
    /// the menu keys — goes unheard. The root takes the
    /// focus at startup and back whenever it is vacant.
    pub root_focus: gpui_kit::FocusHandle,
    /// The collection-edit dialog's content shield: while the entry loads
    /// the mask keeps the content inert and this handle holds the key focus
    /// in place of a content control (Escape stays routed to the dialog,
    /// which a focus outside it would break).
    pub edit_shield_focus: gpui_kit::FocusHandle,
    /// The subject whose loading mask last took [`Self::edit_shield_focus`]:
    /// one steal per load, so a focus the user gives the footer afterwards
    /// is kept.
    pub edit_shield_for: Option<i64>,
}

mod bounce;
mod overlays;
pub mod pages;
mod shell;
mod shift;
mod toasts;
impl View {
    pub fn new(mut app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Restore the macOS viewport before the first layout, even when
        // the saved setting predates the platform's zoom support.
        #[cfg(target_os = "macos")]
        let last_ui_scale = {
            window.set_content_zoom(app.settings.ui_scale as f32 / 100., cx);
            Some(app.settings.ui_scale)
        };
        #[cfg(not(target_os = "macos"))]
        let last_ui_scale = None;
        // A restored window can differ from the default size on its first frame.
        let viewport = window.viewport_size();
        app.window_size = (viewport.width.as_f32(), viewport.height.as_f32());
        // The saved interface-motion choice overrides the system default on
        // arrival (Argus `apply_motion`, `charts.rs:2064-2071`); "system"
        // leaves the runtime value the platform started with.
        if let Some(on) = app.settings.ui_motion_explicit() {
            cx.set_reduce_motion(!on);
        }
        // The wheel glide rides the same switch (Argus `apply_motion`,
        // `charts.rs:2070-2079`).
        theme::apply_scroll_curve(cx);
        // Placeholders are drawn by `widgets::text_field` (Argus
        // `widgets.rs:415-444`): the component's own placeholder would take
        // the input's font and colour and read twice for assistive tech.
        let search_input =
            cx.new(|cx| InputState::new(window, cx).default_value(app.search.text.clone()));
        let font_search_input = cx.new(|cx| InputState::new(window, cx));
        let comment_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(theme::label("dialogs.collectionEdit.commentPlaceholder"))
        });

        let mut subs = Vec::new();
        subs.push(cx.subscribe(
            &search_input,
            |this, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    let effects = reduce(&mut this.app, Action::SearchText(text));
                    this.run_effects(effects, cx);
                    let Some(revision) = this.app.search.suggestion_revision() else {
                        return;
                    };
                    let task = cx.background_executor().timer(Duration::from_secs(1));
                    cx.spawn(async move |this, cx| {
                        task.await;
                        let _ = this.update(cx, |this, cx| {
                            if this.app.search.suggestion_revision() == Some(revision) {
                                this.fetch_suggestions(revision, cx);
                            }
                        });
                    })
                    .detach();
                }
                InputEvent::PressEnter { .. } => {
                    let effects = reduce(&mut this.app, Action::SearchSubmit);
                    this.run_effects(effects, cx);
                }
                _ => {}
            },
        ));
        subs.push(
            cx.subscribe(&comment_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    reduce(&mut this.app, Action::EditComment(text));
                }
            }),
        );
        // The font dialog's search: the pick follows the results (a search
        // that hides it picks its first match — Argus `follow_font_query`).
        subs.push(
            cx.subscribe(&font_search_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    let effects = reduce(&mut this.app, Action::FontQuery(text));
                    this.run_effects(effects, cx);
                    this.follow_font_query(cx);
                }
            }),
        );

        // "跟随系统" follows the OS appearance the moment it changes: the
        // platform reports it (Windows `WM_SETTINGCHANGE` with
        // `ImmersiveColorSet`, macOS `viewDidChangeEffectiveAppearance`) and
        // gpui forwards it to `observe_window_appearance` — the same event
        // chain Argus resolves in its host (`shell.rs:341-350`
        // `sync_system_theme`), with no polling and no delay.
        let appearance_watch = cx.weak_entity();
        subs.push(window.observe_window_appearance(move |_window, cx| {
            let _ = appearance_watch.update(cx, |this, cx| {
                this.system_dark = bangumi_app::system_dark();
                this.apply_theme(cx);
                cx.notify();
            });
        }));

        // The saved geometry seeds the tracker: a maximized start never
        // measures the zoomed frame (the remembered geometry is the normal
        // placement), and no save overwrites the file with zeros before the
        // first frame lands.
        let saved_bounds = (
            app.prefs.window_x,
            app.prefs.window_y,
            app.prefs.window_width,
            app.prefs.window_height,
            app.prefs.window_maximized,
        );
        // The root's key focus (the field's doc; Argus `nav.focus`).
        let root_focus = cx.focus_handle();
        // The collection-edit loading shield's key focus (the field's doc).
        let edit_shield_focus = cx.focus_handle();
        let mut view = Self {
            app,
            search_input,
            font_search_input,
            font_list_scroll: gpui_kit::UniformListScrollHandle::new(),
            comment_input,
            subs,
            page_switched: Instant::now(),
            page_direction: 0.,
            page_unseen: Rc::new(Cell::new(false)),
            page_enter_pending: false,
            modal_host: None,
            dialog_toasts: toasts::DialogToasts::default(),
            modal_shown: None,
            modal_leaving: None,
            pop_shown: Vec::new(),
            pop_leaving: Vec::new(),
            scrim: ScrimState::default(),
            expected_content: (1060., 720.),
            frame_delta: None,
            last_saved_bounds: (
                saved_bounds.0,
                saved_bounds.1,
                saved_bounds.2,
                saved_bounds.3,
            ),
            last_saved_maximized: saved_bounds.4,
            viewport_resized: false,
            page_scrollers: bangumi_view_logic::scroll_slots::SlotMap::new(),
            interval_input: None,
            font_size_input: None,
            ui_scale_input: None,
            proxy_input: None,
            book_count_inputs: std::collections::HashMap::new(),
            book_count_instance: None,
            settings_rail: SectionRail::default(),
            calendar_groups: GroupScroll::default(),
            calendar_zoom: ZoomSwap::default(),
            collection_zoom: CollectionZoom::default(),
            lists: PageLists::default(),
            search_more_armed: true,
            search_more_pending: false,
            search_last_scroll: 0.,
            search_probe_rows: 0,
            tile_row_probes: Rc::new(RefCell::new(Vec::new())),
            ep_pop_recent: None,
            memory: 0,
            mcp_poll_pending: false,
            last_bounds_save: Instant::now(),
            system_dark: bangumi_app::system_dark(),
            pose_offline: false,
            last_session_renew: 0,
            last_theme: None,
            last_font_size: None,
            last_families: None,
            last_language: None,
            last_ui_scale,
            title_drag_armed: false,
            nav_drag: None,
            nav_morph: gpui_kit::base::motion::TransitionState::default(),
            nav_morph_draw: None,
            back_morph: gpui_kit::base::motion::TransitionState::default(),
            back_morph_fade: gpui_kit::base::motion::TransitionState::default(),
            bar_regions: Rc::new(RefCell::new([Default::default(); 3])),
            more_bounds: Rc::new(RefCell::new(gpui_kit::Bounds::default())),
            toolbar_fit: Rc::new(RefCell::new(shell::ToolbarFit::default())),
            bar_settling: Rc::new(Cell::new(false)),
            root_focus,
            edit_shield_focus,
            edit_shield_for: None,
        };
        view.apply_theme(cx);
        view.apply_keep_on_top();
        // The root holds the window's key focus from the first frame (Argus
        // refocuses `nav.focus` across its flows, `backend.rs:861` …; ours
        // also reclaims it whenever it goes vacant, in `render`).
        window.focus(&view.root_focus, cx);
        view
    }

    /// Resolve the effective appearance (the setting plus the OS for
    /// "system") and the interface font size, and hand the whole mapping to
    /// `theme::apply` whenever either changes (Argus
    /// `frontend/theme.rs:209-304`; the font size is Argus's
    /// `appearance::apply_font_size`, which re-applies the theme after
    /// `theme::set_font_size`). This is also the startup path: the first
    /// call carries both settings into the type scale and component theme.
    pub fn apply_theme(&mut self, cx: &mut Context<Self>) {
        use bangumi_view_logic::fonts::{self, FontRole};

        // The families the user chose take the place of the theme's (Argus
        // `appearance::apply_font_families`, `:114-119`); cheap to restate,
        // and `theme::apply` re-resolves them right below.
        let families = (
            fonts::saved(&self.app.settings.font_family),
            fonts::saved(&self.app.settings.mono_font_family),
        );
        let families_changed = self.last_families.as_ref() != Some(&families);
        self.last_families = Some(families.clone());
        theme::choose_font(FontRole::Interface, families.0);
        theme::choose_font(FontRole::Mono, families.1);
        // The interface language applies at once (Argus
        // `commands/settings.rs:80-88 set_language`): the catalogs switch
        // and the measurements kept across frames re-measure in the new
        // language.
        let language = self.app.settings.language.clone();
        let language_changed = self.last_language.as_deref() != Some(language.as_str());
        if language_changed {
            self.last_language = Some(language.clone());
            crate::catalog::set_locale(bangumi_app::platform::resolve_language(&language));
            theme::locale_changed();
        }
        let dark = self.app.settings.theme_dark(self.system_dark);
        let mode = if dark {
            theme::ThemeMode::Dark
        } else {
            theme::ThemeMode::Light
        };
        let font_size = self.app.settings.font_size;
        let theme_changed = self.last_theme != Some(mode);
        if theme_changed
            || self.last_font_size != Some(font_size)
            || families_changed
            || language_changed
        {
            self.last_theme = Some(mode);
            self.last_font_size = Some(font_size);
            theme::set_active(mode);
            theme::set_font_size(font_size as f32);
            // `dispatch` has no window. `ProductSurface::prepare` applies the
            // window-specific subpixel backdrop.
            theme::apply(mode, None, cx);
            // Invalidate every surface after installing the final typography,
            // including open tool windows and retained text from the last frame.
            cx.refresh_windows();
        }
        if theme_changed {
            // The DWM dark-mode attribute tints the system backdrop
            // material (Mica) behind a translucent window and its
            // non-client area; nothing else tells it the theme moved. A
            // light→dark switch that skips this leaves the content area's
            // material — and every translucent fill over it — light while
            // the opaque paints darken (Argus `shell.rs:318-338 apply_theme`
            // sets the attribute on every theme change, explicit or system,
            // before its `ThemeChanged` event).
            let _ = bangumi_app::platform::set_dwm_dark_mode(dark);
        }
    }

    // -- dispatch bridge ----------------------------------------------------

    pub fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
        let before = self.app.page;
        let readout_changed = matches!(action, Action::ToggleShowMemory | Action::ToggleStatusBar);
        let before_modal = self.app.modal.clone();
        // The page-level popovers open before this action, and the episode
        // panel's open-time anchor flip (frozen into a snapshotted exit).
        let before_pops = pop_keys(&self.app);
        let before_pop_flip = match &self.app.modal {
            ModalKind::EpisodePop(pop) => Some(pop.flip_down),
            _ => None,
        };
        let effects = reduce(&mut self.app, action);
        if readout_changed && self.app.prefs.show_status_bar && self.app.prefs.show_memory {
            self.memory = bangumi_app::process_memory_bytes();
        }
        self.apply_theme(cx);
        // The font dialog lists the installed families, which only the text
        // system can enumerate (Argus `read_fonts` runs on its own thread;
        // this runs inline, once per dialog).
        self.sync_fonts(cx);
        if self.app.page != before {
            // The page slides in from the new tab's direction (Argus
            // `frontend/backend.rs:1256-1260`); `hold_entrance` re-times the
            // clock until the page has actually been presented.
            self.page_direction = (self.app.page.index() as f32 - before.index() as f32).signum();
            self.page_switched = Instant::now();
            self.page_enter_pending = true;
        }
        // Discard book drafts when the navigation slot changes. The field builder
        // repeats this check for transitions that bypass dispatch.
        self.sync_book_count_drafts();
        // Dialog presence clocks (Argus `dialogs/frame.rs:807-845`): a closed
        // dialog keeps rendering through its exit from the pose it left at.
        if before_modal.dialog_key().is_some() && self.app.modal.dialog_key().is_none() {
            // Closed: snapshot the exit. A dialog already leaving keeps
            // its clock; a repeated close in between is harmless.
            let now = Instant::now();
            let shown = self.modal_shown.take().map(|(_, at)| at).unwrap_or(now);
            if self.modal_leaving.is_none() {
                self.modal_leaving = Some(LeavingModal {
                    kind: before_modal,
                    shown,
                    leaving: now,
                });
            }
        }
        // A dialog coming up (or changing panels) needs no clock handling
        // here: `modal_layer` keys the entrance to the panel's identity
        // and starts it at the first frame that presents it. In-panel
        // state changes keep that identity and cannot replay it.
        // Popover presence clocks (the episode panel, the share menu): the
        // dialog rule above applied to the page-level popovers.
        self.sync_pop_clocks(&before_pops, &pop_keys(&self.app), before_pop_flip);
        self.run_effects(effects, cx);
    }

    /// Discard drafts on leaving a page, including a switch between subjects.
    /// The field builder also checks transitions that bypass dispatch.
    pub(in crate::frontend) fn sync_book_count_drafts(&mut self) {
        let instance = self.app.nav.current_slot();
        if self.book_count_instance != Some(instance) {
            self.book_count_inputs.clear();
            self.book_count_instance = Some(instance);
        }
    }

    /// Bring down whichever popup is open (a menu, a drop-down list, the
    /// episode panel). The click-away press and the mouse back button both
    /// land here before anything else happens.
    fn close_popups(&mut self, cx: &mut Context<Self>) {
        self.dispatch(Action::CloseMenu, cx);
        if self.app.select.is_some() {
            self.dispatch(Action::CloseSelect, cx);
        }
        if matches!(self.app.modal, ModalKind::EpisodePop(_)) {
            self.dispatch(Action::CloseModal, cx);
        }
    }

    /// The mouse back/forward buttons: GPUI folds the side
    /// buttons — and the macOS two-finger navigation swipe — into
    /// `MouseButton::Navigate`, and the window root catches them wherever the
    /// cursor sits. An open popup comes down first rather than being left
    /// pointing at a page that just changed; a dialog owns the interaction
    /// until it is dismissed.
    fn nav_gesture(&mut self, forward: bool, cx: &mut Context<Self>) {
        let popup_open = self.app.menu.is_some()
            || self.app.select.is_some()
            || matches!(self.app.modal, ModalKind::EpisodePop(_));
        if popup_open {
            self.close_popups(cx);
            return;
        }
        if !matches!(self.app.modal, ModalKind::None) {
            return;
        }
        let action = if forward {
            Action::Forward
        } else {
            Action::Back
        };
        self.dispatch(action, cx);
    }

    pub fn run_effects(&mut self, effects: Vec<Effect>, cx: &mut Context<Self>) {
        for effect in effects {
            match effect {
                Effect::Run(job) => self.spawn_job(job, cx),
                Effect::OpenMcpLogFolder => {
                    let path = self.app.service.read(|s| s.store().mcp_log_path());
                    if let Some(dir) = path.parent()
                        && std::fs::create_dir_all(dir).is_ok()
                    {
                        cx.open_with_system(dir);
                    }
                }
                #[cfg(debug_assertions)]
                Effect::OpenNetworkDebug => crate::network_debug::open(cx),
                Effect::OpenUrl(url) => {
                    // The browser authorization page is about to open: make
                    // sure this build still claims the callback scheme, so a
                    // registration lost since startup is healed before the
                    // redirect is due.
                    if url.contains("/oauth/authorize") {
                        let dir = self.app.service.read(|s| s.store().dir().to_path_buf());
                        if bangumi_app::protocol::register_scheme(&dir).is_err() {
                            eprintln!("cannot register the login callback scheme");
                        }
                    }
                    cx.open_url(&url);
                }
                Effect::Share(url) => {
                    crate::app::share_url(&url);
                }
                Effect::Copy(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                // A delayed action (submenu hover, Argus `menus.rs:22-23`):
                // the reducer that queued it decides what a stale one means.
                Effect::After(delay, action) => {
                    let timer = cx.background_executor().timer(delay);
                    cx.spawn(async move |this, cx| {
                        timer.await;
                        let _ = this.update(cx, |this, cx| {
                            let effects = reduce(&mut this.app, action);
                            this.run_effects(effects, cx);
                        });
                    })
                    .detach();
                }
                // A notice the reducer or a job asked for: `state::notify`
                // runs the Argus toast rules (cap of four, stable ids) and
                // the quarter-second ticker expires it.
                Effect::Toast(message, kind) => {
                    self.app.notify(message, kind);
                }
                // Modal state changes are made by the reducer itself; the
                // effect is the declarative mark of one (`Effect::None` and
                // `Notify` likewise only signal a repaint).
                // The interface-motion choice applies to the runtime at
                // once (Argus `apply_motion`, `charts.rs:2064-2071`).
                Effect::SetReduceMotion(reduce) => {
                    cx.set_reduce_motion(reduce);
                    // Smooth scrolling goes with it (Argus `apply_motion`,
                    // `charts.rs:2070-2079`).
                    theme::apply_scroll_curve(cx);
                }
                Effect::CloseModal | Effect::None | Effect::Notify => {}
            }
        }
        cx.notify();
    }

    pub fn spawn_job(&mut self, job: Job, cx: &mut Context<Self>) {
        // Keep cached content visible offline. Only writes trigger a warning.
        if self.app.offline
            && let Some(skip) = job.offline_skip()
        {
            let result = match skip {
                OfflineSkip::Silently => JobResult::OfflineSkipped,
                OfflineSkip::WithWarning => JobResult::OfflineBlocked,
            };
            let effects = crate::reduce::apply_result(&mut self.app, result);
            self.run_effects(effects, cx);
            return;
        }
        let polling = matches!(job, Job::McpAccess);
        if polling {
            if self.mcp_poll_pending {
                return;
            }
            self.mcp_poll_pending = true;
        }
        let service = self.app.service.service();
        let task = cx.background_executor().spawn(async move {
            // A panic inside a job must never reach the platform dispatcher
            // trampoline (an `extern "C"` frame cannot unwind and aborts the
            // whole process); surface it as a failed job instead.
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_job(&service, job)))
                .unwrap_or_else(|_| {
                    // Discard the panic payload. It can contain private data.
                    crate::actions::JobResult::Failed("内部错误：任务线程已捕获 panic".to_string()) // i18n-ignore
                })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if polling {
                    this.mcp_poll_pending = false;
                }
                let effects = apply_result(&mut this.app, result);
                if !polling || !effects.is_empty() {
                    this.run_effects(effects, cx);
                }
            });
        })
        .detach();
    }

    /// Prime the bangumi-data dataset parse in the background at startup:
    /// the air-sites first-frame paint (`reduce::air_sites_refresh`'s warm
    /// probe) reads the memo as it stands and must not wait for a parse, so
    /// the memo is warmed here before the first subject page opens
    /// (`service::air_sites_local_warm`).
    pub fn prime_dataset_cache(&self, cx: &mut Context<Self>) {
        let service = self.app.service.service();
        cx.background_executor()
            .spawn(async move {
                let _ = service.load_dataset();
            })
            .detach();
    }

    fn fetch_suggestions(&mut self, revision: u64, cx: &mut Context<Self>) {
        let text = self.app.search.text.trim().to_owned();
        let service = self.app.service.service();
        let task = cx.background_executor().spawn(async move {
            service
                .search(&text, None, 0, 10)
                .map(|r| bangumi_view_logic::search::suggestion_names(&r.results))
                .unwrap_or_default()
        });
        cx.spawn(async move |this, cx| {
            let suggestions = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.app.search.suggestion_revision() == Some(revision) {
                    this.app.search.suggestions = suggestions;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn start_ticker(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut ticks = 0u32;
            loop {
                // Match the 250 ms toast expiry clock in Argus `toasts.rs`.
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                ticks += 1;
                let alive = this
                    .update_in(cx, |this, window, cx| {
                        let inbox = bangumi_app::protocol::RedirectInbox::shared();
                        let mut activate = inbox.take_activation();
                        for change in inbox.take_changes() {
                            let effects = reduce(&mut this.app, Action::ExternalChange(change));
                            this.run_effects(effects, cx);
                        }
                        for url in inbox.drain() {
                            let effects = reduce(&mut this.app, Action::LoginRedirect(url));
                            this.run_effects(effects, cx);
                            activate = true;
                        }
                        if activate {
                            window.activate_window();
                        }
                        // Only repaint when a toast actually changed (Argus
                        // `toasts.rs:180-225` refreshes on change only), so a
                        // quiet app costs nothing between ticks.
                        let effects = reduce(&mut this.app, Action::Tick);
                        if !effects.is_empty() {
                            this.run_effects(effects, cx);
                        }
                        this.save_bounds_if_changed(cx);
                        // Memory readout: sample every 2 s, repaint on change.
                        if ticks.is_multiple_of(8) {
                            if this.app.page == Page::Settings
                                && this.app.settings.mcp_enabled
                                && this.app.settings.mcp_log
                            {
                                this.spawn_job(Job::McpAccess, cx);
                            }
                            if this.app.prefs.show_status_bar && this.app.prefs.show_memory {
                                let memory = bangumi_app::process_memory_bytes();
                                if memory / (1024 * 1024) != this.memory / (1024 * 1024) {
                                    this.memory = memory;
                                    cx.notify();
                                }
                            }
                            // Dispatch a network update only when the probe changes state.
                            let reading = if this.pose_offline {
                                Some(false)
                            } else {
                                bangumi_app::internet_available()
                            };
                            if let Some(online) = reading {
                                let offline = !online;
                                if this.app.offline != offline {
                                    let effects =
                                        reduce(&mut this.app, Action::NetworkStatus(offline));
                                    this.run_effects(effects, cx);
                                }
                            }
                            // Check the token shortly after startup, then every 24 hours
                            // while running.
                            let now = bangumi_app::service::now_seconds();
                            if this.app.is_login() && now - this.last_session_renew >= 86_400 {
                                this.last_session_renew = now;
                                this.spawn_job(crate::actions::Job::RenewSession, cx);
                            }
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    /// Persist the window geometry (debounced), like Argus restores it:
    /// the normal placement plus the maximized flag (`window` bag).
    fn save_bounds_if_changed(&mut self, _cx: &mut Context<Self>) {
        if self.last_bounds_save.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.last_bounds_save = Instant::now();
        let b = self.last_saved_bounds;
        let maximized = self.last_saved_maximized;
        let p = &mut self.app.prefs;
        if (p.window_width - b.2).abs() > 1.
            || (p.window_height - b.3).abs() > 1.
            || (p.window_x - b.0).abs() > 1.
            || (p.window_y - b.1).abs() > 1.
            || p.window_maximized != maximized
        {
            p.window_x = b.0;
            p.window_y = b.1;
            p.window_width = b.2;
            p.window_height = b.3;
            p.window_maximized = maximized;
            self.app.service.read(|s| s.save_prefs(&p.clone()));
        }
    }

    pub fn palette(&self) -> Palette {
        theme::palette()
    }

    /// Prune expired visits before restoring the current position.
    fn page_scroll(&mut self) -> gpui_kit::ScrollHandle {
        self.page_scrollers.sync(&self.app.nav.live_slots());
        self.page_scrollers
            .get_or_insert_with(self.app.nav.current_slot(), gpui_kit::ScrollHandle::new)
            .clone()
    }

    /// Whether the page on screen owns its scrolling: the
    /// settings rail page and the schedule — whose weekday rail sits beside
    /// a scroller of its own that rides [`Self::page_scroll`], the current
    /// instance's slot handle, so what a weekday jump scrolls to is what
    /// Back/Forward restores — fill the viewport and scroll
    /// inside, and the shared page column only clips them. Other pages draw
    /// tall content straight into the page column and ride its handle.
    /// The collection joined the owning pages with its semantic zoom: the
    /// zoomed-out picker trades places with the grid over the column's
    /// viewport (`pages/collection/zoom.rs`), which a column scrolled from
    /// outside cannot cover. The search page pins its input and result-count
    /// rows and scrolls only the result grid (`pages/search/mod.rs`).
    fn page_owns_scroll(&self) -> bool {
        matches!(
            self.app.page,
            Page::Settings | Page::Calendar | Page::Collection | Page::Search
        )
    }

    fn page_content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if std::mem::take(&mut self.page_enter_pending) {
            self.hold_entrance(window, cx);
        }
        let base = match self.app.page {
            Page::Progress => self.progress_page(window, cx),
            Page::Collection => self.collection_page(window, cx),
            Page::Calendar => self.calendar_page(window, cx),
            Page::Search => self.search_page(window, cx),
            Page::Episode => self.episode_page(window, cx),
            Page::Detail => self.detail_page(cx),
            Page::Settings => self.settings_page(window, cx),
            Page::User => self.user_page(cx),
            Page::About => self.about_page(window, cx),
            Page::Login => self.login_guide_body(window, cx),
        };
        // The page draws directly in the scroll container: a box in between
        // would have an auto height, and a page sized against it in percent
        // (`size_full` — the settings rail page) would grow with its content
        // instead of filling the viewport. Tall pages keep scrolling: the
        // container measures its children's own bounds. The entrance keeps
        // this true — the slide is a paint transform on the page itself
        // (`shift::shifted`), so the page stays the container's one layout
        // child and keeps its full scroll range while it slides in. (A
        // full-height wrapper here collapsed that range for the slide's
        // 250 ms, and the scroll clamp, meeting a range of zero, zeroed the
        // page's remembered offset: the scroll-restore regression.)
        if !self.page_entering(cx) {
            return base;
        }
        // Frames that only measure layout are not presented: the slide waits
        // (Argus `widgets.rs:1795-1805`) and the shift carries the probe
        // that spots them.
        let progress = theme::ease_enter(
            (self.page_switched.elapsed().as_secs_f32() / PAGE_ENTER.as_secs_f32()).min(1.),
        );
        window.request_animation_frame();
        // Slide in from the new tab's direction without fading: the previous
        // page is already gone, so the content draws at full contrast from its
        // first frame (Argus `widgets.rs:1780-1826`).
        let shift = (1. - progress) * self.page_direction;
        let offset = if self.app.prefs.nav_on_side() {
            point(px(0.), px(shift * 24.))
        } else {
            point(px(shift * 32.), px(0.))
        };
        let offset = window.pixel_snap_point(offset);
        shift::shifted(base, offset, 1.)
            .reports_motion(PAGE_MOTION)
            .probes_presentation(self.page_unseen.clone())
            .into_any_element()
    }

    /// Starts the page's slide again after each frame until the entering page
    /// has been presented, and once more after that frame. Its first frame
    /// lays out and draws the whole page, or only measures its layout and is
    /// not presented: counted from before it, the slide's fast start was spent
    /// before anything showed, and the page jumped halfway in (Argus
    /// `widgets.rs:1830-1841`).
    fn hold_entrance(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, window, cx| {
            this.page_switched = Instant::now();
            if this.page_unseen.replace(false) {
                this.hold_entrance(window, cx);
            }
        });
    }

    /// Whether the page is still entering after a page change (Argus
    /// `widgets.rs:1843-1849`).
    fn page_entering(&self, cx: &gpui_kit::App) -> bool {
        !cx.reduce_motion()
            && self.page_direction != 0.
            && self.page_switched.elapsed() < PAGE_ENTER
    }

    // -- page-level popover presence ----------------------------------------

    /// Popover presence clocks (Argus `dialogs/presence.rs`, the dialog
    /// rule of `dispatch` applied to the page-level popovers): a popover
    /// that just closed keeps rendering its exit from the pose it left at,
    /// and one that just opened enters afresh over an exit still playing
    /// (the popover stays mounted through its exit, so there is no second
    /// copy to let the exit finish on). `before_flip` is the episode
    /// panel's open-time anchor flip from before the action, frozen into
    /// its exit so the leaving panel stays on the side it opened on.
    fn sync_pop_clocks(&mut self, before: &[PopKey], after: &[PopKey], before_flip: Option<bool>) {
        let now = Instant::now();
        for &key in before {
            if after.contains(&key) {
                continue;
            }
            // Closed (or the episode panel switched tiles): snapshot the
            // exit. A popover open since before this clock falls back to a
            // full pose leaving at once.
            let shown = self
                .pop_shown
                .iter()
                .position(|(shown, _)| *shown == key)
                .map(|at| self.pop_shown.remove(at).1)
                .unwrap_or(now);
            self.pop_leaving.retain(|leaving| leaving.key != key);
            self.pop_leaving.push(LeavingPop {
                key,
                shown,
                leaving: now,
                flip_down: match key {
                    PopKey::Episode(_) => before_flip.unwrap_or(false),
                    PopKey::Share => false,
                },
            });
        }
        for &key in after {
            if !before.contains(&key) {
                // A fresh entrance: drop a stale clock and any exit of this
                // panel still playing.
                self.pop_shown.retain(|(shown, _)| *shown != key);
                self.pop_leaving.retain(|leaving| leaving.key != key);
            }
        }
    }

    /// The presence pose of a page-level popover — the episode panel and
    /// the share menu — carrying the same presence as a dialog
    /// (`widgets/modal.rs::dialog_presence`, Argus `dialogs/presence.rs`):
    /// growing from 0.96 to 1 over 250 ms `settle` with the first 83 ms
    /// fading in, and receding to 0.96 over 167 ms while fading out over
    /// 100 ms, the exit resuming from where the entrance had got to. The
    /// clock is keyed to the panel's identity ([`state::PopKey`]), so
    /// in-panel changes never replay it. The sample is dropped at rest (the
    /// surface draws on whole pixels) and under reduced motion.
    /// `flip_down` is the panel's open-time anchor flip; the exit keeps the
    /// value frozen at close ([`Self::sync_pop_clocks`]) so the leaving
    /// panel stays on the side it opened on.
    pub(in crate::frontend) fn pop_presence(
        &mut self,
        key: PopKey,
        open: bool,
        flip_down: bool,
        window: &Window,
        cx: &gpui_kit::App,
    ) -> PopPresence {
        let now = Instant::now();
        let reduce = cx.reduce_motion();
        if open {
            // Re-entry over a still-playing exit cancels it and enters
            // afresh (the panel never unmounted, so the exit has nowhere
            // else to finish).
            self.pop_leaving.retain(|leaving| leaving.key != key);
            let shown = match self.pop_shown.iter().find(|(shown, _)| *shown == key) {
                Some((_, at)) => *at,
                None => {
                    self.pop_shown.push((key, now));
                    now
                }
            };
            let pose =
                bangumi_view_logic::motion::dialog_pose(now.saturating_duration_since(shown), None);
            if !pose.settled && !reduce {
                window.request_animation_frame();
            }
            return PopPresence {
                mounted: true,
                pose: (!pose.settled && !reduce)
                    .then(|| gpui_kit::LiveTransformValue::zoom(pose.scale, pose.opacity)),
                flip_down,
            };
        }
        self.pop_shown.retain(|(shown, _)| *shown != key);
        let Some(leaving) = self
            .pop_leaving
            .iter()
            .find(|leaving| leaving.key == key)
            .cloned()
        else {
            return PopPresence {
                mounted: false,
                pose: None,
                flip_down,
            };
        };
        let pose = bangumi_view_logic::motion::dialog_pose(
            now.saturating_duration_since(leaving.shown),
            Some(now.saturating_duration_since(leaving.leaving)),
        );
        if pose.gone || reduce {
            self.pop_leaving.retain(|leaving| leaving.key != key);
            return PopPresence {
                mounted: false,
                pose: None,
                flip_down,
            };
        }
        if !pose.settled {
            window.request_animation_frame();
        }
        PopPresence {
            mounted: true,
            pose: Some(gpui_kit::LiveTransformValue::zoom(pose.scale, pose.opacity)),
            flip_down: leaving.flip_down,
        }
    }

    // -- overlays -----------------------------------------------------------
}

/// The page-level popovers open in `state` (the episode panel and the share
/// menu): the identity set [`View::pop_presence`] keeps its clocks keyed to.
fn pop_keys(state: &App) -> Vec<PopKey> {
    let mut keys = Vec::new();
    if let ModalKind::EpisodePop(pop) = &state.modal {
        keys.push(PopKey::Episode(pop.ep.id));
    }
    if state.share_menu_open {
        keys.push(PopKey::Share);
    }
    keys
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.render_content(window, cx);
        // As in Argus appearance::apply_scale, let the old layout finish
        // before notifying bounds observers. The next frame uses the new
        // scale for the entire tree, including native chrome and text input.
        let scale = self.app.settings.ui_scale.clamp(
            bangumi_view_logic::prefs::UI_SCALE_MIN,
            bangumi_view_logic::prefs::UI_SCALE_MAX,
        );
        if self.last_ui_scale != Some(scale) {
            self.last_ui_scale = Some(scale);
            window.defer(cx, move |window, cx| {
                let zoom = scale as f32 / 100.;
                window.set_content_zoom(zoom, cx);
                #[cfg(target_os = "macos")]
                {
                    window.set_traffic_light_position(crate::app::traffic_light_position(zoom));
                    window.invalidate_character_coordinates();
                }
            });
        }
        content
    }
}

impl View {
    #[cfg(target_os = "macos")]
    fn content_zoom(&self) -> f32 {
        self.last_ui_scale
            .unwrap_or(bangumi_view_logic::prefs::UI_SCALE_DEFAULT) as f32
            / 100.
    }

    fn render_content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        crate::widgets::begin_frame_ids();
        // Keep the window's key focus alive: with nothing
        // focused, keys and actions stop at the synthetic dispatch root and
        // the copy chord (and the menu keys) go unheard. The root takes the
        // focus whenever it is vacant; dialogs and inputs hold their own
        // while they are up. Argus refocuses `nav.focus` flow by flow
        // (`backend.rs:861` …); the vacancy check covers them all at once.
        if window.focused(cx).is_none() {
            window.focus(&self.root_focus, cx);
        }
        // The collection-edit loading shield holds the key focus while its
        // mask is up; once the dialog is gone its handle would keep the
        // focus with no element under it, so hand it back like a vacancy.
        if self.edit_shield_focus.is_focused(window)
            && !matches!(self.app.modal, ModalKind::CollectionEdit(_))
        {
            self.edit_shield_for = None;
            window.focus(&self.root_focus, cx);
        }
        let p = self.palette();

        // Use content coordinates for both markers and popup bounds.
        let viewport = window.viewport_size();
        let size = (viewport.width.as_f32(), viewport.height.as_f32());
        // A live window resize moves gliding targets every frame, and the
        // transition below restarts its full tween on each target change —
        // the marker would trail the frame edge by one duration. Flag the
        // resize frame so the marker policy can zero its glide instead.
        self.viewport_resized = crate::reduce::update_viewport(&mut self.app, size);
        if self.viewport_resized {
            self.pop_leaving.retain(|pop| pop.key != PopKey::Share);
        }
        // Sample once so the sidebar and page grids agree on the drawn width.
        let target = self.nav_current_width();
        let policy = if self.nav_drag.is_some() || self.viewport_resized || cx.reduce_motion() {
            gpui_kit::base::motion::Transition::new(Duration::ZERO)
        } else {
            theme::fluent(167, theme::ease_move)
        };
        // Zero is the top layout. Reversing while the rail is sliding away
        // must continue from the current width, including the last 48 px.
        let motion = self.nav_morph.sample(target, policy, window, cx);
        self.nav_morph_draw = match motion.status {
            gpui_kit::base::motion::MotionStatus::Delayed
            | gpui_kit::base::motion::MotionStatus::Running => Some(motion.value),
            _ => None,
        };
        // The page bar's compact level for this frame (Argus `layout.rs:2207`),
        // decided from the regions the last frame measured.
        self.fit_toolbar(window, cx);
        // Track the window geometry for persistence (outer bounds round-trip
        // exactly through WindowBounds::Windowed). While maximized only the
        // flag moves: the remembered geometry is the *normal* placement
        // (Argus `window_state.rs`), and macOS reports the zoomed frame here
        // where Windows reports `Maximized(restore bounds)`.
        self.last_saved_maximized = window.is_maximized();
        if !self.last_saved_maximized
            && let WindowBounds::Windowed(bounds) = window.window_bounds()
        {
            // `window_bounds` includes the frame but `WindowOptions` takes the
            // content size. Measure the difference once to avoid growing the
            // window on each restore.
            let outer = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
            let delta = *self.frame_delta.get_or_insert({
                (
                    outer.0 - self.expected_content.0,
                    outer.1 - self.expected_content.1,
                )
            });
            self.last_saved_bounds = (
                bounds.origin.x.as_f32(),
                bounds.origin.y.as_f32(),
                outer.0 - delta.0,
                outer.1 - delta.1,
            );
        }

        // The login guide occupies the full window below the frame, without navigation or
        // status bars.
        if self.app.page == Page::Login {
            return self.login_guide(window, cx);
        }

        // A page that does not own its scrolling rides the shared column
        // handle; taken once for both the scroller and its bar.
        let shared_scroll = (!self.page_owns_scroll()).then(|| self.page_scroll());
        let content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .child(
                // Hard-clip the scroll column so tall content can never push
                // the status bar out of the window (observed on Windows).
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_hidden()
                    .relative()
                    // Pages with their own scroller reuse the navigation entry's slot.
                    // The surrounding column only clips their content.
                    .child(match shared_scroll.clone() {
                        None => div()
                            .id("page-scroll")
                            .h_full()
                            .child(self.page_content(window, cx))
                            .into_any_element(),
                        Some(scroll) => bounce::bouncing(
                            "page-scroll-bounce",
                            &scroll,
                            div()
                                .id("page-scroll")
                                .h_full()
                                .track_scroll(&scroll)
                                .overflow_y_scroll()
                                .child(self.page_content(window, cx)),
                        )
                        .into_any_element(),
                    })
                    // The self-drawn bar over the column's right edge,
                    // draggable like the settings rail's (Argus
                    // `scrollbar.rs`). A page that
                    // scrolls inside draws its own bar.
                    .children(
                        shared_scroll
                            .as_ref()
                            .map(|scroll| scrollbar("page-scroll", scroll, &p, cx)),
                    ),
            )
            .child(if self.app.page == Page::Episode {
                self.episode_command_bar(window, cx)
            } else {
                div()
            })
            .child(if self.app.prefs.show_status_bar {
                self.status_bar(window, cx)
            } else {
                div().into_any_element()
            });

        // The five zones of Argus `layout.rs:2195-2330`: the title row
        // (Toolbar) spans the window; the navigation strip (top mode) or the
        // side rail (side mode) sits beside or above the page column, whose
        // header is the page bar with the page's name. The scroll column
        // stays hard-clipped so tall content can never push the status bar
        // out of the window.
        let leading = if self.navigation_at_top(window) {
            self.tabs_leading(window, cx)
        } else {
            self.page_header(window, cx)
        };
        let header = self.page_bar(leading, window, cx);
        let right_column = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .child(header)
            .child(content);
        let body = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(self.visible_side_nav_width(window) > 0., |row| {
                row.child(self.sidebar(window, cx))
            })
            .child(right_column);

        let root = div()
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .child(self.toolbar(window, cx))
            .child(body)
            .bg(p.background)
            .text_size(theme::body())
            .text_color(p.ink)
            .relative()
            // The root carries the window's key focus (Argus `argus-root`
            // `track_focus`, `layout.rs:2361`; the field's doc).
            .track_focus(&self.root_focus)
            .children(self.toast_layer(&p, window, cx))
            // Handle mouse navigation at the root, regardless of cursor position.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| this.nav_gesture(false, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, _, cx| this.nav_gesture(true, cx)),
            )
            // Cmd+C / Ctrl+C copies the drag selection: the
            // chord is matched here at the window root and written from
            // `TextSelection` — the framework's `Root::on_action_copy`
            // binding alone did not copy it. A text box that consumes its
            // own copy stops the key before it bubbles here, and a chord
            // with nothing selected falls through untouched.
            .on_key_down(cx.listener(|_this, event: &KeyDownEvent, window, cx| {
                #[cfg(debug_assertions)]
                if event.keystroke.key == "f12" && event.keystroke.modifiers == Default::default() {
                    _this.dispatch(Action::OpenNetworkDebug, cx);
                    cx.stop_propagation();
                    return;
                }
                if !crate::widgets::is_copy_keystroke(&event.keystroke) {
                    return;
                }
                let text = gpui_kit::base::TextSelection::selected_text(window, cx)
                    .trim()
                    .to_string();
                if text.is_empty() {
                    return;
                }
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                cx.stop_propagation();
            }))
            // The splitter drag needs window-level capture to survive its
            // hitbox (Argus `layout.rs:2119-2148`).
            .when(self.nav_drag.is_some(), |d| d.child(self.drag_capture(cx)));

        let click_away = self.app.menu.is_some()
            || self.app.select.is_some()
            || matches!(self.app.modal, ModalKind::EpisodePop(_));
        // A menu open suppresses hover hints (`widgets::tooltip`, Argus
        // `menus.rs:233-239`).
        crate::widgets::set_menu_in_the_way(self.app.menu.is_some());
        // Consume both animation flags each frame so idle windows stop repainting.
        if crate::widgets::icon_motion_busy() | crate::widgets::flip_busy() {
            window.request_animation_frame();
        }
        let menu_layer = self
            .app
            .menu
            .as_mut()
            .map(|menu| popup_menu(menu, &p, window, cx).into_any_element());
        let root = if click_away {
            root.children(menu_layer)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.close_popups(cx);
                    }),
                )
                // The open menu takes the keyboard (Argus `menus.rs:1000-1084`).
                // Keys bubble here from wherever the focus sits unless a text box
                // consumed them.
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if this.app.menu.is_none() && this.app.select.is_none() {
                        return;
                    }
                    // The key name is copied out as a literal so the action owns
                    // it (`Action::MenuKey` is `'static`).
                    let key = match event.keystroke.key.as_str() {
                        "up" => "up",
                        "down" => "down",
                        "left" => "left",
                        "right" => "right",
                        "enter" => "enter",
                        "space" => "space",
                        "escape" => "escape",
                        "home" => "home",
                        "end" => "end",
                        "tab" => "tab",
                        _ => return,
                    };
                    // A drop-down list takes the keys first (Argus
                    // `widgets.rs:1557-1582`).
                    let effects = if this.app.select.is_some() {
                        reduce(&mut this.app, Action::SelectKey(key))
                    } else {
                        reduce(&mut this.app, Action::MenuKey(key))
                    };
                    this.run_effects(effects, cx);
                    cx.stop_propagation();
                }))
        } else {
            root
        };

        #[cfg(target_os = "macos")]
        let root = root.children(crate::app::content_zoom::text_input(self.content_zoom()));
        // Dialog notifications are deferred until their footer has been measured.
        root.children(self.modal_layer(window, cx))
            .into_any_element()
    }
}
