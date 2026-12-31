//! Process-wide translation lookup, adapted from Argus `argus-core/src/i18n.rs`.
//! `bangumi_view_logic::catalog` supplies the embedded catalogs through
//! [`register_embedded_catalog`]. Missing translations fall back to the
//! source language, then to the key.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Locale {
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en-US")]
    EnUs,
}

impl Locale {
    /// The catalog every other one is translated from, and the fallback for a
    /// missing key.
    pub const SOURCE: Locale = Locale::ZhCn;
    pub const ALL: [Locale; 2] = [Self::ZhCn, Self::EnUs];

    pub fn tag(self) -> &'static str {
        match self {
            Locale::ZhCn => "zh-CN",
            Locale::EnUs => "en-US",
        }
    }

    /// Resolves a BCP 47-ish tag ("en_US.UTF-8", "zh-Hant-TW"): the primary
    /// language subtag selects the catalog, regional variants share it. The
    /// first version has one Chinese catalog, so every `zh` tag resolves to it.
    pub fn from_tag(tag: &str) -> Option<Locale> {
        let language = tag.trim().split(['-', '_', '.', '@']).next()?;
        if language.is_empty() {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|locale| locale.tag()[..2].eq_ignore_ascii_case(language))
    }

    /// Resolve [`ENV`] before the POSIX locale variables, falling back to
    /// [`Self::SOURCE`]. The desktop resolves OS preferences in `bangumi_app::platform`.
    pub fn system() -> Locale {
        for name in [ENV, "LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(tag) = std::env::var(name)
                && let Some(locale) = Self::from_tag(&tag)
            {
                return locale;
            }
        }
        Self::SOURCE
    }
}

/// Flattens a catalog JSON document into dotted keys. Nested objects become
/// `parent.child`; a plural object (`{"one": …, "other": …}`) becomes one
/// entry per form (`key.one`, `key.other`), which [`format_count`] selects
/// from by the CLDR cardinal rules.
fn flatten(prefix: &str, value: serde_json::Value, out: &mut HashMap<String, String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, value) in map {
                let key = if prefix.is_empty() {
                    key
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(&key, value, out);
            }
        }
        serde_json::Value::String(text) => {
            out.insert(prefix.to_string(), text);
        }
        _ => {}
    }
}

const UNSET: u8 = u8::MAX;
static CURRENT: AtomicU8 = AtomicU8::new(UNSET);

type Entries = HashMap<String, String>;
type EmbeddedSections = &'static [(&'static str, &'static str)];

enum ApplicationCatalog {
    Loaded(Entries),
    Embedded {
        sections: EmbeddedSections,
        entries: OnceLock<Entries>,
    },
}

impl ApplicationCatalog {
    fn entries(&self) -> &Entries {
        match self {
            Self::Loaded(entries) => entries,
            Self::Embedded { sections, entries } => {
                entries.get_or_init(|| parse_sections(sections))
            }
        }
    }
}

fn parse_sections(sections: &[(&str, &str)]) -> Entries {
    let mut entries = HashMap::new();
    for (namespace, json) in sections {
        if let Ok(value) = serde_json::from_str(json) {
            flatten(namespace, value, &mut entries);
        }
    }
    entries
}

static APPLICATION_CATALOGS: [OnceLock<ApplicationCatalog>; Locale::ALL.len()] =
    [const { OnceLock::new() }; Locale::ALL.len()];

/// Registers a parsed catalog without coupling this crate to any interface.
pub fn register_catalog(locale: Locale, sections: &[(&str, &str)]) {
    APPLICATION_CATALOGS[locale as usize]
        .get_or_init(|| ApplicationCatalog::Loaded(parse_sections(sections)));
}

/// Registers static resources without parsing languages the application never
/// looks up (Argus `i18n.rs:283-288`).
pub fn register_embedded_catalog(locale: Locale, sections: EmbeddedSections) {
    APPLICATION_CATALOGS[locale as usize].get_or_init(|| ApplicationCatalog::Embedded {
        sections,
        entries: OnceLock::new(),
    });
}

/// Set on a child process's command to have it use the parent's locale.
pub const ENV: &str = "BANGUMI_LOCALE";

pub fn locale() -> Locale {
    match CURRENT.load(Ordering::Relaxed) {
        UNSET => {
            let initial = Locale::system();
            match CURRENT.compare_exchange(
                UNSET,
                initial as u8,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => initial,
                Err(n) => Locale::ALL[n as usize],
            }
        }
        n => Locale::ALL[n as usize],
    }
}

