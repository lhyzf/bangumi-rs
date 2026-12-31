//! Translation validation adapted from Argus `scripts/i18n.mjs` and its terminology and
//! locale checks. The integration tests in `src-gpui/tests/i18n_check.rs` check key
//! coverage, plural forms, placeholders, markup, untranslated text and terminology.
//! Call-site checks validate argument names and detect hard-coded interface text.

use std::collections::{BTreeMap, BTreeSet};

/// The catalog every translation is written from.
pub const SOURCE: &str = "zh-CN";

/// CLDR cardinal categories; the machinery understands all six (the locales
/// select subsets via [`plural_categories`]).
pub const PLURAL_FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// One catalog message: plain text, or a plural object (`{"one": …}`), which
/// the runtime flattens to `key.one` / `key.other`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Text(String),
    Plural(BTreeMap<String, String>),
}

impl Entry {
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Plural(_) => None,
        }
    }
}

/// Flattens one namespace document to dotted keys. Nested objects become
/// `parent.child`; an object whose keys are all plural forms stays whole, as
/// one [`Entry::Plural`] (Argus `i18n.mjs` `flatten`).
pub fn flatten(json: &str) -> Result<BTreeMap<String, Entry>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| format!("invalid JSON: {error}"))?;
    let mut out = BTreeMap::new();
    walk("", &value, &mut out)?;
    Ok(out)
}

fn walk(
    prefix: &str,
    value: &serde_json::Value,
    out: &mut BTreeMap<String, Entry>,
) -> Result<(), String> {
    match value {
        serde_json::Value::Object(map) => {
            if is_plural(map) {
                let forms = map
                    .iter()
                    .map(|(key, value)| {
                        (key.clone(), value.as_str().unwrap_or_default().to_string())
                    })
                    .collect();
                out.insert(prefix.to_string(), Entry::Plural(forms));
                return Ok(());
            }
            for (key, value) in map {
                let key = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                walk(&key, value, out)?;
            }
            Ok(())
        }
        serde_json::Value::String(text) => {
            out.insert(prefix.to_string(), Entry::Text(text.clone()));
            Ok(())
        }
        _ => Err(format!("{prefix} is neither text nor a group")),
    }
}

fn is_plural(map: &serde_json::Map<String, serde_json::Value>) -> bool {
    !map.is_empty()
        && map
            .iter()
            .all(|(key, value)| PLURAL_FORMS.contains(&key.as_str()) && value.is_string())
}

/// The `{name}` placeholders of a template.
pub fn placeholders(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let tail = &rest[start + 1..];
        match tail.find('}') {
            Some(end) if tail[..end].chars().all(|c| c.is_alphanumeric() || c == '_') => {
                out.insert(tail[..end].to_string());
                rest = &tail[end + 1..];
            }
            _ => rest = tail,
        }
    }
    out
}

/// The `<tag>` names of a template, in order (nested markup must pair up).
pub fn tag_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let tail = &rest[start + 1..];
        let Some(end) = tail.find('>') else { break };
        let tag = &tail[..end];
        let name = tag.trim_start_matches('/').to_string();
        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            out.push(name);
        }
        rest = &tail[end + 1..];
    }
    out
}

/// Unclosed or mismatched `<tag>` markup, as one error (Argus
/// `locale-validation.mjs` `markupError`).
pub fn markup_error(text: &str) -> Option<String> {
    let mut stack: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let tail = &rest[start + 1..];
        let Some(end) = tail.find('>') else {
            break;
        };
        let tag = &tail[..end];
        let (closing, name) = match tag.strip_prefix('/') {
            Some(name) => (true, name),
            None => (false, tag),
        };
        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            if closing {
                if stack.pop().as_deref() != Some(name) {
                    return Some(format!("unexpected closing tag </{name}>"));
                }
            } else {
                stack.push(name.to_string());
            }
        }
        rest = &tail[end + 1..];
    }
    stack.pop().map(|tag| format!("unclosed tag <{tag}>"))
}

/// Whether the text contains Han characters (the "untranslated" detector).
pub fn has_han(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{3400}'..='\u{9FFF}').contains(&c) || ('\u{F900}'..='\u{FAFF}').contains(&c))
}

