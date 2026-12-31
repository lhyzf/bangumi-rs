//! Font family resolution: the theme's family stacks, the family the user
//! chose per role, and the fallbacks for the characters a family lacks (Argus
//! `src-gpui/src/frontend/theme.rs:355-600`).
//!
//! Suitability is probed like Argus's `system_fonts::family_usable`:
//! Windows asks DirectWrite (symbol fonts and fonts without basic Latin
//! letters and digits are unsuitable); other platforms ask the shared text
//! system whether the family itself — not its fallback — has the basic
//! Latin sample.

use super::design::design;
use bangumi_view_logic::fonts::{FontRole, script_group};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, FontFallbacks, SharedString};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// Large figures and titles use the display optical size where the system
/// has it, or the interface family the user chose.
pub fn display_font() -> SharedString {
    family(Kind::Display)
}

/// Addresses, ports, commands and code use the monospaced family.
pub fn mono_font() -> SharedString {
    family(Kind::Mono)
}

/// Hover hints: the family of the system's tooltips, which the interface's
/// native `title` tooltips used (or the interface family the user chose),
/// and the families for characters it lacks.
pub fn tooltip_font() -> (SharedString, FontFallbacks) {
    (family(Kind::Tooltip), fallbacks(Kind::Tooltip))
}

/// The interface families after the one in use, for characters it lacks.
pub fn font_fallbacks() -> FontFallbacks {
    fallbacks(Kind::Sans)
}

/// A family's part in the interface: a list in `resources/theme.json`'s
/// `fonts`, and the role whose chosen family takes its place.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Sans,
    Display,
    Mono,
    Tooltip,
}

impl Kind {
    const ALL: [Kind; 4] = [Kind::Sans, Kind::Display, Kind::Mono, Kind::Tooltip];

    fn key(self) -> &'static str {
        match self {
            Kind::Sans => "sans",
            Kind::Display => "display",
            Kind::Mono => "mono",
            Kind::Tooltip => "tooltip",
        }
    }

    fn role(self) -> FontRole {
        match self {
            Kind::Mono => FontRole::Mono,
            Kind::Sans | Kind::Display | Kind::Tooltip => FontRole::Interface,
        }
    }
}

/// What became of the family the user chose for a role, as last applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// None: the theme's families.
    Default,
    /// The family chosen is in use.
    Applied(SharedString),
    /// The system has no family by the name saved (uninstalled since, or the
    /// preferences came from another computer); the theme's are in use until
    /// it is installed again.
    Missing(SharedString),
    /// A symbol or icon font, or one without Latin letters, which cannot show
    /// the interface; the theme's are in use.
    Unsuitable(SharedString),
}

/// The families in use: the theme's first installed ones, with those the
/// user chose in their place.
struct Families {
    choice: [Option<SharedString>; 2],
    chosen: [Chosen; 2],
    kinds: [SharedString; 4],
    sample: &'static str,
    needs_fallback: bool,
}

thread_local! {
    /// The families the user chose, by `FontRole::index`; `apply` takes them up.
    static CHOICE: RefCell<[Option<SharedString>; 2]> = RefCell::default();
    /// The theme's own families, found once: what a choice falls back to.
    static THEME_FAMILIES: RefCell<Option<[SharedString; 4]>> = const { RefCell::new(None) };
    static FAMILIES: RefCell<Option<Families>> = const { RefCell::new(None) };
    /// The fallback lists by kind and interface language (the language slot
    /// is the script group, see `fallbacks`).
    static FALLBACKS: RefCell<HashMap<(u8, &'static str), FontFallbacks>> = RefCell::default();
    /// Changes with the families in use and with the base font size
    /// (`font_epoch`).
    static FONT_EPOCH: Cell<u32> = const { Cell::new(0) };
}

/// Advances the number measurements kept across frames compare
/// (`font_epoch`): what it measures has changed.
pub(super) fn bump_font_epoch() {
    FONT_EPOCH.set(FONT_EPOCH.get().wrapping_add(1));
}

/// The interface language changed: the fallback stacks re-resolve for the
/// new script and every measurement kept across frames re-measures in the
/// new language (Argus rebuilds its headers, menus and labels on
/// `set_locale`, `i18n.md:164`).
pub fn locale_changed() {
    FALLBACKS.with(|cache| cache.borrow_mut().clear());
    bump_font_epoch();
}

/// Sets the family the user chose for `role`, or none for the theme's; the
/// caller applies the theme again, which takes it up, and redraws.
pub fn choose_font(role: FontRole, family: Option<String>) {
    CHOICE.with(|choice| choice.borrow_mut()[role.index()] = family.map(SharedString::from));
}

/// What became of the family chosen for `role` when the theme was last applied.
pub fn chosen_font(role: FontRole) -> Chosen {
    FAMILIES.with(|families| {
        families
            .borrow()
            .as_ref()
            .map_or(Chosen::Default, |families| {
                families.chosen[role.index()].clone()
            })
    })
}

/// The selected interface face lacks part of the current language sample.
pub fn interface_uses_fallback() -> bool {
    FAMILIES.with(|families| families.borrow().as_ref().is_some_and(|f| f.needs_fallback))
}

/// The theme's own family for `role`: what is in use without a choice.
pub fn theme_font(role: FontRole) -> SharedString {
    let kind = match role {
        FontRole::Interface => Kind::Sans,
        FontRole::Mono => Kind::Mono,
    };
    THEME_FAMILIES
        .with(|families| families.borrow().as_ref().map(|f| f[kind as usize].clone()))
        .unwrap_or_else(|| listed(kind))
}

/// A number that changes whenever the families in use, or the base font
/// size, do: measurements kept across frames (column widths, toolbar levels)
/// compare it, as Argus's compare the font size (`theme.rs:468-473`).
pub fn font_epoch() -> u32 {
    FONT_EPOCH.get()
}

/// The family in use for `kind`; before the theme is applied (in tests), the
/// first of its theme list.
pub(super) fn family(kind: Kind) -> SharedString {
    FAMILIES
        .with(|families| {
            families
                .borrow()
                .as_ref()
                .map(|families| families.kinds[kind as usize].clone())
        })
        .unwrap_or_else(|| listed(kind))
}

fn listed(kind: Kind) -> SharedString {
    SharedString::new_static(theme_list(kind.key()).first().copied().unwrap_or_default())
}

/// The names of a `fonts` list of the theme.
fn theme_list(key: &str) -> Vec<&'static str> {
    design()["fonts"][key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .collect()
}

/// The families of a kind's theme list after the one in use, then the
/// interface language's CJK families, for the characters it lacks (Argus
/// `theme.rs:502-526`; the merge algorithm lives in
/// `bangumi-view-logic/src/fonts.rs`).
fn fallbacks(kind: Kind) -> FontFallbacks {
    // Argus keys this by (kind, locale); the language slot is the script
    // group (see the module doc).
    let script = script_group(interface_language());
    let key = (kind as u8, script);
    if let Some(cached) = FALLBACKS.with(|cache| cache.borrow().get(&key).cloned()) {
        return cached;
    }
    let fallbacks = FontFallbacks::from_fonts(bangumi_view_logic::fonts::fallbacks(
        &family(kind),
        &theme_list(kind.key()),
        &theme_list(script),
    ));
    FALLBACKS.with(|cache| cache.borrow_mut().insert(key, fallbacks.clone()));
    fallbacks
}

/// The interface language tag (Argus reads its i18n locale the same way at
/// `theme.rs:510-518`): the process-wide `bangumi_core::i18n` locale, which
/// the language setting drives. The fallback cache keys on the script group
/// of this tag, so switching language re-resolves the stacks.
fn interface_language() -> &'static str {
    bangumi_core::i18n::locale().tag()
}