pub fn set_locale(locale: Locale) {
    CURRENT.store(locale as u8, Ordering::Relaxed);
}

/// The text for `key` in the current locale; use [`tr!`](crate::tr).
pub fn text(key: &str) -> String {
    lookup(locale(), key).to_string()
}

/// The text for `key` in a given locale, for text that must not depend on the
/// current one (a file several people may read).
pub fn text_in(locale: Locale, key: &str) -> String {
    lookup(locale, key).to_string()
}

/// The text for `key` with each `{name}` replaced; use [`tr!`](crate::tr).
pub fn format(key: &str, args: &[(&str, &dyn Display)]) -> String {
    format_in(locale(), key, args)
}

/// Formats without changing the process-wide language (also used by tests).
pub fn format_in(locale: Locale, key: &str, args: &[(&str, &dyn Display)]) -> String {
    let count = args
        .iter()
        .find(|(name, _)| *name == "count")
        .map(|(_, value)| value.to_string());
    format_args(locale, key, args, count.as_deref())
}

/// Selects a plural form from the raw number while `args` may display a
/// grouped count ("10,000 话" selects its form from 10000, not from the
/// grouped string).
pub fn format_count(key: &str, count: impl Display, args: &[(&str, &dyn Display)]) -> String {
    format_args(locale(), key, args, Some(&count.to_string()))
}

fn format_args(
    locale: Locale,
    key: &str,
    args: &[(&str, &dyn Display)],
    count: Option<&str>,
) -> String {
    for candidate in [locale, Locale::EnUs, Locale::SOURCE] {
        if let Some(count) = count {
            for form in [plural(candidate, count), "other"] {
                if let Some(template) = entry(candidate, &format!("{key}.{form}")) {
                    return render(template, args);
                }
            }
        }
        if let Some(template) = entry(candidate, key) {
            return render(template, args);
        }
    }
    key.to_owned()
}

/// CLDR cardinal categories for the supported languages (the full category
/// set — zero/one/two/few/many/other — stays in the machinery; zh is always
/// `other`, English selects `one` for exactly 1). Counts are raw numbers,
/// before display formatting.
fn plural(locale: Locale, count: &str) -> &'static str {
    let Ok(n) = count.parse::<f64>() else {
        return "other";
    };
    if !n.is_finite() {
        return "other";
    }
    let n = n.abs();
    let fraction = count
        .split_once('.')
        .is_some_and(|(_, digits)| !digits.is_empty());
    match locale {
        Locale::ZhCn => "other",
        Locale::EnUs if n == 1. && !fraction => "one",
        _ => "other",
    }
}