/// The CLDR categories a locale selects its plural object with.
pub fn plural_categories(locale: &str) -> &'static [&'static str] {
    if locale.starts_with("zh") {
        &["other"]
    } else {
        &["one", "other"]
    }
}

/// Forms whose text may spell the count out instead of keeping `{count}`
/// ("1 result"). Argus `locale-validation.mjs` `maySpellCount`.
pub fn may_spell_count(locale: &str, form: &str) -> bool {
    form == "one" && locale.starts_with("en")
}

/// The catalog-level checks of one key: plural shape, placeholders, tags,
/// empty and untranslated values (Argus `i18n.mjs` catalog loop).
pub fn value_errors(locale: &str, key: &str, source: &Entry, value: &Entry) -> Vec<String> {
    let mut errors = Vec::new();
    let source_text = match source {
        Entry::Text(text) => text,
        Entry::Plural(_) => {
            errors.push("the source has no plural forms".to_string());
            return errors;
        }
    };
    let want = placeholders(source_text);
    let forms: Vec<(String, &str)> = match value {
        Entry::Text(text) => vec![("text".to_string(), text.as_str())],
        Entry::Plural(map) => {
            if !want.contains("count") {
                errors.push("plural forms need {count} in the source text".to_string());
            }
            if !map.contains_key("other") {
                errors.push("plural forms need \"other\"".to_string());
            }
            let categories = plural_categories(locale);
            for form in map.keys() {
                if !categories.contains(&form.as_str()) {
                    errors.push(format!("unused plural form \"{form}\" for {locale}"));
                }
            }
            for category in categories {
                if !map.contains_key(*category) {
                    errors.push(format!("plural forms need \"{category}\" for {locale}"));
                }
            }
            map.iter()
                .map(|(form, text)| (form.clone(), text.as_str()))
                .collect()
        }
    };
    for (form, text) in forms {
        let label = if form == "text" {
            key.to_string()
        } else {
            format!("{key}.{form}")
        };
        let mut got = placeholders(text);
        if value.is_plural() && may_spell_count(locale, &form) {
            got.insert("count".to_string());
        }
        if got != want {
            errors.push(format!(
                "{label}: placeholders {} do not match the source {}",
                list(&got),
                list(&want)
            ));
        }
        if tag_names(text) != tag_names(source_text) {
            errors.push(format!("{label}: tags differ from the source"));
        }
        if let Some(message) = markup_error(text) {
            errors.push(format!("{label}: {message}"));
        }
        if !source_text.trim().is_empty() && text.trim().is_empty() {
            errors.push(format!("{label}: empty translation"));
        }
        if !locale.starts_with("zh") && !key.starts_with("common.languageName.") && has_han(text) {
            errors.push(format!("{label}: untranslated Chinese text"));
        }
    }
    errors
}

