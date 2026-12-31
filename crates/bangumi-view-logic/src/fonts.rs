//! The font families the user chooses for the interface and for monospaced
//! text: what a saved value means and which families stand in for the
//! characters a family lacks, and how the choice's list of installed
//! families is searched.
//!
//! Ported 1:1 from Argus `crates/argus-view-logic/src/fonts.rs:12-196`
//! (pure logic only; family enumeration and the settings UI stay in the UI
//! layer). A family is saved by the name the system lists it under in English
//! (or its only name), so that it still resolves after the display language
//! changes.

use bangumi_core::i18n::Locale;
use std::cmp::Ordering;

/// Which of the two families a choice is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontRole {
    /// Every interface text: labels, figures, titles and hints.
    Interface,
    /// Paths, command lines, addresses and ports.
    Mono,
}

impl FontRole {
    pub const ALL: [FontRole; 2] = [FontRole::Interface, FontRole::Mono];

    /// The preference the family is saved under.
    pub const fn key(self) -> &'static str {
        match self {
            FontRole::Interface => "fontFamily",
            FontRole::Mono => "monoFontFamily",
        }
    }

    /// The role whose preference is `key`.
    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.key() == key)
    }

    /// The name of the role in dialog arguments and control identifiers.
    pub const fn as_str(self) -> &'static str {
        match self {
            FontRole::Interface => "interface",
            FontRole::Mono => "mono",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.as_str() == name)
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Family names longer than this are no family's: the platform text system
/// has no limit, but installed families keep to a few dozen characters.
const LONGEST_NAME: usize = 256;

/// The family a saved value names, or `None` for the default: anything but
/// a non-empty name of printable characters (a value written by hand or by
/// another version) reads as the default. Argus reads the same rule from a
/// JSON value (`fonts.rs:62-69`); the bangumi setting is typed text.
pub fn saved(value: &str) -> Option<String> {
    let name = value.trim();
    (!name.is_empty()
        && name.chars().count() <= LONGEST_NAME
        && !name.chars().any(char::is_control))
    .then(|| name.to_owned())
}

/// An installed family, as the font choice lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Family {
    /// What is saved and asked of the text system: the name the platform
    /// lists the family under.
    pub name: String,
    /// The name in the interface language, where the family has one. The
    /// shared text system reports one name per family, so the list shows it
    /// for both (see the UI's font module for the deviation).
    pub shown: String,
    /// Every letter and digit has the same advance: the UI measures narrow
    /// and wide Latin letters alike (as in fonts that pair Latin with
    /// double-width CJK characters, which are not declared fixed-pitch).
    pub monospaced: bool,
    /// Has the characters the interface language writes beyond basic Latin
    /// (`script_sample`); the rest come from the fallback families.
    pub covers: bool,
}

impl Family {
    /// Whether `query` finds the family: a part of either name, ignoring
    /// case and spaces ("yahei" finds "Microsoft YaHei UI").
    pub fn matches(&self, query: &str) -> bool {
        let query = folded(query);
        query.is_empty()
            || folded(&self.name).contains(&query)
            || folded(&self.shown).contains(&query)
    }
}