/// Finds the families in use when the choices changed since: the first of
/// each theme list that the system has (a missing family would otherwise
/// fall back to a proportional default), or the family chosen where it is
/// installed and can show the interface (Argus `theme.rs:528-600`).
///
/// A family found missing stays so until the app restarts: the text system
/// keeps the fallback it resolved to. One installed since, never asked for
/// before, is found (the text system reads the fonts again for it).
pub fn resolve_families(cx: &App) {
    let choice = CHOICE.with(|choice| choice.borrow().clone());
    let sample = bangumi_view_logic::fonts::script_sample(bangumi_core::i18n::locale());
    if FAMILIES.with(|families| {
        families
            .borrow()
            .as_ref()
            .is_some_and(|families| families.choice == choice && families.sample == sample)
    }) {
        return;
    }
    let system = cx.text_system();
    // Resolved to itself and not to a fallback: the family is installed.
    let installed = |name: &str| {
        let id = system.resolve_font(&gpui_kit::font(name.to_string()));
        system
            .get_font_for_id(id)
            .is_some_and(|resolved| resolved.family.as_ref() == name)
    };
    let theme = THEME_FAMILIES.with(|families| {
        families
            .borrow_mut()
            .get_or_insert_with(|| {
                Kind::ALL.map(|kind| {
                    theme_list(kind.key())
                        .into_iter()
                        .find(|name| installed(name))
                        .map(SharedString::new_static)
                        .unwrap_or_else(|| {
                            if kind == Kind::Mono {
                                cx.theme().mono_font_family.clone()
                            } else {
                                cx.theme().font_family.clone()
                            }
                        })
                })
            })
            .clone()
    });
    let mut needs_fallback = false;
    let chosen = FontRole::ALL.map(|role| {
        let Some(name) = choice[role.index()].clone() else {
            return Chosen::Default;
        };
        if !installed(&name) {
            return Chosen::Missing(name);
        }
        match family_coverage(system, &name, sample) {
            Some((false, _)) => return Chosen::Unsuitable(name),
            Some((true, false)) if role == FontRole::Interface => needs_fallback = true,
            _ => {}
        }
        Chosen::Applied(name)
    });
    let kinds = Kind::ALL.map(|kind| match &chosen[kind.role().index()] {
        Chosen::Applied(name) => name.clone(),
        _ => theme[kind as usize].clone(),
    });
    let changed = FAMILIES.with(|families| {
        let mut families = families.borrow_mut();
        let changed = families.as_ref().is_none_or(|old| old.kinds != kinds);
        *families = Some(Families {
            choice,
            chosen,
            kinds,
            sample,
            needs_fallback,
        });
        changed
    });
    if changed {
        FALLBACKS.with(|cache| cache.borrow_mut().clear());
        FONT_EPOCH.set(FONT_EPOCH.get().wrapping_add(1));
    }
}

/// Basic Latin is required. Missing script glyphs still allow a mixed face.
fn family_coverage(
    system: &std::sync::Arc<gpui_kit::TextSystem>,
    name: &str,
    sample: &str,
) -> Option<(bool, bool)> {
    #[cfg(target_os = "windows")]
    {
        let _ = system;
        crate::system_fonts::family_coverage(name, sample)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let id = system.resolve_font(&gpui_kit::font(name.to_string()));
        let resolved = system.get_font_for_id(id)?;
        if resolved.family.as_ref() != name {
            return None;
        }
        let covers = |text: &str| {
            text.chars()
                .all(|ch| system.advance(id, gpui_kit::px(16.), ch).is_ok())
        };
        Some((
            covers(bangumi_view_logic::fonts::LATIN_SAMPLE),
            covers(sample),
        ))
    }
}