fn list(set: &BTreeSet<String>) -> String {
    if set.is_empty() {
        "none".to_string()
    } else {
        set.iter()
            .map(|name| format!("{{{name}}}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl Entry {
    fn is_plural(&self) -> bool {
        matches!(self, Self::Plural(_))
    }
}

// ---- Terminology ----------------------------------------------------------------------

/// The machine-readable terminology policy (`resources/terminology.json`):
/// the Argus section names plus the bangumi `forbidden` spellings table.
#[derive(Debug, Default, Clone)]
pub struct Terminology {
    /// Canonical abbreviation → translated aliases that must not be used.
    pub abbreviations: BTreeMap<String, Vec<String>>,
    /// Technical terms kept verbatim in every translation.
    pub identifiers: Vec<String>,
    /// Unit symbols kept verbatim (localized words such as 天/话 belong to
    /// `localizedPhrases` exceptions instead).
    pub units: Vec<String>,
    /// Catalog key → exact source-language label (`common.subjectId` =
    /// 条目 ID).
    pub exact_labels: BTreeMap<String, String>,
    /// Catalog key → terms allowed to be localized in that message.
    pub localized_phrases: BTreeMap<String, Vec<String>>,
    /// Locale → forbidden spelling → preferred spelling.
    pub forbidden: BTreeMap<String, BTreeMap<String, String>>,
}

impl Terminology {
    /// The repository's policy file, embedded at build time.
    pub fn embedded() -> Terminology {
        Self::parse(include_str!("../../../resources/terminology.json"))
            .expect("resources/terminology.json is valid")
    }

    pub fn parse(json: &str) -> Result<Terminology, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|error| format!("invalid JSON: {error}"))?;
        let mut term = Terminology::default();
        let strings = |value: &serde_json::Value| -> Vec<String> {
            value
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        if let Some(map) = value.get("abbreviations").and_then(|v| v.as_object()) {
            for (name, aliases) in map {
                term.abbreviations.insert(name.clone(), strings(aliases));
            }
        }
        term.identifiers = strings(&value["identifiers"]);
        term.units = strings(&value["units"]);
        for section in ["exactLabels", "localizedPhrases", "forbidden"] {
            let Some(map) = value.get(section).and_then(|v| v.as_object()) else {
                continue;
            };
            for (key, item) in map {
                match section {
                    "exactLabels" => {
                        if let Some(text) = item.as_str() {
                            term.exact_labels.insert(key.clone(), text.to_string());
                        }
                    }
                    "localizedPhrases" => {
                        term.localized_phrases.insert(key.clone(), strings(item));
                    }
                    _ => {
                        let mut nested = BTreeMap::new();
                        if let Some(inner) = item.as_object() {
                            for (bad, good) in inner {
                                if let Some(good) = good.as_str() {
                                    nested.insert(bad.clone(), good.to_string());
                                }
                            }
                        }
                        term.forbidden.insert(key.clone(), nested);
                    }
                }
            }
        }
        Ok(term)
    }
}

/// The terminology checks of one message against its source (Argus
/// `scripts/lib/terminology.mjs` `terminologyErrors`, without the exact-label
/// half: [`exact_label_errors`] pins source-language labels, which are not
/// literal translations).
pub fn terminology_errors(source: &str, text: &str, key: &str, term: &Terminology) -> Vec<String> {
    let mut errors = Vec::new();
    let original = plain(source);
    let translated = plain(text);
    let allowed = term.localized_phrases.get(key);
    for (name, aliases) in &term.abbreviations {
        for alias in aliases {
            if contains_phrase(&translated, alias) {
                errors.push(format!("use {name} instead of {alias}"));
            }
        }
        if allowed.is_some_and(|list| list.iter().any(|item| item == name)) {
            continue;
        }
        if contains_token(&original, name) && !contains_token(&translated, name) {
            errors.push(format!("abbreviation changed or missing: {name}"));
        }
    }
    for name in &term.identifiers {
        if contains_token(&original, name) && !contains_token(&translated, name) {
            errors.push(format!("technical term changed or missing: {name}"));
        }
    }
    for name in &term.units {
        let in_source = if name.chars().count() == 1 {
            source.trim() == *name || quantity_adjacent(source, name)
        } else {
            contains_token(&original, name)
        };
        let in_text = if name.chars().count() == 1 {
            text.trim() == *name || quantity_adjacent(text, name)
        } else {
            contains_token(&translated, name)
        };
        if in_source && !in_text {
            errors.push(format!("unit changed or missing: {name}"));
        }
    }
    errors
}

/// The exact-label policy (`exactLabels`): the source-language value of `key`
/// must be the canonical term, letter for letter ("Subject ID"/"条目ID" are
/// not the label for `common.subjectId`; "条目 ID" is).
pub fn exact_label_errors(text: &str, key: &str, term: &Terminology) -> Vec<String> {
    match term.exact_labels.get(key) {
        Some(exact) if text != *exact => vec![format!("label must be exactly {exact}")],
        _ => Vec::new(),
    }
}

/// The forbidden spellings of `locale` appearing in `text` (the bangumi
/// additions: Subject ID / 条目ID → 条目 ID, 重置 → 恢复默认).
pub fn forbidden_errors(text: &str, locale: &str, term: &Terminology) -> Vec<String> {
    let Some(table) = term.forbidden.get(locale) else {
        return Vec::new();
    };
    table
        .iter()
        .filter(|(bad, _)| text.contains(bad.as_str()))
        .map(|(bad, good)| format!("forbidden spelling \"{bad}\"; write \"{good}\""))
        .collect()
}

/// Text without `{placeholders}` and `<tags>`, as terminology matching runs on.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let next = rest
            .find(['{', '<'])
            .map(|at| (at, rest[at..].starts_with('{')));
        match next {
            Some((at, brace)) => {
                let tail = &rest[at + 1..];
                let end = tail.find(if brace { '}' } else { '>' });
                match end {
                    Some(end) => {
                        out.push(' ');
                        rest = &tail[end + 1..];
                    }
                    None => {
                        out.push_str(&rest[at..]);
                        break;
                    }
                }
            }
            None => {
                out.push_str(rest);
                break;
            }
        }
    }
    out
}

