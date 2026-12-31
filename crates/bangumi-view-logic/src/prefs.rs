//! User settings and interface preferences, persisted exactly as Argus keeps
//! them (Argus `crates/argus-app/src/settings.rs` + `settings/store.rs`,
//! `preferences.rs`):
//!
//! - `settings.json`: the typed settings of the settings page — one flat JSON
//!   object, camelCase keys (`#[serde(rename_all = "camelCase", default)]`),
//!   **only fields that differ from the defaults**, within groups as well
//!   (Argus `settings/store.rs::saved`).
//! - `preferences.json`: `{"values": {…}, "window": {…}}` — the interface
//!   preferences bag (camelCase keys, non-default only) and the window's
//!   normal placement `{"rect": [left, top, right, bottom], "maximized": bool}`;
//!   other top-level fields are preserved (Argus `preferences.rs`). The
//!   appearance keys of the bag (`fontSize`, `uiScale`, `fontFamily`,
//!   `monoFontFamily`, `motion.ui`) are written with the settings, the rest
//!   with the preferences below.
//!
//! The in-memory structs are what the interface reads; the mapping to those
//! files lives here too (`Settings::saved_value`, `Settings::appearance_values`,
//! `Prefs::values`, `Prefs::window_placement`), so both shapes are unit-tested
//! away from the filesystem.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The interface's base font size in pixels, its bounds and its default
/// (Argus `frontend/appearance.rs` `FONT_SIZE`: `fontSize` 11–20 around the
/// 13 px baseline the type scale is written for).
pub const FONT_SIZE_MIN: i64 = 11;
pub const FONT_SIZE_MAX: i64 = 20;
pub const FONT_SIZE_DEFAULT: i64 = 13;

/// Dataset update interval in days. Zero checks on every startup.
pub const DATA_INTERVAL_MIN: i64 = 0;
pub const DATA_INTERVAL_MAX: i64 = 90;
pub const DATA_INTERVAL_DEFAULT: i64 = 7;

/// `uiScale`: percent of the display scale, its bounds and its default
/// (Argus `frontend/appearance.rs` `SCALE`: 80–150 around 100, browser-style
/// content zoom — see the setting row's copy for what it moves).
pub const UI_SCALE_MIN: i64 = 80;
pub const UI_SCALE_MAX: i64 = 150;
pub const UI_SCALE_DEFAULT: i64 = 100;

/// The `language` value that follows the operating system instead of naming
/// a locale (Argus `Language::System`).
pub const LANGUAGE_SYSTEM: &str = "system";

/// Follow the system animation setting when the Argus `motion.ui` key is unset.
pub const UI_MOTION_SYSTEM: &str = "system";

/// The side navigation's expanded width (Argus `layout.rs:12` NAV_WIDTH).
pub const NAV_WIDTH_DEFAULT: f32 = 184.;

/// Portrait covers keep the card width and increase the height (see `layout::cover_height`).
pub const COVER_SHAPE_SQUARE: &str = "square";
pub const COVER_SHAPE_PORTRAIT: &str = "portrait";

/// The `values` bag keys the appearance settings own — Argus's own names
/// (`appearance.rs` `FONT_SIZE`/`SCALE`/`FONT_FAMILY`/`MONO_FAMILY`, and the
/// `motion.ui` persistence key of `pages.rs`'s `uiMotion` dispatch).
pub const APPEARANCE_KEYS: [&str; 5] = [
    "fontSize",
    "uiScale",
    "fontFamily",
    "monoFontFamily",
    "motion.ui",
];

/// The `values` bag keys [`Prefs`] owns (Argus names where the concept
/// exists: `navPosition`, `navExpanded`, `navWidth`, `startPage`; the
/// bangumi-specific ones follow the bag's camelCase convention).
pub const PREFS_VALUE_KEYS: [&str; 10] = [
    "navPosition",
    "navExpanded",
    "navWidth",
    "alwaysOnTop",
    "startPage",
    "collectionType",
    "showStatusBar",
    "showMemory",
    "coverShape",
    "backgroundLowPower",
];

