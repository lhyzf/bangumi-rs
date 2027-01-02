//! Repository-wide localization checks modeled on Argus scripts/i18n.mjs. Run with `cargo
//! test -p bangumi --test i18n_check` or as part of the workspace tests.
//! Check catalog registration, key parity, placeholders, tags, locale-specific plural forms
//! and terminology. Also check Rust lookups and flag literal Han text outside comments,
//! tests and i18n-ignore lines.
//! The ignored unused_keys_are_reported test provides a separate informational report.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use bangumi_view_logic::i18n_check as ic;

const SOURCE: &str = "zh-CN";

struct Repo {
    root: PathBuf,
}

impl Repo {
    fn new() -> Repo {
        Repo {
            root: Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("src-gpui has a parent")
                .to_path_buf(),
        }
    }

    fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.root.join(relative))
            .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
    }

    /// `namespace.key` → the entry, plus the namespace files for messages.
    fn catalogs(&self, locale: &str, errors: &mut Vec<String>) -> BTreeMap<String, ic::Entry> {
        let dir = self.root.join("locales").join(locale);
        let mut entries = BTreeMap::new();
        let Ok(names) = std::fs::read_dir(&dir) else {
            errors.push(format!("locales/{locale} is missing"));
            return entries;
        };
        for name in names.flatten() {
            let path = name.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let namespace = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default();
            let relative = format!("locales/{locale}/{namespace}.json");
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            match ic::flatten(&text) {
                Ok(map) => {
                    for (key, value) in map {
                        entries.insert(format!("{namespace}.{key}"), value);
                    }
                }
                Err(error) => errors.push(format!("{relative}: {error}")),
            }
        }
        entries
    }
}

/// Scan the layers that render text. Domain models and MCP responses are separate.
fn rust_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ["src-gpui/src", "crates/bangumi-view-logic/src"] {
        walk(&root.join(dir), root, &mut out);
    }
    out.sort();
    out
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, root, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(relative);
        }
    }
}

#[test]
fn catalogs_call_sites_and_code_pass_the_i18n_gate() {
    let repo = Repo::new();
    let mut errors: Vec<String> = Vec::new();
    let term = ic::Terminology::embedded();

    // ---- Catalogs ----------------------------------------------------------
    let locales_dir = repo.root.join("locales");
    let mut locales: Vec<String> = std::fs::read_dir(&locales_dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    locales.sort();
    if !locales.iter().any(|locale| locale == SOURCE) {
        errors.push(format!("locales/{SOURCE} is missing"));
    }

    // The registered languages must be the directories (Argus `i18n.mjs`).
    let catalog_source = repo.read("crates/bangumi-view-logic/src/catalog.rs");
    let registered: BTreeSet<String> = catalog_source
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("register!(")
                .and_then(|rest| rest.split(',').nth(1))
                .and_then(|part| part.split('"').nth(1))
                .map(str::to_string)
        })
        .collect();
    if registered.iter().cloned().collect::<Vec<_>>() != locales {
        errors.push(format!(
            "crates/bangumi-view-logic/src/catalog.rs: registered languages {registered:?} differ from locales/ {locales:?}"
        ));
    }

    let source = if locales.iter().any(|locale| locale == SOURCE) {
        repo.catalogs(SOURCE, &mut errors)
    } else {
        BTreeMap::new()
    };

    // The source is checked against itself: exact labels, alias spellings,
    // forbidden spellings, empty values (Argus `i18n.mjs` source loop).
    for (key, entry) in &source {
        for text in entry_texts(entry) {
            for message in ic::exact_label_errors(text, key, &term) {
                errors.push(format!("locales/{SOURCE} {key}: {message}"));
            }
            for message in ic::terminology_errors(text, text, key, &term) {
                errors.push(format!("locales/{SOURCE} {key}: {message}"));
            }
            for message in ic::forbidden_errors(text, SOURCE, &term) {
                errors.push(format!("locales/{SOURCE} {key}: {message}"));
            }
            if text.trim().is_empty() {
                errors.push(format!("locales/{SOURCE} {key}: empty translation"));
            }
        }
    }

    for locale in &locales {
        if locale == SOURCE {
            continue;
        }
        let catalog = repo.catalogs(locale, &mut errors);
        for (key, source_entry) in &source {
            let Some(entry) = catalog.get(key) else {
                errors.push(format!("locales/{locale} {key} is missing"));
                continue;
            };
            for message in ic::value_errors(locale, key, source_entry, entry) {
                errors.push(format!("locales/{locale} {key}: {message}"));
            }
            // Terminology between the source text and each translated form.
            if let (ic::Entry::Text(original), Some(text)) = (source_entry, entry.text()) {
                for message in ic::terminology_errors(original, text, key, &term) {
                    errors.push(format!("locales/{locale} {key}: {message}"));
                }
                for message in ic::forbidden_errors(text, locale, &term) {
                    errors.push(format!("locales/{locale} {key}: {message}"));
                }
            }
        }
        for key in catalog.keys() {
            if !source.contains_key(key) {
                errors.push(format!("locales/{locale} {key} is not in {SOURCE}"));
            }
        }
        // Native language names are the same word in every catalog.
        for (key, entry) in &source {
            if let Some(name) = key.strip_prefix("common.languageName.") {
                let Some(translated) = catalog.get(key) else {
                    continue;
                };
                if entry_texts(entry) != entry_texts(translated) {
                    errors.push(format!(
                        "locales/{locale} common.languageName.{name} must keep its native name"
                    ));
                }
            }
        }
    }

    // ---- Code --------------------------------------------------------------
    for file in rust_files(&repo.root) {
        let text = repo.read(&file);
        let mut findings: Vec<String> = Vec::new();

        for site in ic::call_sites(&text) {
            let where_ = format!("{}:{}", file, site.line);
            if site.dynamic {
                // `tr!` must carry a literal key (the macro's one checked
                // shape); the `label`/`text`/`counted`/`quantity` wrappers
                // forward a parameter in their own definitions.
                if site.kind == "tr!" {
                    errors.push(format!(
                        "{where_}: {} key must be a string literal",
                        site.kind
                    ));
                }
                continue;
            }
            let Some(entry) = source.get(&site.key) else {
                errors.push(format!(
                    "{where_}: {}(\"{}\") is not in locales/{SOURCE}",
                    site.kind, site.key
                ));
                continue;
            };
            let template = entry_texts(entry);
            match site.kind {
                "tr!" => {
                    for text in &template {
                        let want = ic::placeholders(text);
                        let got: BTreeSet<String> = site.args.iter().cloned().collect();
                        if got != want {
                            errors.push(format!(
                                "{where_}: tr!(\"{}\") passes {got:?}, the text needs {want:?}",
                                site.key
                            ));
                        }
                    }
                }
                "label" | "i18n::text" => {
                    if template
                        .iter()
                        .any(|text| !ic::placeholders(text).is_empty())
                    {
                        errors.push(format!(
                            "{where_}: {} needs formatted arguments: {}",
                            site.kind, site.key
                        ));
                    }
                }
                _ => {
                    if !template
                        .iter()
                        .all(|text| ic::placeholders(text).contains("count"))
                    {
                        errors.push(format!(
                            "{where_}: {} needs a catalog key with {{count}}: {}",
                            site.kind, site.key
                        ));
                    }
                }
            }
        }

        for (line, copy) in ic::inline_copy_lines(&text) {
            findings.push(format!("{}:{line}: text in code: {}", file, copy));
        }
        for (line, message) in forbidden_code_lines(&text, &term) {
            findings.push(format!("{}:{line}: {}", file, message));
        }

        for finding in findings {
            errors.push(format!("{finding} (add the copy to the catalogs)"));
        }
    }

    assert!(
        errors.is_empty(),
        "\n{}\n\n{} i18n problems in the locale catalogs",
        errors.join("\n"),
        errors.len()
    );
}