fn contains_token(haystack: &str, needle: &str) -> bool {
    occurrences(haystack, needle).into_iter().any(|at| {
        let before = haystack[..at].chars().next_back();
        let after = haystack[at + needle.len()..].chars().next();
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

/// Phrases keep their identity next to any letter or digit (Unicode
/// boundaries, as Argus matches aliases).
fn contains_phrase(haystack: &str, needle: &str) -> bool {
    occurrences(haystack, needle).into_iter().any(|at| {
        let before = haystack[..at].chars().next_back();
        let after = haystack[at + needle.len()..].chars().next();
        let word = |c: char| c.is_alphanumeric() || c == '_';
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

/// Whether `name` (a single-character unit) sits next to a quantity: a digit
/// or a `{placeholder}`, optionally through a `<tag>` ("12 B", "{count} 天").
fn quantity_adjacent(text: &str, name: &str) -> bool {
    occurrences(text, name).into_iter().any(|at| {
        let before = text[..at].trim_end();
        let before = match before.strip_suffix('>') {
            Some(rest) => match rest.rfind('<') {
                Some(tag_at) => rest[..tag_at].trim_end(),
                None => before,
            },
            None => before,
        };
        before
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_digit() || c == '}')
    })
}

fn occurrences(haystack: &str, needle: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = haystack[at..].find(needle) {
        out.push(at + found);
        at += found + needle.len().max(1);
    }
    out
}

// ---- Code scanning --------------------------------------------------------------------

/// One translation lookup written in the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSite {
    pub line: usize,
    /// `tr!`, `label`, `i18n::text`, `counted` or `quantity`.
    pub kind: &'static str,
    pub key: String,
    /// The `name = value` argument names of a `tr!` call.
    pub args: Vec<String>,
    /// The key was not a string literal; the checker cannot verify it.
    pub dynamic: bool,
}

/// The translation lookups in one Rust source file: `tr!("key")`,
/// `tr!("key", name = value)`, `label("key")`, `i18n::text("key")`,
/// `counted("key", …)` and `quantity("key", …)`. Only these forms are
/// whitelisted (Argus `i18n.mjs` scans the same shapes); a method call such as
/// `.label(x)` is not one of them, and the form names inside string literals
/// (this module's own needles, test fixtures) are not calls at all.
pub fn call_sites(source: &str) -> Vec<CallSite> {
    let (code, strings) = scan_code(source);
    let mut sites = Vec::new();
    for (kind, needle) in [
        ("tr!", "tr!("),
        ("label", "label("),
        ("i18n::text", "i18n::text("),
        ("counted", "counted("),
        ("quantity", "quantity("),
    ] {
        for at in occurrences(&code, needle) {
            let before = code[..at].chars().next_back();
            if kind == "tr!" {
                if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                    continue;
                }
            } else if kind == "i18n::text" {
                if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
                    continue;
                }
            } else if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            if strings.iter().any(|(start, end)| *start <= at && at < *end) {
                continue;
            }
            let line = code[..at].matches('\n').count() + 1;
            let mut args_at = at + needle.len();
            while code[args_at..].starts_with(|c: char| c.is_whitespace()) {
                args_at += 1;
            }
            let (key, dynamic) = match string_literal(&code, args_at) {
                Some((text, end)) => {
                    args_at = end;
                    (text, false)
                }
                None => (String::new(), true),
            };
            let args = if kind == "tr!" && !dynamic {
                call_argument_names(&code[args_at..])
            } else {
                Vec::new()
            };
            sites.push(CallSite {
                line,
                kind,
                key,
                args,
                dynamic,
            });
        }
    }
    sites.sort_by_key(|site| (site.line, site.kind));
    sites
}

/// The `name =` argument names of the rest of a `tr!` call, at the top level
/// of its argument list (values are skipped whole, nested calls included).
fn call_argument_names(rest: &str) -> Vec<String> {
    let bytes = rest.as_bytes();
    let mut names = Vec::new();
    let mut at = 0usize;
    let mut depth = 0usize;
    while at < bytes.len() {
        match bytes[at] {
            b'(' | b'[' | b'{' => {
                depth += 1;
                at += 1;
            }
            b')' | b']' | b'}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                at += 1;
            }
            b'"' => match string_literal(rest, at) {
                Some((_, end)) => at = end,
                None => at += 1,
            },
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'_' if depth == 0 => {
                let start = at;
                while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                    at += 1;
                }
                let name = &rest[start..at];
                let mut cursor = at;
                while bytes.get(cursor).is_some_and(|c| c.is_ascii_whitespace()) {
                    cursor += 1;
                }
                if bytes.get(cursor) == Some(&b'=') && bytes.get(cursor + 1) != Some(&b'=') {
                    names.push(name.to_string());
                    at = cursor + 1;
                }
            }
            b'=' => {
                at += 1;
            }
            _ => at += 1,
        }
    }
    names
}