/// Application settings. Appearance fields live in the Argus preferences
/// bag and are mapped by [`Settings::appearance_values`] and
/// [`Settings::apply_appearance`]. [`Prefs`] owns both status bar switches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Mark every episode watched when the collection status becomes "watched".
    pub eps_batch: bool,
    /// Ask for a rating after the last episode is watched.
    pub subject_complete: bool,
    /// Sort the progress list by air time instead of last touch.
    pub order_by_air_time: bool,
    /// Use the bangumi-data dataset (experimental).
    pub use_bangumi_data: bool,
    /// Show streaming sites on cards and the episode page.
    pub use_bangumi_data_air_sites: bool,
    /// Open bilibili links with the native app scheme.
    pub use_bili_app: bool,
    /// Infer precise air times from bangumi-data.
    pub use_bangumi_data_air_time: bool,
    /// Appearance: "light" | "dark" | "system" (follow the OS).
    pub theme_mode: String,
    /// Appearance: the interface's base font size in pixels (11–20,
    /// Argus `appearance::FONT_SIZE`).
    #[serde(skip)]
    pub font_size: i64,
    /// Appearance: "system" or a locale tag ("zh-CN", "en-US"; Argus
    /// `held.settings.language`).
    pub language: String,
    /// Appearance: percent of the display scale (80–150, Argus `uiScale`).
    #[serde(skip)]
    pub ui_scale: i64,
    /// Appearance: the interface font family ("" = the theme's; Argus
    /// `fontFamily`).
    #[serde(skip)]
    pub font_family: String,
    /// Appearance: the monospaced family ("" = the theme's; Argus
    /// `monoFontFamily`).
    #[serde(skip)]
    pub mono_font_family: String,
    /// Enable the MCP automation interface (`--mcp`).
    pub mcp_enabled: bool,
    /// Allow MCP tool calls that change data (collections, progress).
    pub mcp_write_enabled: bool,
    /// Log MCP requests for auditing.
    pub mcp_log: bool,
    /// Network proxy mode: "none" | "system" | "custom".
    pub proxy_mode: String,
    /// Custom proxy URL (used when proxy_mode == "custom").
    pub proxy_url: String,
    /// Render backend: draw the interface on the GPU (设置-动画「硬件加速」,
    /// Argus `Settings::hardware_acceleration`; the `hardwareAcceleration`
    /// key). Off draws with the CPU instead (the Windows renderer's software
    /// rasterizer); only the Windows renderer routes it — see
    /// `src-gpui/src/graphics.rs` for the platform support note.
    pub hardware_acceleration: bool,
    /// The graphics card that draws while `hardware_acceleration` is on (the
    /// `graphicsAdapter` key; Argus `Settings::graphics_adapter`). Kept while
    /// acceleration is off, ready for when it is on again (Argus
    /// `settings/mod.rs` keeps the choice the same way).
    pub graphics_adapter: crate::graphics::GraphicsAdapter,
    /// Periodically check for and download dataset updates.
    pub bangumi_data_auto_update: bool,
    /// bangumi-data: check interval in days (0–90).
    pub bangumi_data_check_interval: i64,
    /// Interface animation policy stored as `motion.ui` in the preferences bag.
    #[serde(skip)]
    pub ui_motion: String,
    /// [`crate::startup::startup_route`] consults this flag before showing the login guide.
    pub login_guide_seen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            eps_batch: false,
            subject_complete: true,
            order_by_air_time: true,
            use_bangumi_data: true,
            use_bangumi_data_air_sites: true,
            use_bili_app: true,
            use_bangumi_data_air_time: true,
            theme_mode: "system".to_string(),
            font_size: FONT_SIZE_DEFAULT,
            language: LANGUAGE_SYSTEM.to_string(),
            ui_scale: UI_SCALE_DEFAULT,
            font_family: String::new(),
            mono_font_family: String::new(),
            mcp_enabled: false,
            mcp_write_enabled: false,
            mcp_log: false,
            proxy_mode: "system".to_string(),
            proxy_url: String::new(),
            hardware_acceleration: true,
            graphics_adapter: crate::graphics::GraphicsAdapter::default(),
            bangumi_data_auto_update: false,
            bangumi_data_check_interval: DATA_INTERVAL_DEFAULT,
            ui_motion: UI_MOTION_SYSTEM.to_string(),
            login_guide_seen: false,
        }
    }
}

impl Settings {
    /// The effective dark-mode flag for this setting (`system_dark` is the
    /// operating system's current appearance).
    pub fn theme_dark(&self, system_dark: bool) -> bool {
        match self.theme_mode.as_str() {
            "light" => false,
            "dark" => true,
            _ => system_dark,
        }
    }

