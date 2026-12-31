//! `bangumi_native` — the native host and interface (Argus-style split).
//!
//! `state`/`actions`/`reduce` are renderer-independent; `theme` resolves the
//! design tokens; `frontend` draws everything with GPUI Kit components.

pub mod actions;
pub mod app;
pub mod assets;
pub mod catalog;
pub mod frontend;
pub mod graphics;
#[cfg(debug_assertions)]
mod network_debug;
pub mod reduce;
pub mod service_holder;
pub mod state;
#[cfg(target_os = "windows")]
mod system_fonts;
pub mod theme;
pub mod widgets;

pub use service_holder::ServiceHandle;
pub mod http;