/// `text` in lower case without its spaces, with the Turkish `İ` and `ı`
/// folded to `i` (Argus `search_fold::fold`, `fonts.rs:102-105`).
fn folded(text: &str) -> String {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_ascii() {
        return compact.to_ascii_lowercase();
    }
    compact
        .chars()
        .map(|ch| match ch {
            'İ' | 'ı' => 'i',
            _ => ch,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Sorts families by the name shown, with `compare` (the interface
/// language's collation), then by saved name; drops a second family listed
/// under a saved name already taken.
pub fn sort(families: &mut Vec<Family>, compare: impl Fn(&str, &str) -> Ordering) {
    families.sort_by(|a, b| compare(&a.shown, &b.shown).then_with(|| a.name.cmp(&b.name)));
    let mut seen = std::collections::HashSet::new();
    families.retain(|family| seen.insert(family.name.to_lowercase()));
}

/// The listed family `name` is, by its saved name or the name shown, in any
/// case: the text system matches family names that way, so a name typed or
/// saved in another case is the same family.
pub fn listed<'a>(families: &'a [Family], name: &str) -> Option<&'a Family> {
    families
        .iter()
        .find(|family| family.name == name)
        .or_else(|| {
            let name = name.to_lowercase();
            families.iter().find(|family| {
                family.name.to_lowercase() == name || family.shown.to_lowercase() == name
            })
        })
}

/// The families the font choice offers for `role`: all for the interface,
/// the monospaced ones for monospaced text, with `current` (the saved
/// choice) kept either way; those `query` finds.
pub fn offered<'a>(
    families: &'a [Family],
    role: FontRole,
    current: Option<&str>,
    query: &str,
) -> Vec<&'a Family> {
    families
        .iter()
        .filter(|family| {
            role == FontRole::Interface
                || family.monospaced
                || current.is_some_and(|current| family.name.eq_ignore_ascii_case(current))
        })
        .filter(|family| family.matches(query))
        .collect()
}

/// The pick after a search: the first row when the rows no longer show the
/// one picked, else `None` (the pick stays). `rows` is the list of row names
/// (`None` is the "default family" row).
pub fn followed_pick(rows: &[Option<String>], picked: Option<&str>) -> Option<Option<String>> {
    if rows.iter().any(|row| row.as_deref() == picked) {
        return None;
    }
    rows.first().cloned()
}

/// Characters the interface language writes beyond basic Latin, which a
/// family must have to show the interface's text in its own face. Characters
/// to look up, never shown: not catalog text.
pub fn script_sample(locale: Locale) -> &'static str {
    match locale {
        Locale::ZhCn => "进程设置简体", // i18n-ignore
        Locale::EnUs => "",
    }
}

/// Basic Latin letters and digits: a family without them (symbol, icon and
/// single-script fonts) cannot show the interface, whose figures, units and
/// names are written in them in every language.
pub const LATIN_SAMPLE: &str = "AZaz09";

/// The families that stand in for the characters `family` lacks, in order:
/// those after it in its theme list `list` (all of them when the family is
/// not in the list, as one the user chose), then the interface language's
/// `script` families. A family in both lists keeps its place in `script`,
/// which orders the CJK families by language.
pub fn fallbacks(family: &str, list: &[&str], script: &[&str]) -> Vec<String> {
    let rest = match list.iter().position(|name| *name == family) {
        Some(at) => &list[at + 1..],
        None => list,
    };
    let mut out: Vec<String> = Vec::new();
    for name in rest
        .iter()
        .filter(|name| !script.contains(name))
        .chain(script)
    {
        if *name != family && !out.iter().any(|kept| kept == name) {
            out.push((*name).to_owned());
        }
    }
    out
}