    /// The explicit interface-motion choice (Argus's `motion.ui` key):
    /// `None` while it follows the system animation setting (设置-动画).
    pub fn ui_motion_explicit(&self) -> Option<bool> {
        match self.ui_motion.as_str() {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        }
    }

    /// Fix invalid values after loading (interval clamped to its bounds; a
    /// font size outside 11–20 falls back to the default, as Argus
    /// `Setting::load` keeps the default for anything `Setting::valid`
    /// rejects).
    pub fn sanitize(&mut self) {
        self.bangumi_data_check_interval = self
            .bangumi_data_check_interval
            .clamp(DATA_INTERVAL_MIN, DATA_INTERVAL_MAX);
        self.font_size = if (FONT_SIZE_MIN..=FONT_SIZE_MAX).contains(&self.font_size) {
            self.font_size
        } else {
            FONT_SIZE_DEFAULT
        };
        self.ui_scale = if (UI_SCALE_MIN..=UI_SCALE_MAX).contains(&self.ui_scale) {
            self.ui_scale
        } else {
            UI_SCALE_DEFAULT
        };
        if !self.use_bangumi_data {
            self.use_bangumi_data_air_sites = false;
            self.use_bangumi_data_air_time = false;
        }
        // Disabling automatic updates also resets the interval for the next opt-in.
        if !self.bangumi_data_auto_update {
            self.bangumi_data_check_interval = DATA_INTERVAL_DEFAULT;
        }
        if !self.mcp_enabled {
            self.mcp_write_enabled = false;
        }
    }

    /// The `settings.json` contents: only fields that differ from the
    /// defaults, within groups as well (Argus `settings/store.rs::saved`).
    pub fn saved_value(&self) -> Value {
        let mut value = serde_json::to_value(self).unwrap_or(Value::Null);
        let default = serde_json::to_value(Settings::default()).unwrap_or(Value::Null);
        without_defaults(&mut value, &default);
        value
    }

    /// The appearance half of `preferences.json`'s `values` bag (Argus's
    /// `fontSize`/`uiScale`/`fontFamily`/`monoFontFamily`/`motion.ui` keys),
    /// non-default values only.
    pub fn appearance_values(&self) -> Map<String, Value> {
        let mut map = Map::new();
        if self.font_size != FONT_SIZE_DEFAULT {
            map.insert("fontSize".into(), self.font_size.into());
        }
        if self.ui_scale != UI_SCALE_DEFAULT {
            map.insert("uiScale".into(), self.ui_scale.into());
        }
        if !self.font_family.is_empty() {
            map.insert("fontFamily".into(), self.font_family.clone().into());
        }
        if !self.mono_font_family.is_empty() {
            map.insert(
                "monoFontFamily".into(),
                self.mono_font_family.clone().into(),
            );
        }
        if self.ui_motion != UI_MOTION_SYSTEM {
            map.insert("motion.ui".into(), self.ui_motion.clone().into());
        }
        map
    }

    /// Applies the appearance half of the `values` bag; a missing key keeps
    /// the current value.
    pub fn apply_appearance(&mut self, values: &Map<String, Value>) {
        if let Some(v) = values.get("fontSize").and_then(Value::as_i64) {
            self.font_size = v;
        }
        if let Some(v) = values.get("uiScale").and_then(Value::as_i64) {
            self.ui_scale = v;
        }
        if let Some(v) = values.get("fontFamily").and_then(Value::as_str) {
            self.font_family = v.to_string();
        }
        if let Some(v) = values.get("monoFontFamily").and_then(Value::as_str) {
            self.mono_font_family = v.to_string();
        }
        if let Some(v) = values.get("motion.ui").and_then(Value::as_str) {
            self.ui_motion = v.to_string();
        }
    }
}

/// Drops fields equal to their defaults, recursively (Argus
/// `settings/store.rs::without_defaults`, verbatim).
fn without_defaults(value: &mut Value, default: &Value) {
    let (Value::Object(fields), Value::Object(defaults)) = (value, default) else {
        return;
    };
    fields.retain(|name, field| match defaults.get(name) {
        Some(default) if field == default => false,
        Some(default) => {
            without_defaults(field, default);
            true
        }
        None => true,
    });
}

/// The `window` bag of `preferences.json` (Argus `preferences::WindowPlacement`):
/// the window's normal (restored) bounds in screen points — never the
/// maximized or minimized screen bounds — and whether it was maximized.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowPlacement {
    /// The restored bounds `[left, top, right, bottom]`.
    pub rect: [i32; 4],
    pub maximized: bool,
}

