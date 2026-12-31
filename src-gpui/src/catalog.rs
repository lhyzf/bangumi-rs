//! The desktop registers its catalogs with the shared translation API
//! (`bangumi_view_logic::catalog`, which embeds `locales/`) and sets the
//! language of all text (Argus `src-gpui/src/catalog.rs:1-12`).

pub use bangumi_view_logic::catalog::register;

/// Sets the language of everything drawn. The component library keeps a
/// catalog of its own for what it draws itself (accessibility labels and its
/// built-in menus); it follows the same tag and falls back to English for the
/// languages it lacks (verified on gpui-component 1.0.0, `lib.rs:161-164`).
pub fn set_locale(locale: bangumi_core::i18n::Locale) {
    bangumi_core::i18n::set_locale(locale);
    gpui_kit::component::set_locale(locale.tag());
}