/// The theme `fonts` stack for a language tag's script (Argus maps its i18n
/// locale the same way at `frontend/theme.rs:510-518`): Japanese, Korean,
/// traditional Chinese, Hebrew and Arabic each take their own stack; every
/// other language — Simplified Chinese included — uses the default
/// `fallback` stack.
pub fn script_group(lang: &str) -> &'static str {
    let tag = lang.trim().to_ascii_lowercase();
    let (primary, rest) = tag
        .split_once(['-', '_'])
        .map_or((tag.as_str(), ""), |(primary, rest)| (primary, rest));
    match primary {
        "ja" => "japanese",
        "ko" => "korean",
        "he" | "iw" => "hebrew",
        "ar" => "arabic",
        "zh" if rest.starts_with("tw") || rest.starts_with("hk") || rest.starts_with("hant") => {
            "traditionalChinese"
        }
        _ => "fallback",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn family(name: &str, shown: &str, monospaced: bool) -> Family {
        Family {
            name: name.into(),
            shown: shown.into(),
            monospaced,
            covers: true,
        }
    }

    #[test]
    fn roles_round_trip_their_keys_and_names() {
        for role in FontRole::ALL {
            assert_eq!(FontRole::of_key(role.key()), Some(role));
            assert_eq!(FontRole::named(role.as_str()), Some(role));
        }
        assert_eq!(FontRole::of_key("fontSize"), None);
        assert_eq!(FontRole::Interface.index(), 0);
        assert_eq!(FontRole::Mono.index(), 1);
    }

    #[test]
    fn saved_values_name_a_family_or_the_default() {
        assert_eq!(saved("Inter"), Some("Inter".into()));
        assert_eq!(
            saved("  Microsoft YaHei UI "),
            Some("Microsoft YaHei UI".into())
        );
        assert_eq!(saved("微软雅黑"), Some("微软雅黑".into()));
        assert_eq!(saved(""), None);
        assert_eq!(saved("   "), None);
        assert_eq!(saved("Bad\nName"), None);
        assert_eq!(
            saved(&"x".repeat(LONGEST_NAME)),
            Some("x".repeat(LONGEST_NAME))
        );
        assert_eq!(saved(&"x".repeat(LONGEST_NAME + 1)), None);
    }

    #[test]
    fn queries_match_either_name_without_case_or_spaces() {
        let yahei = family("Microsoft YaHei UI", "微软雅黑 UI", false);
        assert!(yahei.matches(""));
        assert!(yahei.matches("yahei"));
        assert!(yahei.matches("YAHEI ui"));
        assert!(yahei.matches("雅黑"));
        assert!(!yahei.matches("consolas"));
    }

    #[test]
    fn listed_families_match_names_in_any_case() {
        let families = [
            family("Consolas", "Consolas", true),
            family("Microsoft YaHei", "微软雅黑", false),
        ];
        assert_eq!(listed(&families, "Consolas").unwrap().name, "Consolas");
        assert_eq!(listed(&families, "consolas").unwrap().name, "Consolas");
        assert_eq!(
            listed(&families, "微软雅黑").unwrap().name,
            "Microsoft YaHei"
        );
        assert!(listed(&families, "Contoso Sans").is_none());
    }

    #[test]
    fn sorting_follows_the_names_shown_and_drops_duplicates() {
        let mut families = vec![
            family("Segoe UI", "Segoe UI", false),
            family("Arial", "Arial", false),
            family("arial", "Arial", false),
            family("Consolas", "Consolas", true),
        ];
        sort(&mut families, |a, b| a.cmp(b));
        let names: Vec<_> = families.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Arial", "Consolas", "Segoe UI"]);
    }

    #[test]
    fn the_monospaced_choice_offers_monospaced_families_and_the_current_one() {
        let families = [
            family("Arial", "Arial", false),
            family("Consolas", "Consolas", true),
            family("Cascadia Mono", "Cascadia Mono", true),
        ];
        let names =
            |offered: Vec<&Family>| offered.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        assert_eq!(
            names(offered(&families, FontRole::Interface, None, "")).len(),
            3
        );
        assert_eq!(
            names(offered(&families, FontRole::Mono, None, "")),
            ["Consolas", "Cascadia Mono"]
        );
        assert_eq!(
            names(offered(&families, FontRole::Mono, Some("arial"), "")),
            ["Arial", "Consolas", "Cascadia Mono"]
        );
        assert_eq!(
            names(offered(&families, FontRole::Mono, None, "casc")),
            ["Cascadia Mono"]
        );
    }

    /// A search that hides the pick moves it to the first match (Argus
    /// `pages/settings/fonts.rs` `followed_pick`).
    #[test]
    fn a_search_that_hides_the_pick_picks_its_first_match() {
        let found = [Some("Georgia".to_string()), Some("Georgia Pro".to_string())];
        assert_eq!(
            followed_pick(&found, Some("SimHei")),
            Some(Some("Georgia".into()))
        );
        assert_eq!(followed_pick(&found, None), Some(Some("Georgia".into())));
        assert_eq!(followed_pick(&found, Some("Georgia Pro")), None);
        // Cleared: the default family's row is back, and with it the pick.
        let all = [None, Some("Arial".to_string()), Some("Georgia".to_string())];
        assert_eq!(followed_pick(&all, None), None);
        assert_eq!(followed_pick(&[], Some("SimHei")), None);
    }

    #[test]
    fn every_language_but_english_has_characters_to_check() {
        for locale in Locale::ALL {
            assert_eq!(script_sample(locale).is_empty(), locale == Locale::EnUs);
        }
    }

    /// The five script stacks each get their language; everything else takes
    /// the default stack (Argus theme.rs:510-518).
    #[test]
    fn language_scripts_map_to_their_font_groups() {
        assert_eq!(script_group("ja"), "japanese");
        assert_eq!(script_group("ja-JP"), "japanese");
        assert_eq!(script_group("ko"), "korean");
        assert_eq!(script_group("zh-TW"), "traditionalChinese");
        assert_eq!(script_group("zh-Hant"), "traditionalChinese");
        assert_eq!(script_group("zh-Hant-TW"), "traditionalChinese");
        assert_eq!(script_group("he"), "hebrew");
        assert_eq!(script_group("ar-SA"), "arabic");
        // Everything else, Simplified Chinese included, takes `fallback`.
        assert_eq!(script_group("zh-Hans"), "fallback");
        assert_eq!(script_group("zh-CN"), "fallback");
        assert_eq!(script_group("en-US"), "fallback");
        assert_eq!(script_group(""), "fallback");
    }

    /// Fallbacks skip the active family and keep the language-specific script order.
    #[test]
    fn theme_families_fall_back_to_the_rest_of_their_list() {
        let sans = ["PingFang SC", "SF Pro Text", "Hiragino Sans GB"];
        let chinese = [
            "PingFang SC",
            "Hiragino Sans GB",
            "Microsoft YaHei UI",
            "Yu Gothic UI",
            "Meiryo",
            "Segoe UI Symbol",
        ];
        let japanese = [
            "Hiragino Sans",
            "Yu Gothic UI",
            "Meiryo UI",
            "Meiryo",
            "PingFang SC",
            "Hiragino Sans GB",
            "Microsoft YaHei UI",
            "Segoe UI Symbol",
        ];
        assert_eq!(
            fallbacks("PingFang SC", &sans, &chinese),
            [
                "SF Pro Text",
                "Hiragino Sans GB",
                "Microsoft YaHei UI",
                "Yu Gothic UI",
                "Meiryo",
                "Segoe UI Symbol"
            ]
        );
        assert_eq!(
            fallbacks("SF Pro Text", &sans, &japanese),
            [
                "Hiragino Sans",
                "Yu Gothic UI",
                "Meiryo UI",
                "Meiryo",
                "PingFang SC",
                "Hiragino Sans GB",
                "Microsoft YaHei UI",
                "Segoe UI Symbol"
            ]
        );
    }

    /// A chosen family falls back to the whole theme list, so that the
    /// letters it lacks are drawn in the interface's own face before a CJK
    /// one; a CJK family chosen does not fall back to itself.
    #[test]
    fn chosen_families_fall_back_to_the_whole_theme_list() {
        let sans = ["PingFang SC", "SF Pro Text", "Hiragino Sans GB"];
        let chinese = [
            "PingFang SC",
            "Hiragino Sans GB",
            "Microsoft YaHei UI",
            "Yu Gothic UI",
            "Meiryo",
            "Segoe UI Symbol",
        ];
        assert_eq!(
            fallbacks("Inter", &sans, &chinese),
            [
                "SF Pro Text",
                "PingFang SC",
                "Hiragino Sans GB",
                "Microsoft YaHei UI",
                "Yu Gothic UI",
                "Meiryo",
                "Segoe UI Symbol"
            ]
        );
        assert_eq!(
            fallbacks("Hiragino Sans GB", &sans, &chinese),
            [
                "PingFang SC",
                "Microsoft YaHei UI",
                "Yu Gothic UI",
                "Meiryo",
                "Segoe UI Symbol"
            ]
        );
    }
}