impl WindowPlacement {
    /// Whether the saved geometry is usable at all (Argus
    /// `WindowPlacement::valid`, same bounds): implausible coordinates and
    /// degenerate or corrupt sizes are not restored.
    pub fn valid(self) -> bool {
        let [left, top, right, bottom] = self.rect;
        self.rect.iter().all(|v| v.abs_diff(0) <= 100_000)
            && (100..=32_768).contains(&(i64::from(right) - i64::from(left)))
            && (100..=32_768).contains(&(i64::from(bottom) - i64::from(top)))
    }
}

/// Interface preferences not exposed on the settings page (window state etc.).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The window's normal width in screen points (its `window` bag).
    pub window_width: f32,
    /// The window's normal height in screen points (its `window` bag).
    pub window_height: f32,
    /// The window's normal origin (its `window` bag).
    pub window_x: f32,
    pub window_y: f32,
    /// Whether the window was maximized when it was last closed (its
    /// `window` bag; Argus `WindowPlacement::maximized`).
    pub window_maximized: bool,
    /// Navigation position: "top" or "side" (Argus-style, switchable).
    pub nav_position: String,
    /// Side navigation collapsed to icons only (the bag's `navExpanded`,
    /// inverted).
    pub nav_collapsed: bool,
    /// The side navigation's expanded width (the bag's `navWidth`),
    /// clamped to 80–320 on use (`nav_layout::clamp_nav_width`).
    pub nav_width: f32,
    /// Keep the window above other windows (the bag's `alwaysOnTop`).
    pub always_on_top: bool,
    /// Last page opened at startup (the bag's `startPage`).
    pub start_page: String,
    /// Status tab of the collection page (0..5; the bag's `collectionType`).
    pub collection_type: usize,
    /// Show the bottom status bar.
    pub show_status_bar: bool,
    /// Debug: show the memory figure in the status bar (the bag's
    /// `showMemory`).
    pub show_memory: bool,
    /// Card frame shape, defaulting to [`COVER_SHAPE_SQUARE`].
    pub cover_shape: String,
    /// Throttle an inactive window to the ~30 fps frame limit (the bag's
    /// `backgroundLowPower`; a performance preference, so it lives in the
    /// values bag, not `settings.json`). **Off is the default** — the
    /// window opens with no `inactive_frame_interval`, the same choice
    /// Argus makes for its own window (`frontend.rs`); on opts into the
    /// throttle for power saving. Read at window creation: a change applies
    /// on the next launch.
    pub background_low_power: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            window_width: 0.,
            window_height: 0.,
            window_x: 0.,
            window_y: 0.,
            window_maximized: false,
            nav_position: "side".to_string(),
            nav_collapsed: false,
            nav_width: NAV_WIDTH_DEFAULT,
            always_on_top: false,
            start_page: String::new(),
            collection_type: 0,
            show_status_bar: false,
            show_memory: true,
            cover_shape: COVER_SHAPE_SQUARE.to_string(),
            background_low_power: false,
        }
    }
}

impl Prefs {
    /// Side navigation unless the user explicitly chose the top position.
    pub fn nav_on_side(&self) -> bool {
        self.nav_position != "top"
    }

    /// Only a settled expanded width replaces the value restored by the toggle.
    pub fn set_nav_width(&mut self, width: f32) -> bool {
        let collapsed = width <= crate::nav_layout::NAV_RAIL;
        let width = if collapsed {
            self.nav_width
        } else {
            crate::nav_layout::clamp_nav_width(width)
        };
        let changed = self.nav_collapsed != collapsed || self.nav_width != width;
        self.nav_collapsed = collapsed;
        self.nav_width = width;
        changed
    }

    /// Only an explicit portrait preference requests a taller cover.
    pub fn cover_shape_portrait(&self) -> bool {
        self.cover_shape == COVER_SHAPE_PORTRAIT
    }

