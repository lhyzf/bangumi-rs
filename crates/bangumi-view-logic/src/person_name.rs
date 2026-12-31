//! Split character and staff names into styled runs for the detail page. GPUI draws each
//! font size as a separate flex item. ICU's strict Chinese line breaks protect graphemes
//! and closing punctuation within each run. Keep spaces with the preceding token and omit
//! the separator if there is no Chinese name. A long unbreakable word can still exceed the
//! column.

use unicode_segmentation::UnicodeSegmentation;

/// How a token is styled by the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    /// `Name`: 14 px, the palette's default ink.
    Original,
    /// The `/` and the spaces around it: Gray, 14 px.
    Separator,
    /// `NameCn`: 12 px, Gray.
    Chinese,
}

/// One inline item of the name row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameToken {
    pub text: String,
    pub kind: NameKind,
}

/// Splits one style run at the ICU line-break opportunities. Each token is
/// one grapheme unless the breaker forbids a break between it and its
/// neighbour (closing brackets, small kana, the prolonged sound mark, ...).
/// The segmenter only sees this run, so tokens never cross a style boundary.
fn push_segment(tokens: &mut Vec<NameToken>, text: &str, kind: NameKind) {
    use icu_segmenter::LineSegmenter;
    use icu_segmenter::options::{LineBreakOptions, LineBreakStrictness};

    if text.is_empty() {
        return;
    }
    // The engine's interface-string wrapper uses `content_locale = zh`; it
    // selects ICU's ja/zh tailoring. Under strict that is the ja strict
    // table, so the locale is kept for parity with the wrapper.
    static CONTENT_LOCALE: icu_locale_core::LanguageIdentifier = icu_locale_core::langid!("zh");
    let mut options = LineBreakOptions::default();
    options.strictness = Some(LineBreakStrictness::Strict);
    options.content_locale = Some(&CONTENT_LOCALE);

    let mut breaks = LineSegmenter::new_for_non_complex_scripts(options)
        .segment_str(text)
        .peekable();
    // The iterator always starts with a break opportunity at byte 0, the
    // start of the run rather than a boundary between two graphemes.
    breaks.next();
    for (offset, grapheme) in text.grapheme_indices(true) {
        while matches!(breaks.peek(), Some(&at) if at < offset) {
            breaks.next();
        }
        let break_here = matches!(breaks.peek(), Some(&at) if at == offset);
        if break_here {
            breaks.next();
        }
        let can_join = tokens.last().is_some_and(|token| token.kind == kind);
        if can_join && !break_here {
            if let Some(last) = tokens.last_mut() {
                last.text.push_str(grapheme);
            }
        } else {
            tokens.push(NameToken {
                text: grapheme.to_string(),
                kind,
            });
        }
    }
}