#[test]
#[ignore = "informational: lists catalog keys nothing seems to use"]
fn unused_keys_are_reported() {
    let repo = Repo::new();
    let mut errors = Vec::new();
    let source = repo.catalogs(SOURCE, &mut errors);
    let mut literals: Vec<String> = Vec::new();
    for file in rust_files(&repo.root) {
        let text = repo.read(&file);
        for site in ic::call_sites(&text) {
            if !site.dynamic {
                literals.push(site.key);
            }
        }
        // Keys built with `format!` keep their static prefix, as a pattern.
        for line in text.lines() {
            if let Some(start) = line.find('"')
                && let Some(end) = line[start + 1..].find('"')
            {
                literals.push(line[start + 1..start + 1 + end].to_string());
            }
        }
    }
    for key in source.keys() {
        let used = literals.iter().any(|literal| {
            if literal == key {
                return true;
            }
            // A parent written on its own ("settings.appearance" above
            // `settings.appearance.reset`) is extended at run time; a bare
            // namespace name ("actions", from the catalog list) is not
            // evidence of use (Argus `i18n.mjs` `extended` keeps two or more
            // segments).
            if literal.contains('.') && key.starts_with(&format!("{literal}.")) {
                return true;
            }
            // A key built with `format!` ("shell.page.{page}") is a pattern:
            // its static, dotted prefix stands for any extension of it.
            let dynamic = literal
                .contains('{')
                .then(|| literal.split('{').next())
                .flatten();
            dynamic.is_some_and(|prefix| prefix.contains('.') && key.starts_with(prefix))
        });
        if !used {
            println!("unused? {key}");
        }
    }
}

/// The forbidden spellings on code lines (outside comments, tests and
/// `i18n-ignore` lines), as the text-in-code check reports them.
fn forbidden_code_lines(text: &str, term: &ic::Terminology) -> Vec<(usize, String)> {
    let code = ic::strip_comments(text);
    let mut in_test = false;
    let mut out = Vec::new();
    for (index, (line, raw)) in code.lines().zip(text.lines()).enumerate() {
        if line.contains("#[cfg(test)]") {
            in_test = true;
        }
        if in_test || raw.contains("i18n-ignore") {
            continue;
        }
        for message in ic::forbidden_errors(line, SOURCE, term) {
            out.push((index + 1, message));
        }
    }
    out
}

fn entry_texts(entry: &ic::Entry) -> Vec<&str> {
    match entry {
        ic::Entry::Text(text) => vec![text.as_str()],
        ic::Entry::Plural(forms) => forms.values().map(String::as_str).collect(),
    }
}