    /// The `values` bag entries this struct owns (Argus's key names), only
    /// what differs from the defaults — the files store non-default values.
    pub fn values(&self) -> Map<String, Value> {
        let mut map = Map::new();
        if self.nav_position != "side" {
            map.insert("navPosition".into(), self.nav_position.clone().into());
        }
        if self.nav_collapsed {
            // Argus remembers the expanded state (`navExpanded`), we the
            // collapsed one.
            map.insert("navExpanded".into(), false.into());
        }
        if self.nav_width != NAV_WIDTH_DEFAULT {
            map.insert("navWidth".into(), (self.nav_width as f64).into());
        }
        if self.always_on_top {
            map.insert("alwaysOnTop".into(), true.into());
        }
        if !self.start_page.is_empty() {
            map.insert("startPage".into(), self.start_page.clone().into());
        }
        if self.collection_type != 0 {
            map.insert(
                "collectionType".into(),
                (self.collection_type as u64).into(),
            );
        }
        if self.show_status_bar {
            map.insert("showStatusBar".into(), true.into());
        }
        if !self.show_memory {
            map.insert("showMemory".into(), false.into());
        }
        if self.cover_shape != COVER_SHAPE_SQUARE {
            map.insert("coverShape".into(), self.cover_shape.clone().into());
        }
        // Off is the default (full frame rate, the Argus window口径); only
        // the opt-in throttle is written.
        if self.background_low_power {
            map.insert("backgroundLowPower".into(), true.into());
        }
        map
    }

    /// Applies the `values` bag entries this struct owns; missing keys keep
    /// their defaults (what Argus's `Prefs::get` does at each read site).
    pub fn apply_values(&mut self, values: &Map<String, Value>) {
        if let Some(v) = values.get("navPosition").and_then(Value::as_str) {
            self.nav_position = v.to_string();
        }
        if let Some(v) = values.get("navExpanded").and_then(Value::as_bool) {
            self.nav_collapsed = !v;
        }
        if let Some(v) = values.get("navWidth").and_then(Value::as_f64) {
            self.nav_width = v as f32;
        }
        if let Some(v) = values.get("alwaysOnTop").and_then(Value::as_bool) {
            self.always_on_top = v;
        }
        if let Some(v) = values.get("startPage").and_then(Value::as_str) {
            self.start_page = v.to_string();
        }
        if let Some(v) = values.get("collectionType").and_then(Value::as_u64) {
            self.collection_type = v as usize;
        }
        if let Some(v) = values.get("showStatusBar").and_then(Value::as_bool) {
            self.show_status_bar = v;
        }
        if let Some(v) = values.get("showMemory").and_then(Value::as_bool) {
            self.show_memory = v;
        }
        if let Some(v) = values.get("coverShape").and_then(Value::as_str) {
            // Ignore unsupported values in hand-edited profiles.
            self.cover_shape = if v == COVER_SHAPE_PORTRAIT {
                COVER_SHAPE_PORTRAIT
            } else {
                COVER_SHAPE_SQUARE
            }
            .to_string();
        }
        if let Some(v) = values.get("backgroundLowPower").and_then(Value::as_bool) {
            self.background_low_power = v;
        }
    }

    /// The `window` bag: the normal placement to remember (Argus
    /// `preferences::save_window`), or `None` when the geometry is unset or
    /// unusable — a start then opens centered.
    pub fn window_placement(&self) -> Option<WindowPlacement> {
        let placement = WindowPlacement {
            rect: [
                self.window_x.round() as i32,
                self.window_y.round() as i32,
                (self.window_x + self.window_width).round() as i32,
                (self.window_y + self.window_height).round() as i32,
            ],
            maximized: self.window_maximized,
        };
        placement.valid().then_some(placement)
    }