fn render(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        let value = tail
            .find('}')
            .and_then(|end| Some((args.iter().find(|(n, _)| *n == &tail[..end])?, end)));
        match value {
            Some(((_, value), end)) => {
                out.push_str(&value.to_string());
                rest = &tail[end + 1..];
            }
            None => {
                out.push('{');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

fn entry(locale: Locale, key: &str) -> Option<&'static str> {
    APPLICATION_CATALOGS[locale as usize]
        .get()
        .and_then(|catalog| catalog.entries().get(key))
        .map(String::as_str)
}

/// Every text in `locale`'s catalogs with its key, a message with plural forms
/// as one entry per form (`key.one`, `key.other`). Templates keep their
/// `{placeholders}`. For tests that tell the interface's own text from data.
pub fn texts(locale: Locale) -> impl Iterator<Item = (&'static str, &'static str)> {
    APPLICATION_CATALOGS[locale as usize]
        .get()
        .into_iter()
        .flat_map(|catalog| catalog.entries().iter())
        .map(|(key, text)| (key.as_str(), text.as_str()))
}

fn lookup(locale: Locale, key: &str) -> &str {
    [locale, Locale::EnUs, Locale::SOURCE]
        .into_iter()
        .find_map(|candidate| {
            entry(candidate, key).or_else(|| entry(candidate, &format!("{key}.other")))
        })
        .unwrap_or(key)
}

/// Looks up user-facing text: `tr!("common.cancel")`, or with placeholders,
/// `tr!("pages.calendar.watching", count = n)` for `"{count}人在看"`.
/// The i18n checker (`src-gpui/tests/i18n_check.rs`) verifies that every key
/// used this way exists and passes the placeholders the text needs.
#[macro_export]
macro_rules! tr {
    ($key:literal) => {
        $crate::i18n::text($key)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::format(
            $key,
            &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+],
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_tags_round_trip_and_names_resolve() {
        for locale in Locale::ALL {
            assert_eq!(Locale::from_tag(locale.tag()), Some(locale));
        }
        for (tag, locale) in [
            ("en", Locale::EnUs),
            ("en-GB", Locale::EnUs),
            ("en_US.UTF-8", Locale::EnUs),
            ("zh", Locale::ZhCn),
            ("zh-CN", Locale::ZhCn),
            ("zh-Hant-TW", Locale::ZhCn),
            ("ZH_cn", Locale::ZhCn),
        ] {
            assert_eq!(Locale::from_tag(tag), Some(locale), "{tag}");
        }
        for tag in ["", "system", "it-IT", "des"] {
            assert_eq!(Locale::from_tag(tag), None);
        }
    }

    #[test]
    fn cardinal_rules_select_english_forms_and_chinese_other() {
        for (count, form) in [
            ("0", "other"),
            ("1", "one"),
            ("1.0", "other"),
            ("1.5", "other"),
            ("2", "other"),
            ("-1", "one"),
            ("many", "other"),
        ] {
            assert_eq!(plural(Locale::EnUs, count), form, "{count}");
        }
        for count in ["0", "1", "2", "1.5"] {
            assert_eq!(plural(Locale::ZhCn, count), "other", "{count}");
        }
    }

    #[test]
    fn renders_placeholders_and_keeps_unknown_ones() {
        let args: [(&str, &dyn Display); 2] = [("a", &1), ("b", &"x")];
        assert_eq!(render("{a} and {b}, {a}", &args), "1 and x, 1");
        assert_eq!(render("{c} {a", &args), "{c} {a");
    }

    /// One shared registration: the catalogs are process-wide (OnceLock), so
    /// the global-state assertions live in a single test. Fixture strings are
    /// test data; the assertions are about the lookup structure.
    #[test]
    fn registered_catalogs_fall_back_select_plural_forms_and_show_missing_keys() {
        const ZH: &str = r#"{"greet": "fixture-zh", "onlyZh": "fixture-zh-only"}"#;
        const EN_FLAT: &str = r#"{"greet": "fixture-en"}"#;
        const EN_PLURAL: &str = r#"{"items": {"one": "fixture-one", "other": "fixture-other"}}"#;
        register_catalog(
            Locale::ZhCn,
            &[
                ("common", ZH),
                ("pages", r#"{"items": "fixture-zh-items"}"#),
            ],
        );
        register_catalog(Locale::EnUs, &[("common", EN_FLAT), ("pages", EN_PLURAL)]);

        // The English catalog wins for English; the source fills the gaps.
        assert_eq!(text_in(Locale::EnUs, "common.greet"), "fixture-en");
        assert_eq!(text_in(Locale::EnUs, "common.onlyZh"), "fixture-zh-only");
        assert_eq!(text_in(Locale::ZhCn, "common.greet"), "fixture-zh");
        // A key nothing defines shows the key itself; lookups never panic.
        assert_eq!(text_in(Locale::EnUs, "no.such.key"), "no.such.key");

        // Plural forms flatten to `key.form`; the raw count selects the form.
        let one: [(&str, &dyn Display); 1] = [("count", &"1")];
        assert_eq!(format_in(Locale::EnUs, "pages.items", &one), "fixture-one");
        let many: [(&str, &dyn Display); 1] = [("count", &"3")];
        assert_eq!(
            format_in(Locale::EnUs, "pages.items", &many),
            "fixture-other"
        );
        // The source locale keeps its single form.
        assert_eq!(
            format_in(Locale::ZhCn, "pages.items", &many),
            "fixture-zh-items"
        );
        assert_eq!(
            format_count_in(Locale::EnUs, "pages.items", 1, &one),
            "fixture-one"
        );
    }

    /// [`format_count`] with an explicit locale (the process-wide one is not
    /// touched: tests never call `set_locale`).
    fn format_count_in(
        locale: Locale,
        key: &str,
        count: impl Display,
        args: &[(&str, &dyn Display)],
    ) -> String {
        format_args(locale, key, args, Some(&count.to_string()))
    }
}
