//! Platform-independent API models, parsing, cache rules and air-site data.

pub mod api;
pub mod cache;
pub mod data;
pub mod error;
pub mod html;
pub mod i18n;
// Keep model derives and manual implementations aligned with the API definitions.
#[allow(clippy::derivable_impls)]
#[allow(clippy::unnecessary_lazy_evaluations)]
pub mod models;

pub use error::CoreError;

/// OAuth application registered at <https://bgm.tv/dev/app> for the desktop callback.
pub const CLIENT_ID: &str = match option_env!("BANGUMI_CLIENT_ID") {
    Some(value) => value,
    None => "",
};
/// Native binaries are public clients (RFC 8252 §8.5). Build-time injection
/// keeps credentials out of source control, not out of distributed binaries.
pub const CLIENT_SECRET: &str = match option_env!("BANGUMI_CLIENT_SECRET") {
    Some(value) => value,
    None => "",
};
pub fn oauth_configured() -> bool {
    !CLIENT_ID.trim().is_empty() && !CLIENT_SECRET.trim().is_empty()
}
/// MSIX declares the common callback scheme in the package manifest.
pub const MICROSOFT_STORE: bool = cfg!(all(windows, feature = "microsoft-store"));
pub const REDIRECT_URL: &str = "bangumi-rs://authorize";