    /// Restores from the `window` bag (Argus `preferences::window` + the
    /// restore side of `window_state.rs`).
    pub fn apply_window(&mut self, window: &WindowPlacement) {
        let [left, top, right, bottom] = window.rect;
        self.window_x = left as f32;
        self.window_y = top as f32;
        self.window_width = (right - left) as f32;
        self.window_height = (bottom - top) as f32;
        self.window_maximized = window.maximized;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependent_switches_follow_parents() {
        let mut s = Settings {
            use_bangumi_data: false,
            use_bangumi_data_air_time: true,
            ..Default::default()
        };
        s.sanitize();
        assert!(!s.use_bangumi_data_air_time);
    }

    #[test]
    fn interval_is_clamped_under_the_download_switch() {
        let mut s = Settings {
            bangumi_data_auto_update: true,
            bangumi_data_check_interval: 200,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.bangumi_data_check_interval, 90);
    }

    #[test]
    fn the_check_interval_is_clamped_in_days() {
        let mut s = Settings {
            bangumi_data_auto_update: true,
            bangumi_data_check_interval: -5,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.bangumi_data_check_interval, DATA_INTERVAL_MIN);
        let mut s = Settings {
            bangumi_data_auto_update: true,
            bangumi_data_check_interval: 90,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.bangumi_data_check_interval, 90);
    }

    #[test]
    fn automatic_updates_own_the_check_interval() {
        let mut s = Settings {
            bangumi_data_check_interval: 30,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.saved_value(), serde_json::json!({}));
        assert_eq!(s.bangumi_data_check_interval, DATA_INTERVAL_DEFAULT);

        let mut s = Settings {
            bangumi_data_auto_update: true,
            bangumi_data_check_interval: 30,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(
            s.saved_value(),
            serde_json::json!({
                "bangumiDataAutoUpdate": true,
                "bangumiDataCheckInterval": 30
            })
        );
        assert_eq!(s.bangumi_data_check_interval, 30);
    }

    #[test]
    fn font_size_out_of_range_falls_back_to_the_default() {
        let settings: Settings = serde_json::from_str(r#"{"themeMode":"dark"}"#).unwrap();
        assert_eq!(settings.font_size, FONT_SIZE_DEFAULT);
        assert_eq!(settings.theme_mode, "dark");
        assert_eq!(settings.language, LANGUAGE_SYSTEM);
        assert_eq!(settings.ui_scale, UI_SCALE_DEFAULT);
        assert!(settings.font_family.is_empty());
        let mut s = Settings {
            font_size: 25,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.font_size, FONT_SIZE_DEFAULT);
        let mut s = Settings {
            font_size: 0,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.font_size, FONT_SIZE_DEFAULT);
        // A value in the range is kept.
        let mut s = Settings {
            font_size: 16,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.font_size, 16);
    }

    /// The scale keeps the Argus bounds; a stored value outside them reads
    /// as the default, like the font size.
    #[test]
    fn ui_scale_out_of_range_falls_back_to_the_default() {
        let mut s = Settings {
            ui_scale: 200,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.ui_scale, UI_SCALE_DEFAULT);
        let mut s = Settings {
            ui_scale: 79,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.ui_scale, UI_SCALE_DEFAULT);
        let mut s = Settings {
            ui_scale: 150,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.ui_scale, 150);
    }

    #[test]
    fn theme_dark_resolves_the_three_modes() {
        assert!(
            !Settings {
                theme_mode: "light".into(),
                ..Default::default()
            }
            .theme_dark(true)
        );
        assert!(
            Settings {
                theme_mode: "dark".into(),
                ..Default::default()
            }
            .theme_dark(false)
        );
        // "system" (and any unknown value) follows the OS appearance.
        assert!(Settings::default().theme_dark(true));
        assert!(!Settings::default().theme_dark(false));
    }

    #[test]
    fn mcp_write_follows_the_master_switch() {
        let mut s = Settings {
            mcp_enabled: false,
            mcp_write_enabled: true,
            ..Default::default()
        };
        s.sanitize();
        assert!(!s.mcp_write_enabled);

        let mut s = Settings {
            mcp_enabled: true,
            mcp_write_enabled: true,
            ..Default::default()
        };
        s.sanitize();
        assert!(s.mcp_write_enabled);
    }

    #[test]
    fn round_trips_json() {
        let s = Settings::default();
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn settings_json_keys_are_camel_case_and_sparse() {
        // Argus `Settings` shape: camelCase keys, only non-default values
        // (`settings/store.rs::saved`), and no appearance keys at all.
        let s = Settings {
            theme_mode: "dark".into(),
            mcp_enabled: true,
            ..Default::default()
        };
        let saved = s.saved_value();
        let obj = saved.as_object().unwrap();
        assert_eq!(obj.get("themeMode"), Some(&Value::from("dark")));
        assert_eq!(obj.get("mcpEnabled"), Some(&Value::from(true)));
        assert!(obj.get("theme_mode").is_none(), "no snake_case keys");
        assert!(
            obj.get("showStatusBar").is_none(),
            "the display switches live in the bag"
        );
        assert!(
            obj.get("fontSize").is_none(),
            "appearance lives in the preferences bag"
        );
        // A fully default settings object writes as `{}`.
        assert_eq!(Settings::default().saved_value(), serde_json::json!({}));
    }

    #[test]
    fn the_render_backend_keys_stay_sparse() {
        // `hardwareAcceleration`/`graphicsAdapter` are typed settings (Argus
        // `Settings`); the defaults — acceleration on, the automatic adapter —
        // write nothing, and a pinned card round-trips as its identifiers.
        use crate::graphics::{GraphicsAdapter, SelectedAdapter};
        assert!(
            Settings::default()
                .saved_value()
                .as_object()
                .unwrap()
                .is_empty()
        );

        let pinned = Settings {
            hardware_acceleration: false,
            graphics_adapter: GraphicsAdapter::Adapter(SelectedAdapter {
                vendor_id: 0x10de,
                device_id: 0x1234,
                sub_sys_id: None,
                pci: Some((1, 0, 0)),
                name: "Contoso Card".into(),
            }),
            ..Default::default()
        };
        let saved = pinned.saved_value();
        let obj = saved.as_object().unwrap();
        assert_eq!(obj.get("hardwareAcceleration"), Some(&Value::from(false)));
        assert_eq!(
            obj.get("graphicsAdapter").unwrap()["vendorId"],
            Value::from(0x10de)
        );

        let back: Settings = serde_json::from_value(saved).unwrap();
        assert_eq!(back, pinned);

        // Acceleration off keeps the choice for when it is on again (Argus
        // keeps the card through software rendering): no cascade resets it.
        let mut off = Settings {
            hardware_acceleration: false,
            ..Default::default()
        };
        off.sanitize();
        assert_eq!(off.graphics_adapter, GraphicsAdapter::Auto);
    }

    #[test]
    fn appearance_round_trips_through_the_values_bag() {
        let s = Settings {
            font_size: 17,
            ui_scale: 110,
            font_family: "Contoso Sans".into(),
            mono_font_family: "Contoso Mono".into(),
            ui_motion: "off".into(),
            ..Default::default()
        };
        let values = s.appearance_values();
        assert_eq!(values.get("fontSize"), Some(&Value::from(17)));
        assert_eq!(values.get("uiScale"), Some(&Value::from(110)));
        assert_eq!(values.get("fontFamily"), Some(&Value::from("Contoso Sans")));
        assert_eq!(
            values.get("monoFontFamily"),
            Some(&Value::from("Contoso Mono"))
        );
        assert_eq!(values.get("motion.ui"), Some(&Value::from("off")));

        let mut back = Settings::default();
        back.apply_appearance(&values);
        assert_eq!(back.font_size, 17);
        assert_eq!(back.ui_scale, 110);
        assert_eq!(back.font_family, "Contoso Sans");
        assert_eq!(back.mono_font_family, "Contoso Mono");
        assert_eq!(back.ui_motion, "off");

        // Defaults write nothing.
        assert!(Settings::default().appearance_values().is_empty());
    }

    #[test]
    fn collapsing_preserves_the_last_expanded_width_across_restarts() {
        let mut prefs = Prefs::default();
        assert!(prefs.set_nav_width(105.6));
        assert!(prefs.set_nav_width(crate::nav_layout::NAV_RAIL));
        assert!(!prefs.set_nav_width(crate::nav_layout::NAV_RAIL));
        let mut restored = Prefs::default();
        restored.apply_values(&prefs.values());
        assert!(restored.nav_collapsed);
        assert_eq!(restored.nav_width, 106.);
        assert!(restored.set_nav_width(NAV_WIDTH_DEFAULT));
        assert!(!restored.nav_collapsed);
        assert!(restored.values().is_empty());
    }

    #[test]
    fn preference_values_round_trip() {
        let mut p = Prefs {
            window_x: 366.,
            window_y: 48.,
            window_width: 992.,
            window_height: 780.,
            window_maximized: true,
            nav_position: "top".into(),
            nav_collapsed: true,
            nav_width: 200.,
            always_on_top: true,
            start_page: "calendar".into(),
            collection_type: 3,
            show_status_bar: true,
            show_memory: false,
            cover_shape: COVER_SHAPE_PORTRAIT.into(),
            background_low_power: true,
        };
        let values = p.values();
        // Argus key names; `navExpanded` is our `nav_collapsed`, inverted.
        assert_eq!(values.get("navPosition"), Some(&Value::from("top")));
        assert_eq!(values.get("navExpanded"), Some(&Value::from(false)));
        assert_eq!(values.get("navWidth"), Some(&Value::from(200.0)));
        assert_eq!(values.get("alwaysOnTop"), Some(&Value::from(true)));
        assert_eq!(values.get("startPage"), Some(&Value::from("calendar")));
        assert_eq!(values.get("collectionType"), Some(&Value::from(3)));
        assert_eq!(values.get("showStatusBar"), Some(&Value::from(true)));
        assert_eq!(values.get("showMemory"), Some(&Value::from(false)));
        assert_eq!(values.get("coverShape"), Some(&Value::from("portrait")));
        assert_eq!(values.get("backgroundLowPower"), Some(&Value::from(true)));

        let window = p.window_placement().unwrap();
        assert_eq!(
            window,
            WindowPlacement {
                rect: [366, 48, 1358, 828],
                maximized: true
            }
        );

        let mut back = Prefs::default();
        back.apply_values(&values);
        back.apply_window(&window);
        // The rect rounds to whole points.
        p.window_x = 366.;
        p.window_y = 48.;
        p.window_width = 992.;
        p.window_height = 780.;
        assert_eq!(back, p);
    }

    #[test]
    fn the_inactive_window_limit_is_a_preference_bag_value() {
        // 后台窗口低功耗 lives in the preferences values bag (a performance
        // preference, not a typed setting); its default is **off** (full
        // frame rate, the Argus window口径), so only the opt-in throttle is
        // written.
        let p = Prefs::default();
        assert!(!p.background_low_power);
        assert!(p.values().get("backgroundLowPower").is_none());

        let p = Prefs {
            background_low_power: true,
            ..Default::default()
        };
        let values = p.values();
        assert_eq!(values.get("backgroundLowPower"), Some(&Value::from(true)));

        let mut back = Prefs::default();
        back.apply_values(&values);
        assert!(back.background_low_power);

        // A hand-edited non-boolean value leaves the default alone.
        let mut untouched = Prefs::default();
        untouched.apply_values(
            &serde_json::json!({"backgroundLowPower": "on"})
                .as_object()
                .unwrap()
                .clone(),
        );
        assert!(!untouched.background_low_power);
    }

    #[test]
    fn default_preferences_write_nothing() {
        // A `values` bag and a `window` bag only carry what the user chose.
        let p = Prefs::default();
        assert!(p.values().is_empty());
        assert_eq!(p.window_placement(), None);
    }

    #[test]
    fn the_window_bag_keeps_the_normal_placement() {
        // A maximized window still remembers where it restores to
        // (Argus `window_state.rs`: normal placement, never the maximized
        // screen bounds).
        let p = Prefs {
            window_x: 100.,
            window_y: 200.,
            window_width: 800.,
            window_height: 600.,
            window_maximized: true,
            ..Default::default()
        };
        assert_eq!(
            p.window_placement(),
            Some(WindowPlacement {
                rect: [100, 200, 900, 800],
                maximized: true
            })
        );
    }

    #[test]
    fn unusable_window_geometry_is_not_restored() {
        // Argus `WindowPlacement::valid`: implausible coordinates and
        // degenerate sizes are refused.
        assert!(
            !WindowPlacement {
                rect: [0, 0, 0, 0],
                maximized: false
            }
            .valid()
        );
        assert!(
            !WindowPlacement {
                rect: [10, 10, 20, 20],
                maximized: false
            }
            .valid(),
            "a 10px window is degenerate"
        );
        assert!(
            !WindowPlacement {
                rect: [-1_000_000, 0, 500, 500],
                maximized: false
            }
            .valid()
        );
        assert!(
            !WindowPlacement {
                rect: [0, 0, 100_000, 500],
                maximized: false
            }
            .valid(),
            "wider than 32768"
        );
        assert!(
            WindowPlacement {
                rect: [-1500, 40, -200, 850],
                maximized: true
            }
            .valid(),
            "a monitor left of the primary is fine (Argus's own test value)"
        );
    }

    #[test]
    fn settings_save_the_login_guide_flag_only_after_first_use() {
        let default = Settings::default();
        assert!(!default.login_guide_seen);
        assert!(default.saved_value().get("loginGuideSeen").is_none());

        let seen = Settings {
            login_guide_seen: true,
            ..Default::default()
        };
        assert_eq!(
            seen.saved_value().get("loginGuideSeen"),
            Some(&Value::Bool(true))
        );

        // The sparse file reads back with `#[serde(default)]` unchanged.
        let back: Settings =
            serde_json::from_value(serde_json::json!({"loginGuideSeen": true})).unwrap();
        assert!(back.login_guide_seen);
        let missing: Settings = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(!missing.login_guide_seen);

        assert!(!Prefs::default().values().contains_key("loginGuideSeen"));
    }
}
