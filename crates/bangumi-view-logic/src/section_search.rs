//! Pure search matching for sectioned settings pages (Settings and any
//! later section-rail page), ported from Argus
//! `crates/argus-view-logic/src/section_search.rs` 1:1.
//!
//! Queries split on whitespace into case-insensitive terms that must all match
//! somewhere across the section title and a card's searchable terms. A token
//! also matches across whitespace inside a single term so space-omitted
//! mixed-script input (such as "CPU温度" or "AI访问") finds spaced labels.

/// `text` in lower case, with the Turkish `İ` and `ı` folded to `i`
/// (Argus `search_fold::fold`): Unicode's default lowercase turns the
/// capital `İ` into `i` plus a combining dot, so "izin" would not find
/// "İzinler", and the dotless `ı` stays apart from `I`. Search folds all
/// four to a plain `i`.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'İ' | 'ı' => out.push('i'),
            _ => out.extend(ch.to_lowercase()),
        }
    }
    out
}

// Argus v0.10.1 limits this equivalence to settings labels and their
// queries. Names and identifiers keep their original distinction.
fn fold_label(text: &str) -> String {
    let folded = fold(text);
    if folded.contains('ё') {
        folded.replace('ё', "е")
    } else {
        folded
    }
}

/// Splits a raw search query into normalized lowercase tokens.
pub fn parse_query(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(fold_label)
        .filter(|token| !token.is_empty())
        .collect()
}

/// Normalizes one searchable string into `(folded, compact_without_whitespace)`.
fn normalize_text(text: &str) -> (String, Option<String>) {
    let lower = fold_label(text);
    if lower.chars().any(char::is_whitespace) {
        let compact: String = lower.chars().filter(|ch| !ch.is_whitespace()).collect();
        (lower, Some(compact))
    } else {
        (lower, None)
    }
}

fn normalized_contains((lower, compact): &(String, Option<String>), token: &str) -> bool {
    lower.contains(token)
        || compact
            .as_deref()
            .is_some_and(|compact| compact.contains(token))
}

/// Returns whether a card in `section_name` with `card_terms` matches all
/// normalized `tokens`.
pub fn card_matches(tokens: &[String], section_name: &str, card_terms: &[String]) -> bool {
    if tokens.is_empty() {
        return true;
    }
    let hay = normalize_text(section_name);
    let terms: Vec<_> = card_terms.iter().map(|t| normalize_text(t)).collect();
    tokens.iter().all(|token| {
        normalized_contains(&hay, token)
            || terms.iter().any(|term| normalized_contains(term, token))
    })
}

#[cfg(test)]
mod tests {
    use super::{card_matches, fold, parse_query};

    fn terms(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn empty_and_whitespace_queries_match_everything() {
        assert!(parse_query("").is_empty());
        assert!(parse_query("   \t\n  ").is_empty());
        assert!(card_matches(
            &parse_query("   "),
            "外观与导航",
            &terms(&["主题"])
        ));
    }

    #[test]
    fn matches_title_description_and_case_insensitively() {
        let card = terms(&["网络代理", "请求 api.bgm.tv 等网络资源时使用的代理方式"]);
        assert!(card_matches(&parse_query("api"), "通用", &card));
        assert!(card_matches(&parse_query("API"), "通用", &card));
        assert!(card_matches(&parse_query("网络资源"), "通用", &card));
        assert!(!card_matches(&parse_query("缓存"), "通用", &card));
    }

    #[test]
    fn multi_token_query_can_span_section_and_card() {
        let master = terms(&["使用 bangumi-data"]);
        let interval = terms(&["检查更新间隔天数", "0-90 天，0 表示每次启动都检查"]);
        let tokens = parse_query("bangumi 间隔");
        assert!(card_matches(&tokens, "bangumi-data 数据", &interval));
        assert!(!card_matches(&tokens, "bangumi-data 数据", &master));

        let both = parse_query("bangumi");
        assert!(card_matches(&both, "bangumi-data 数据", &master));
        assert!(card_matches(&both, "bangumi-data 数据", &interval));
    }

    #[test]
    fn matches_spaced_mixed_script_labels_without_spaces() {
        // Whitespace folds away inside one term: the section "AI 访问"
        // matches "AI访问", and "bangumi 数据" matches "bangumi数据".
        assert!(card_matches(
            &parse_query("AI访问"),
            "AI 访问",
            &terms(&["允许 AI 客户端访问"])
        ));
        assert!(card_matches(
            &parse_query("bangumi数据"),
            "bangumi 数据",
            &terms(&["使用 bangumi 数据"])
        ));
        assert!(card_matches(
            &parse_query("mcp访问"),
            "AI 访问",
            &terms(&["MCP 访问"])
        ));
    }

    #[test]
    fn section_title_alone_matches_all_cards_in_section() {
        let card = terms(&["用户缓存", "本地缓存 1.00KB"]);
        assert!(card_matches(&parse_query("缓存"), "缓存", &card));
        assert!(!card_matches(&parse_query("状态栏"), "缓存", &card));
    }

    #[test]
    fn settings_labels_match_russian_e_and_yo_in_both_directions() {
        let card = terms(&["Объём памяти"]);
        assert!(card_matches(&parse_query("ОБЪЕМ"), "", &card));
        assert!(card_matches(&parse_query("учёт объём"), "Учет", &card));
        assert!(!card_matches(&parse_query("объем диска"), "", &card));
        assert_ne!(fold("Е"), fold("Ё"));
    }

    #[test]
    fn turkish_dotted_capital_i_matches_a_plain_i() {
        assert_eq!(fold("İzmir ıI"), "izmir ii");
        let card = terms(&["Ayrıcalıklı hizmet", "İşlem önceliklerini değiştirir."]);
        assert!(card_matches(&parse_query("izin"), "İzinler", &card));
        assert!(card_matches(&parse_query("işlem"), "İzinler", &card));
        assert!(card_matches(&parse_query("AYRICALIKLI"), "İzinler", &card));
    }
}