/// A `"…"` literal starting at `at`, with its end index (after the quote).
fn string_literal(text: &str, at: usize) -> Option<(String, usize)> {
    if text[at..].chars().next()? != '"' {
        return None;
    }
    let mut out = String::new();
    let mut cursor = at + 1;
    while let Some(c) = text[cursor..].chars().next() {
        match c {
            '\\' => {
                let escaped = text[cursor + 1..].chars().next()?;
                out.push(escaped);
                cursor += 1 + escaped.len_utf8();
            }
            '"' => return Some((out, cursor + 1)),
            _ => {
                out.push(c);
                cursor += c.len_utf8();
            }
        }
    }
    None
}

/// Lines where user-facing text is written in the code instead of a catalog,
/// with their text (Argus `i18n.mjs` text-in-code loop): comments, everything
/// from the first `#[cfg(test)]` on, and `i18n-ignore` lines are exempt.
pub fn inline_copy_lines(source: &str) -> Vec<(usize, String)> {
    let code = strip_comments(source);
    let mut in_test = false;
    let mut out = Vec::new();
    for (index, (line, raw)) in code.lines().zip(source.lines()).enumerate() {
        let number = index + 1;
        if line.contains("#[cfg(test)]") {
            in_test = true;
        }
        if in_test || raw.contains("i18n-ignore") {
            continue;
        }
        if has_han(line) {
            out.push((number, line.trim().to_string()));
        }
    }
    out
}

/// The source with comments blanked out (line structure kept, so line
/// numbers survive) and string literals left as they are.
pub fn strip_comments(source: &str) -> String {
    scan_code(source).0
}

