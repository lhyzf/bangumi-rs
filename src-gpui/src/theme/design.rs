//! Resolve colour and layout tokens from `resources/theme.json` following
//! Argus `frontend/theme.rs`. Malformed tokens log once and use defaults
//! so render paths can continue.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{Hsla, Pixels, Rgba, px, rgb};
use std::collections::HashSet;
use std::sync::Mutex;

/// An invalid document behaves like an empty theme.
pub fn design() -> &'static serde_json::Value {
    static DESIGN: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    DESIGN.get_or_init(|| {
        match serde_json::from_str(include_str!("../../../resources/theme.json")) {
            Ok(design) => design,
            Err(_) => {
                eprintln!("theme: invalid theme document, using defaults");
                serde_json::Value::default()
            }
        }
    })
}

/// Logs `message` about `key` once per process: token lookups run on render
/// paths, where a missing key would otherwise repeat the line every frame.
pub(super) fn warn_once(key: &str, message: &str) {
    static WARNED: std::sync::LazyLock<Mutex<HashSet<String>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashSet::new()));
    let mut warned = WARNED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if warned.insert(key.to_owned()) {
        eprintln!("theme: {message} `{key}`; using the default");
    }
}

/// Dark colours fall back to light, then transparent black.
pub fn token(name: &str, dark: bool) -> Hsla {
    let design = design();
    let css = design[if dark { "dark" } else { "light" }][name]
        .as_str()
        .or_else(|| design["light"][name].as_str());
    let Some(css) = css else {
        warn_once(name, "missing theme colour token");
        return Hsla::default();
    };
    parse_color(css).unwrap_or_else(|| {
        warn_once(name, "unparsable theme colour token");
        Hsla::default()
    })
}

/// A product token without a component-library role, for the active mode
/// (Argus `theme.rs:102-104`).
pub fn role(cx: &gpui_kit::App, key: &str) -> Hsla {
    token(
        key,
        cx.theme().mode == gpui_kit::component::theme::ThemeMode::Dark,
    )
}

/// Parse `#rrggbb` and `rgb(r g b / a)` as in Argus `theme.rs:782-801`.
pub(super) fn parse_color(css: &str) -> Option<Hsla> {
    if let Some(hex) = css.strip_prefix('#') {
        return u32::from_str_radix(hex, 16).ok().map(|hex| rgb(hex).into());
    }
    let components = css
        .strip_prefix("rgb(")
        .and_then(|s| s.strip_suffix(')'))?
        .split_whitespace()
        .filter(|part| *part != "/")
        .map(|part| part.parse::<f32>().ok())
        .collect::<Option<Vec<_>>>()?;
    if components.len() < 3 {
        return None;
    }
    Some(
        Rgba {
            r: components[0] / 255.,
            g: components[1] / 255.,
            b: components[2] / 255.,
            a: components.get(3).copied().unwrap_or(1.),
        }
        .into(),
    )
}

/// Missing layout dimensions fall back to zero.
pub fn dimension(key: &str) -> Pixels {
    match design()["layout"][key].as_f64() {
        Some(value) => px(value as f32),
        None => {
            warn_once(key, "missing theme layout token");
            px(0.)
        }
    }
}