/// The name row's items in reading order.
///
/// With a Chinese name the joined text is `"{name} / {name_cn}"`; without
/// one it is `"{name}"`. A token is one grapheme or a group of graphemes
/// between which ICU's strict UAX #14 line breaker found no break
/// opportunity (inside one style run). The last original token may carry
/// the trailing space, and the separator is `"/ "`.
pub fn name_row(name: &str, name_cn: &str) -> Vec<NameToken> {
    let mut tokens = Vec::new();
    push_segment(&mut tokens, name, NameKind::Original);
    if name_cn.is_empty() {
        return tokens;
    }
    match tokens.last_mut() {
        Some(last) => last.text.push(' '),
        None => tokens.push(NameToken {
            text: " ".to_string(),
            kind: NameKind::Original,
        }),
    }
    tokens.push(NameToken {
        text: "/ ".to_string(),
        kind: NameKind::Separator,
    });
    push_segment(&mut tokens, name_cn, NameKind::Chinese);
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(name: &str, name_cn: &str) -> String {
        name_row(name, name_cn)
            .into_iter()
            .map(|token| token.text)
            .collect()
    }

    #[test]
    fn no_chinese_name_keeps_the_original_name_alone() {
        let tokens = name_row("スカーレット", "");
        assert!(tokens.iter().all(|token| token.kind == NameKind::Original));
        assert_eq!(joined("スカーレット", ""), "スカーレット");
        // The prolonged sound mark and the small tsu join the grapheme
        // before them, so the row is no longer one token per grapheme.
        assert_eq!(
            tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>(),
            ["ス", "カー", "レッ", "ト"]
        );
    }

    #[test]
    fn the_separator_has_a_space_on_both_sides() {
        let tokens = name_row("君塚君彦", "君冢君彦");
        assert_eq!(joined("君塚君彦", "君冢君彦"), "君塚君彦 / 君冢君彦");
        let separators: Vec<&NameToken> = tokens
            .iter()
            .filter(|token| token.kind == NameKind::Separator)
            .collect();
        assert_eq!(separators.len(), 1);
        assert_eq!(separators[0].text, "/ ");
        // The leading space rides on the last original-name grapheme.
        let last_original = tokens
            .iter()
            .rev()
            .find(|token| token.kind == NameKind::Original)
            .expect("an original-name token");
        assert_eq!(last_original.text, "彦 ");
    }

    #[test]
    fn long_names_split_into_kinsoku_clusters() {
        let name = "シャーロット・有坂・アンダーソン";
        let name_cn = "夏洛特·有坂·安德森";
        let tokens = name_row(name, name_cn);
        assert_eq!(joined(name, name_cn), format!("{name} / {name_cn}"));
        assert_eq!(
            tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>(),
            [
                "シャー",
                "ロッ",
                "ト・",
                "有",
                "坂・",
                "ア",
                "ン",
                "ダー",
                "ソ",
                "ン ",
                "/ ",
                "夏",
                "洛",
                "特",
                "·",
                "有",
                "坂",
                "·",
                "安",
                "德",
                "森",
            ]
        );
    }

    #[test]
    fn grapheme_clusters_are_not_split() {
        let tokens = name_row("A\u{0301}👩\u{200d}👩\u{200d}👧\u{200d}👦", "");
        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].text, "A\u{0301}");
        assert_eq!(tokens[1].text, "👩\u{200d}👩\u{200d}👧\u{200d}👦");
    }

    #[test]
    fn empty_original_name_still_gets_the_separator() {
        assert_eq!(joined("", "中文名"), " / 中文名");
    }

    #[test]
    fn closing_brackets_join_the_grapheme_before_them() {
        let name = "小林彩";
        let name_cn = "小林彩（动画演出、监督）";
        let tokens = name_row(name, name_cn);
        assert_eq!(joined(name, name_cn), format!("{name} / {name_cn}"));
        assert!(
            tokens
                .iter()
                .any(|token| token.kind == NameKind::Chinese && token.text == "督）")
        );
        assert!(!tokens.iter().any(|token| token.text.starts_with('）')));
    }

    #[test]
    fn opening_brackets_join_the_grapheme_after_them() {
        let tokens = name_row("小林彩", "（动画演出、监督）");
        assert!(
            tokens
                .iter()
                .any(|token| token.kind == NameKind::Chinese && token.text == "（动")
        );
        assert!(!tokens.iter().any(|token| token.text.ends_with('（')));
    }

    #[test]
    fn bracket_clusters_stay_inside_one_style_segment() {
        let tokens = name_row("君塚君彦", "（监督）");
        let separator = tokens
            .iter()
            .find(|token| token.kind == NameKind::Separator)
            .expect("the separator token");
        assert_eq!(separator.text, "/ ");
        let opening = tokens
            .iter()
            .find(|token| token.text == "（监")
            .expect("the opening bracket joins the next Chinese grapheme");
        assert_eq!(opening.kind, NameKind::Chinese);
        let closing = tokens
            .iter()
            .find(|token| token.text == "督）")
            .expect("the closing bracket joins the previous Chinese grapheme");
        assert_eq!(closing.kind, NameKind::Chinese);

        // The original-name run keeps its own bracket cluster too; the
        // trailing space rides after that cluster's closing bracket.
        let tokens = name_row("テスト（仮）", "测试");
        let bracket = tokens
            .iter()
            .find(|token| token.kind == NameKind::Original && token.text.trim_end() == "（仮）")
            .expect("the original-name bracket cluster");
        assert_eq!(bracket.text, "（仮） ");
        assert!(tokens.iter().any(|token| token.kind == NameKind::Separator));
        assert_eq!(joined("テスト（仮）", "测试"), "テスト（仮） / 测试");
    }

    #[test]
    fn nested_brackets_form_one_cluster() {
        let tokens = name_row("A", "（「测试」）");
        assert!(tokens.iter().any(|token| token.text == "（「测"));
        assert!(tokens.iter().any(|token| token.text == "试」）"));
        assert_eq!(joined("A", "（「测试」）"), "A / （「测试」）");
    }

    #[test]
    fn terminal_punctuation_joins_the_previous_grapheme() {
        // Small tsu plus exclamation mark: the whole "だっ！" stays together.
        assert_eq!(
            name_row("だっ！", "")
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>(),
            ["だっ！"]
        );
        // Fullwidth, halfwidth and ASCII punctuation after a kana.
        for (input, expected) in [
            ("あ、", "あ、"),
            ("い。", "い。"),
            ("う，", "う，"),
            ("え．", "え．"),
            ("お？", "お？"),
            ("か！", "か！"),
            ("き：", "き："),
            ("く；", "く；"),
            ("け・", "け・"),
            ("こ…", "こ…"),
            ("さ‥", "さ‥"),
            ("し､", "し､"),
            ("す｡", "す｡"),
            ("せ･", "せ･"),
            ("た,", "た,"),
            ("ち.", "ち."),
            ("つ?", "つ?"),
            ("て!", "て!"),
            ("と:", "と:"),
            ("な;", "な;"),
        ] {
            assert_eq!(joined(input, ""), input);
            assert!(
                name_row(input, "")
                    .iter()
                    .any(|token| token.text == expected && token.kind == NameKind::Original),
                "{input:?} should cluster as {expected:?}"
            );
        }
        // U+00B7 MIDDLE DOT is UAX #14 class BA (break after), so unlike
        // the fullwidth katakana middle dot `・` (class NS) ICU allows a
        // break before it: it becomes its own token.
        assert_eq!(
            name_row("そ·", "")
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>(),
            ["そ", "·"]
        );
        // ASCII punctuation after Latin letters: ICU's strict UAX #14 also
        // forbids the breaks after the infix/numeric punctuation, so each
        // run up to an exclamation/question mark stays one token.
        assert_eq!(
            name_row("A.B?C!D:E;F,G", "")
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>(),
            ["A.B?", "C!", "D:E;F,G"]
        );
    }

    #[test]
    fn small_kana_join_the_previous_grapheme() {
        for input in ["きゃ", "キャ", "ｷｬ", "しっ"] {
            let tokens = name_row(input, "");
            assert_eq!(tokens.len(), 1, "{input:?} must be one cluster");
            assert_eq!(tokens[0].text, input);
        }
    }

    #[test]
    fn prolonged_sound_mark_joins_the_previous_grapheme() {
        assert_eq!(
            name_row("スカーレット", "")
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>(),
            ["ス", "カー", "レッ", "ト"]
        );
        for input in ["コーヒー", "ｺｰﾋｰ"] {
            let tokens = name_row(input, "");
            assert!(tokens.len() < input.graphemes(true).count(), "{input:?}");
            assert!(tokens.iter().all(|token| {
                let first = token.text.chars().next();
                first != Some('ー') && first != Some('ｰ')
            }));
        }
    }

    #[test]
    fn iteration_marks_join_the_previous_grapheme() {
        for (input, expected) in [
            ("はゝ", "はゝ"),
            ("いすゞ", "すゞ"),
            ("カヽ", "カヽ"),
            ("あヾ", "あヾ"),
            ("人々", "人々"),
            ("こ〻", "こ〻"),
        ] {
            let tokens = name_row(input, "");
            assert!(
                tokens.iter().any(|token| token.text == expected),
                "{input:?}"
            );
            assert_eq!(joined(input, ""), input);
        }
    }

    #[test]
    fn latin_words_follow_uax14_word_boundaries() {
        // A Latin word without a UAX #14 break remains a single token.
        let tokens = name_row("Charlotte", "");
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].text, "Charlotte");
        // Spaces remain break opportunities.
        assert_eq!(
            name_row("Charlotte Lotte", "")
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>(),
            ["Charlotte ", "Lotte"]
        );
    }
}