/// The same, plus the byte spans of the string literals (in the returned
/// text's coordinates), so callers can tell a call from the same shape
/// spelled inside a string.
pub fn scan_code(source: &str) -> (String, Vec<(usize, usize)>) {
    let mut out = String::with_capacity(source.len());
    let mut strings = Vec::new();
    let mut at = 0usize;
    while at < source.len() {
        let Some(c) = source[at..].chars().next() else {
            break;
        };
        let rest = &source[at..];
        match c {
            '/' if rest.starts_with("//") => {
                out.push_str("  ");
                at += 2;
                while at < source.len() {
                    let next = source[at..].chars().next().unwrap_or('\n');
                    at += next.len_utf8();
                    if next == '\n' {
                        out.push('\n');
                        break;
                    }
                    out.push(' ');
                }
            }
            '/' if rest.starts_with("/*") => {
                out.push_str("  ");
                at += 2;
                let mut pending = ' ';
                while at < source.len() {
                    let next = source[at..].chars().next().unwrap_or('\n');
                    at += next.len_utf8();
                    if next == '\n' {
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                    if pending == '*' && next == '/' {
                        break;
                    }
                    pending = next;
                }
            }
            '"' => {
                let start = out.len();
                out.push('"');
                at += 1;
                while at < source.len() {
                    let next = source[at..].chars().next().unwrap_or('"');
                    at += next.len_utf8();
                    out.push(next);
                    if next == '\\' {
                        if at < source.len() {
                            let escaped = source[at..].chars().next().unwrap_or('\\');
                            at += escaped.len_utf8();
                            out.push(escaped);
                        }
                    } else if next == '"' {
                        break;
                    }
                }
                strings.push((start, out.len()));
            }
            '\'' => {
                // A char literal ('x', '\n'); anything else is a lifetime.
                let mut lookahead = source[at + 1..].chars();
                let first = lookahead.next();
                let second = lookahead.next();
                let literal = matches!((first, second), (Some('\\'), _) | (Some(_), Some('\'')));
                out.push('\'');
                at += 1;
                if literal {
                    let mut escaped = false;
                    while at < source.len() {
                        let next = source[at..].chars().next().unwrap_or('\'');
                        at += next.len_utf8();
                        out.push(next);
                        if next == '\'' && !escaped {
                            break;
                        }
                        escaped = next == '\\' && !escaped;
                    }
                }
            }
            _ => {
                out.push(c);
                at += c.len_utf8();
            }
        }
    }
    (out, strings)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TERM: &str = r#"{
        "abbreviations": {"CPU": ["ЦП"]},
        "identifiers": ["PID", "Bangumi"],
        "units": ["B", "KB", "%", "px"],
        "exactLabels": {"common.pid": "PID"},
        "localizedPhrases": {"details.cpuTime": ["CPU"]},
        "forbidden": {"zh-CN": {"重置": "恢复默认"}}
    }"#;

    fn term() -> Terminology {
        Terminology::parse(TERM).unwrap()
    }

    #[test]
    fn flattens_nested_keys_and_keeps_plural_objects_whole() {
        let entries = flatten(r#"{"a": {"b": "x"}, "c": {"one": "1", "other": "n"}}"#).unwrap();
        assert_eq!(entries["a.b"], Entry::Text("x".into()));
        match &entries["c"] {
            Entry::Plural(forms) => assert_eq!(forms.len(), 2),
            other => panic!("expected a plural object, got {other:?}"),
        }
        assert!(flatten(r#"{"a": 1}"#).is_err());
    }

    #[test]
    fn extracts_placeholders_and_checks_markup() {
        // Only `{word}` is a placeholder (Argus `\{\w+\}`); the rest is text.
        assert_eq!(
            placeholders("{a} {b} {a} {bad-name}"),
            BTreeSet::from(["a".to_string(), "b".to_string()])
        );
        assert_eq!(tag_names("<x>y</x>"), vec!["x", "x"]);
        assert!(markup_error("<x>y</x>").is_none());
        assert!(markup_error("<x>y").is_some());
        assert!(markup_error("<x>y</z>").is_some());
    }

    #[test]
    fn value_checks_catch_placeholder_tag_plural_and_untranslated_slips() {
        let source = Entry::Text("x {count}".into());
        let ok = Entry::Text("y {count}".into());
        assert!(value_errors("en-US", "a.b", &source, &ok).is_empty());

        let missing = Entry::Text("y".into());
        assert!(
            value_errors("en-US", "a.b", &source, &missing)
                .iter()
                .any(|error| error.contains("placeholders"))
        );

        let plural = Entry::Plural(BTreeMap::from([
            ("one".to_string(), "y {count}".to_string()),
            ("other".to_string(), "y {count}".to_string()),
        ]));
        assert!(value_errors("en-US", "a.b", &source, &plural).is_empty());
        let broken = Entry::Plural(BTreeMap::from([(
            "many".to_string(),
            "y {count}".to_string(),
        )]));
        assert!(
            value_errors("en-US", "a.b", &source, &broken)
                .iter()
                .any(|error| error.contains("other"))
        );

        // A `one` form may spell the count out in English.
        let spelled = Entry::Plural(BTreeMap::from([
            ("one".to_string(), "one item".to_string()),
            ("other".to_string(), "y {count}".to_string()),
        ]));
        assert!(value_errors("en-US", "a.b", &source, &spelled).is_empty());

        // Han in a translation is untranslated — except native language names.
        let han = Entry::Text("汉字 {count}".into());
        assert!(
            value_errors("en-US", "a.b", &source, &han)
                .iter()
                .any(|error| error.contains("untranslated"))
        );
        assert!(value_errors("en-US", "common.languageName.zhCN", &source, &han).is_empty());
    }

    #[test]
    fn terminology_checks_keep_labels_terms_and_units() {
        let term = term();
        assert!(exact_label_errors("PID", "common.pid", &term).is_empty());
        assert!(
            exact_label_errors("进程号", "common.pid", &term)
                .iter()
                .any(|error| error.contains("exactly"))
        );
        assert!(
            terminology_errors("не PID", "ЦП", "a.b", &term)
                .iter()
                .any(|error| error.contains("instead"))
        );
        assert!(
            terminology_errors("看 PID", "watching", "a.b", &term)
                .iter()
                .any(|error| error.contains("PID"))
        );
        assert!(terminology_errors("用 CPU", "uses CPU", "a.b", &term).is_empty());
        // Localized phrases are keyed exceptions (the count keeps its unit).
        assert!(terminology_errors("用 CPU", "处理器", "details.cpuTime", &term).is_empty());
        assert!(
            terminology_errors("用 CPU", "处理器", "a.b", &term)
                .iter()
                .any(|error| error.contains("CPU"))
        );
        assert!(
            terminology_errors("512 B", "512 bytes", "a.b", &term)
                .iter()
                .any(|error| error.contains("unit"))
        );
        assert!(terminology_errors("100%", "100 %", "a.b", &term).is_empty());
    }

    #[test]
    fn forbidden_spellings_are_reported_with_the_preferred_one() {
        let term = term();
        assert!(forbidden_errors("恢复默认", "zh-CN", &term).is_empty());
        let errors = forbidden_errors("重置", "zh-CN", &term);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("恢复默认"));
        assert!(forbidden_errors("Reset", "en-US", &term).is_empty());
    }

    #[test]
    fn call_sites_find_the_whitelisted_forms_only() {
        let source = [
            "fn f() {",
            "    let a = tr!(\"actions.login.done\");",
            "    let b = tr!(\"pages.x\", count = n, name = format!(\"{}\", v));",
            "    let c = theme::label(\"common.cancel\");",
            "    let d = counted(\"pages.y\", n, &[]);",
            "    // tr!(\"commented.out\")",
            "    let e = thing.label(not_a_literal);",
            "}",
        ]
        .join("\n");
        let sites = call_sites(&source);
        assert_eq!(sites.len(), 4, "{sites:?}");
        assert_eq!(sites[0].key, "actions.login.done");
        assert_eq!(sites[1].key, "pages.x");
        assert_eq!(sites[1].args, vec!["count", "name"]);
        assert_eq!(sites[2].kind, "label");
        assert_eq!(sites[2].key, "common.cancel");
        assert_eq!(sites[3].kind, "counted");
        assert_eq!(sites[3].key, "pages.y");
        assert!(sites.iter().all(|site| !site.dynamic));
    }

    #[test]
    fn inline_copy_skips_comments_tests_and_ignored_lines() {
        let source = [
            "//! 模块说明",
            "fn f() {",
            "    let text = \"正文\"; // 注释",
            "    let ok = \"no text\"; // i18n-ignore 说明",
            "    let other = 1;",
            "}",
            "#[cfg(test)]",
            "mod tests { const FIXTURE: &str = \"样例\"; }",
        ]
        .join("\n");
        let lines = inline_copy_lines(&source);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].0, 3);
    }

    #[test]
    fn comment_stripping_keeps_strings_and_line_numbers() {
        let source = "let url = \"https://bgm.tv/a\"; // c\nlet b = 'x'; /* 块 */ let d = 1;";
        let stripped = strip_comments(source);
        assert!(stripped.contains("\"https://bgm.tv/a\""));
        assert!(stripped.contains("let d = 1;"));
        assert!(!stripped.contains("块"));
        assert_eq!(stripped.matches('\n').count(), source.matches('\n').count());
    }
}
