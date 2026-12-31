//! Embed both locales using the same namespace list (Argus `argus-view-logic/src/catalog.rs`).
//! Only debug builds include the network inspector. The host sets the locale
//! for both `bangumi_core::i18n` and the component library.

pub fn register() {
    use bangumi_core::i18n::{Locale, register_embedded_catalog};
    macro_rules! catalogs {
        ($locale:literal,$($name:literal),*) => { &[
            $(($name, include_str!(concat!("../../../locales/", $locale, "/", $name, ".json"))),)*
            #[cfg(debug_assertions)]
            ("network", include_str!(concat!("../../../locales/", $locale, "/network.json"))),
        ] };
    }
    macro_rules! register {
        ($locale:ident, $tag:literal) => {
            register_embedded_catalog(
                Locale::$locale,
                catalogs!(
                    $tag, "actions", "common", "dialogs", "domain", "format", "pages", "settings",
                    "shell"
                ),
            );
        };
    }
    register!(ZhCn, "zh-CN");
    register!(EnUs, "en-US");
}

#[cfg(test)]
mod tests {
    use bangumi_core::i18n::{Locale, text_in};
    use std::path::Path;

    /// The embedded catalogs are the files on disk: every registered lookup
    /// must return exactly the file's value (the fixtures are read back, not
    /// spelled out here).
    #[test]
    fn explicit_language_lookups_use_the_registered_desktop_resources() {
        super::register();
        let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
        for locale in Locale::ALL {
            let bytes = std::fs::read(locales.join(locale.tag()).join("common.json")).unwrap();
            let common: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                text_in(locale, "common.cancel"),
                common["cancel"].as_str().unwrap()
            );
        }
    }
}
