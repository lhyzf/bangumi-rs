//! The font family choice: the 界面字体 / 等宽字体 rows of 语言与外观 and
//! the dialog that picks a family (Argus `pages/settings/fonts.rs`, copied
//! form: the installed families, searched, beside a sample of the one picked
//! and what to expect of it).
//!
//! The list names each family in its own face; only the picked one is drawn
//! in its face, so scrolling past hundreds of families loads none of them
//! (Argus's note on the module).
//!
//! Windows reads the installed families with DirectWrite as Argus does
//! (`system_fonts.rs`): `name` is the English family name a choice saves,
//! `shown` the interface language's name, and unusable families (symbol
//! fonts, or fonts without basic Latin letters and digits) are left out.
//! Other platforms keep the shared text system's list; it reports one name
//! per family, so `shown` is that name there. `covers` and usability are
//! probed on every platform — the family itself, not its fallback, must
//! have the interface language's sample and the basic Latin sample. The
//! remaining deviation is that enumeration runs inline when the dialog
//! opens (Argus reads it off-thread) and the list is cached until the
//! language changes; `monospaced` is measured through the text system
//! outside Windows instead of DirectWrite's declaration plus glyph
//! advances.

use super::*;
use crate::state::FontChoice;
use crate::theme::Chosen;
use bangumi_view_logic::fonts::{self, Family, FontRole};
use gpui_kit::ScrollStrategy;
use std::rc::Rc;

/// The list's rows, as high as a drop-down list's (Argus `fonts.rs:20-27`).
const ROW: f32 = 32.;
const LIST_WIDTH: f32 = 248.;
const LIST_HEIGHT: f32 = 320.;
const MIN_LIST_HEIGHT: f32 = 160.;
/// What the dialog chrome takes of the window's height: title, search,
/// footer and margins (Argus `DIALOG_CHROME`).
const DIALOG_CHROME: f32 = 300.;
const DIALOG_WIDTH: f32 = 640.;
const DIALOG_MARGIN: f32 = 16.;
const MIN_PREVIEW_WIDTH: f32 = 200.;
/// The custom scrollbar's track (Argus keeps 10 px for it).
const SCROLLBAR_WIDTH: f32 = 10.;

/// A row of the list: a family, or none for the theme's (Argus `FontRow`).
struct FontRow {
    name: Option<String>,
    shown: String,
}

impl View {
    /// The card of `role`'s family in 语言与外观 (Argus `font_card`): the
    /// family in use, on a button that opens the dialog, and 恢复默认.
    pub(super) fn font_family_row(
        &mut self,
        role: FontRole,
        cx: &mut Context<Self>,
    ) -> SectionCard {
        let p = self.palette();
        let (key, title, desc) = match role {
            FontRole::Interface => (
                "settings.appearance.familyTitle",
                "settings.appearance.familyTitle",
                "settings.appearance.familyDesc",
            ),
            FontRole::Mono => (
                "settings.appearance.monoTitle",
                "settings.appearance.monoTitle",
                "settings.appearance.monoDesc",
            ),
        };
        let title = theme::label(title);
        let desc = theme::label(desc);
        let chosen = theme::chosen_font(role);
        let (shown, face, error) = self.family_value(role);
        // The family in use, in its own face, like a drop-down's choice
        // (Argus `font_card`'s `choose` button).
        let choose = flat_button(&p, "")
            .named(&format!("{title}: {shown}"))
            .build_with(crate::widgets::unique_id(format!("font-choose-{key}")), cx)
            .pl(px(11.))
            .pr(px(10.))
            .gap(px(10.))
            .child(
                div()
                    .min_w_0()
                    .max_w(px(240.))
                    .line_height(relative(1.5))
                    .truncate()
                    .font_family(face)
                    .child(shown),
            )
            .child(gpui_kit::component::Icon::new(SUBMENU_ARROW).size(px(12.)))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.dispatch(Action::ChooseFont(role), cx);
            }));
        let reset = flat_button(&p, theme::label("common.restoreDefault"))
            // A family saved but missing can be let go of too (Argus
            // `font_card`'s reset button).
            .inert(chosen == Chosen::Default)
            .dispatch_on(Action::FontReset(role), cx);
        let card = self.setting_row_in(
            match role {
                FontRole::Interface => SET_FONT_FAMILY,
                FontRole::Mono => SET_MONO_FONT,
            },
            &title,
            error.as_deref().unwrap_or(&desc),
            vec![choose.into_any_element(), reset.into_any_element()],
        );
        if error.is_some() {
            card.with_terms([desc])
        } else {
            card
        }
    }

    /// The family in use for `role` in words and its face, plus what is wrong
    /// with the one chosen, if anything (Argus `described_family`
    /// `appearance.rs:125-140` + `font_card`'s error line).
    fn family_value(&self, role: FontRole) -> (String, SharedString, Option<String>) {
        let default = theme::theme_font(role);
        match theme::chosen_font(role) {
            Chosen::Default => (
                bangumi_core::tr!("settings.appearance.fontDefault", name = default.clone()),
                default,
                None,
            ),
            Chosen::Applied(name) => {
                let hint = (role == FontRole::Interface && theme::interface_uses_fallback())
                    .then(|| theme::label("settings.fonts.lacksScript"));
                (name.to_string(), name, hint)
            }
            Chosen::Missing(name) => (
                bangumi_core::tr!("settings.appearance.fontDefault", name = default.clone()),
                default,
                Some(bangumi_core::tr!(
                    "settings.appearance.fontMissing",
                    name = name
                )),
            ),
            Chosen::Unsuitable(name) => (
                bangumi_core::tr!("settings.appearance.fontDefault", name = default.clone()),
                default,
                Some(bangumi_core::tr!(
                    "settings.appearance.fontUnsuitable",
                    name = name
                )),
            ),
        }
    }

    /// Reads the installed families into the catalog when the dialog is open
    /// and the list is stale (Argus `read_fonts`; see the module doc for the
    /// inline read). The monospaced flag is measured: narrow and wide Latin
    /// letters alike means the family pairs them or fixes their width.
    pub(in crate::frontend) fn sync_fonts(&mut self, cx: &gpui_kit::App) {
        let ModalKind::Fonts(_) = &self.app.modal else {
            return;
        };
        let locale = bangumi_core::i18n::locale();
        let tag = locale.tag().to_string();
        if self.app.fonts.read_in == tag && !self.app.fonts.families.is_empty() {
            return;
        }
        let mut families = enumerate_families(cx, locale);
        // The list orders as the interface language collates (Argus
        // `fonts.rs:394` sorts with `collation::compare` — pinyin under
        // zh-CN on Windows, case-insensitive name order elsewhere), not by
        // raw byte order.
        fonts::sort(&mut families, bangumi_view_logic::collation::compare);
        self.app.fonts = crate::state::FontsCatalog {
            read_in: tag,
            families: Rc::new(families),
        };
    }

    /// The list the dialog shows: the default family first while nothing is
    /// searched for, then the families offered for the role (Argus
    /// `font_rows`).
    fn font_rows(&self) -> Option<Rc<Vec<FontRow>>> {
        let ModalKind::Fonts(choice) = &self.app.modal else {
            return None;
        };
        let locale = bangumi_core::i18n::locale().tag().to_string();
        if self.app.fonts.read_in != locale {
            return None;
        }
        let current = saved_family(&self.app.settings, choice.role);
        let mut rows = Vec::new();
        if choice.query.trim().is_empty() {
            rows.push(FontRow {
                name: None,
                shown: bangumi_core::tr!(
                    "settings.appearance.fontDefault",
                    name = theme::theme_font(choice.role)
                ),
            });
        }
        rows.extend(
            fonts::offered(
                &self.app.fonts.families,
                choice.role,
                current.as_deref(),
                &choice.query,
            )
            .into_iter()
            .map(|family| FontRow {
                name: Some(family.name.clone()),
                shown: family.shown.clone(),
            }),
        );
        Some(Rc::new(rows))
    }

    /// The pick follows the query: a search that hides the pick moves it to
    /// the first match (Argus `follow_font_query`; the rule itself is
    /// `fonts::followed_pick`).
    pub(in crate::frontend) fn follow_font_query(&mut self, cx: &mut Context<Self>) {
        let picked = match &self.app.modal {
            ModalKind::Fonts(choice) => choice.picked.clone(),
            _ => return,
        };
        let Some(rows) = self.font_rows() else {
            return;
        };
        let names: Vec<Option<String>> = rows
            .iter()
            .map(|row| row.name.as_ref().map(|name| name.to_string()))
            .collect();
        if let Some(next) = fonts::followed_pick(&names, picked.as_deref()) {
            self.dispatch(Action::FontPick(next), cx);
        }
    }

    /// The dialog for the open font choice (Argus `font_dialog`): search,
    /// the family list beside the sample of the pick, and the footer.
    pub(in crate::frontend) fn font_dialog(
        &mut self,
        choice: &FontChoice,
        dialog: Dialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let p = self.palette();
        let rows = self.font_rows();
        if rows.is_none() {
            self.sync_fonts(cx);
        }
        let list_height = (f32::from(window.viewport_size().height) - DIALOG_CHROME)
            .clamp(MIN_LIST_HEIGHT, LIST_HEIGHT);
        let width =
            (f32::from(window.viewport_size().width) - 2. * DIALOG_MARGIN).min(DIALOG_WIDTH);
        let stacked = width - 48. < LIST_WIDTH + 16. + MIN_PREVIEW_WIDTH;
        let mono_note = (choice.role == FontRole::Mono).then(|| {
            div()
                .text_color(p.muted)
                .text_size(theme::body())
                .child(theme::label("settings.fonts.monoDesc"))
        });
        let search = crate::widgets::text_field(
            &self.font_search_input,
            crate::widgets::input(&self.font_search_input),
            theme::label("settings.fonts.search"),
            true,
            window,
            cx,
        );
        let list = match rows.clone() {
            None => font_list_note(theme::label("settings.fonts.loading")).into_any_element(),
            Some(rows) if rows.is_empty() => {
                font_list_note(theme::label("settings.fonts.noMatch")).into_any_element()
            }
            Some(rows) => self.font_list(rows, choice.picked.clone(), cx),
        };
        let preview = self.font_sample(choice, stacked, window, cx);
        let body = div()
            .px(px(24.))
            .pt(px(22.))
            .pb(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            // The search box keeps the focus: the arrow keys move the pick
            // through the list from there (Argus `font_dialog`).
            .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let delta = match event.keystroke.key.as_str() {
                    "up" => -1,
                    "down" => 1,
                    "pageup" => -8,
                    "pagedown" => 8,
                    _ => return,
                };
                if this.step_font(delta, cx) {
                    cx.stop_propagation();
                }
            }))
            .children(mono_note)
            .child(search)
            .child(
                div()
                    .flex()
                    .when(stacked, |d| d.flex_col())
                    .gap(px(16.))
                    .when(!stacked, |d| d.h(px(list_height)))
                    .child(
                        div()
                            .when(stacked, |d| d.h(px(list_height)))
                            .when(!stacked, |d| d.w(px(LIST_WIDTH)).flex_shrink_0().h_full())
                            .border_1()
                            .border_color(p.stroke)
                            .rounded(px(6.))
                            .bg(p.layer)
                            .overflow_hidden()
                            .child(list),
                    )
                    .child(preview),
            );
        let footer = dialog_footer()
            .child(
                pink_button(&p, theme::label("settings.fonts.apply"))
                    .dispatch_on(Action::FontApply, cx)
                    .min_w(px(96.)),
            )
            .child(
                flat_button(&p, theme::label("common.cancel"))
                    .dispatch_on(Action::CloseModal, cx)
                    .min_w(px(96.)),
            );
        let title = match choice.role {
            FontRole::Interface => theme::label("settings.appearance.familyTitle"),
            FontRole::Mono => theme::label("settings.appearance.monoTitle"),
        };
        self.dialog_panel(dialog, title, width, body, footer)
    }

    /// The families, as many rows as show at a time: a click picks one, a
    /// double click applies it (Argus `font_list`).
    fn font_list(
        &self,
        rows: Rc<Vec<FontRow>>,
        picked: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let owner = cx.entity().downgrade();
        let scroll = self.font_list_scroll.clone();
        let base = scroll.0.borrow().base_handle.clone();
        let count = rows.len();
        let list = gpui_kit::uniform_list(
            crate::widgets::unique_id("font-families"),
            count,
            move |visible: std::ops::Range<usize>, _: &mut Window, _: &mut gpui_kit::App| {
                visible
                    .filter_map(|index| {
                        let row = rows.get(index)?;
                        let selected = row.name == picked;
                        let name = row.name.clone();
                        let shown = row.shown.clone();
                        let owner = owner.clone();
                        Some(
                            div()
                                .id(crate::widgets::unique_id(format!("font-family-{index}")))
                                .relative()
                                .w_full()
                                .h(px(ROW))
                                .px(px(12.))
                                .flex()
                                .items_center()
                                .rounded(px(4.))
                                .text_size(theme::body())
                                .text_color(p.ink)
                                .when(selected, |d| {
                                    d.bg(p.accent.opacity(crate::widgets::SELECTED_TINT))
                                        .child(crate::widgets::selection_mark(p.accent))
                                })
                                .when(!selected, |d| d.hover(move |s| s.bg(p.hover)))
                                .active(move |s| s.bg(p.press))
                                .child(div().min_w_0().truncate().child(shown))
                                .on_click(move |event: &gpui_kit::ClickEvent, _, cx| {
                                    let name = name.clone();
                                    let _ = owner.update(cx, |this, cx| {
                                        // Dispatch applies the theme so double-clicking a family
                                        // also refreshes the chosen font in the settings row.
                                        this.dispatch(Action::FontPick(name), cx);
                                        if event.click_count() >= 2 {
                                            this.dispatch(Action::FontApply, cx);
                                        }
                                    });
                                }),
                        )
                    })
                    .collect::<Vec<_>>()
            },
        )
        .size_full()
        .py(px(4.))
        .pl(px(4.))
        .pr(px(SCROLLBAR_WIDTH))
        .track_scroll(&scroll);
        div()
            .id(crate::widgets::unique_id("font-family-list"))
            .relative()
            .size_full()
            .child(list)
            .child(crate::widgets::scrollbar(
                &crate::widgets::unique_id("font-family-scrollbar"),
                &base,
                &p,
                cx,
            ))
            .into_any_element()
    }

    /// The picked family's sample in its face at the interface's sizes, and
    /// what to expect of it (Argus `font_sample`); beside the list as high as
    /// it, or under it (`stacked`) as high as its content.
    fn font_sample(
        &self,
        choice: &FontChoice,
        stacked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let listed = choice
            .picked
            .as_deref()
            .and_then(|picked| fonts::listed(&self.app.fonts.families, picked).cloned());
        let default = theme::theme_font(choice.role);
        let (face, shown): (SharedString, String) = match (&listed, choice.picked.as_deref()) {
            (Some(family), _) => (family.name.clone().into(), family.shown.clone()),
            // A saved family that is not installed shows in the default face,
            // as the interface does (Argus `font_sample`).
            (None, Some(name)) => (default.clone(), name.to_owned()),
            (None, None) => (default.clone(), default.to_string()),
        };
        let mut notes = Vec::new();
        if listed.as_ref().is_some_and(|family| !family.covers) {
            notes.push(theme::label("settings.fonts.lacksScript"));
        }
        match choice.role {
            FontRole::Interface => {
                if !tabular_digits(&face, window, cx) {
                    notes.push(theme::label("settings.fonts.proportionalDigits"));
                }
            }
            FontRole::Mono => {
                if listed.as_ref().is_some_and(|family| !family.monospaced) {
                    notes.push(theme::label("settings.fonts.notMonospaced"));
                }
            }
        }
        let lines: Vec<AnyElement> = match choice.role {
            FontRole::Interface => vec![
                div()
                    .text_size(theme::subtitle())
                    .font_weight(theme::LABEL_WEIGHT)
                    .child(theme::label("settings.fonts.sampleTitle"))
                    .into_any_element(),
                div()
                    .text_size(theme::body())
                    .child(theme::label("settings.fonts.sample"))
                    .into_any_element(),
                div()
                    .text_size(theme::body())
                    .text_color(p.muted)
                    .child(format!(
                        "0123456789 · 4.7% · {}",
                        bangumi_view_logic::format::file_size(1_610_612_736)
                    ))
                    .into_any_element(),
            ],
            // Language-neutral samples: a command line and a connection,
            // between documentation addresses (Argus `font_sample`).
            FontRole::Mono => vec![
                div()
                    .text_size(theme::caption())
                    .child(r"C:\Windows\System32\svchost.exe -k netsvcs -p")
                    .into_any_element(),
                div()
                    .text_size(theme::caption())
                    .child("192.0.2.10:443 → 198.51.100.7:51820")
                    .into_any_element(),
                div()
                    .text_size(theme::caption())
                    .text_color(p.muted)
                    .child("0O 1lI| {}[]() 0123456789")
                    .into_any_element(),
            ],
        };
        // Scrolled as one block where the window is short (Argus).
        let content = div()
            .flex_shrink_0()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .font_family(face.clone())
                    .text_size(theme::title())
                    .font_weight(theme::LABEL_WEIGHT)
                    .text_color(p.ink)
                    .truncate()
                    .child(shown),
            )
            .child(
                div()
                    .font_family(face)
                    .text_color(p.ink)
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .children(lines),
            )
            .children(notes.into_iter().map(|note| {
                div()
                    .flex()
                    .gap(px(6.))
                    .text_size(theme::caption())
                    .text_color(p.muted)
                    .child(
                        div()
                            .flex_shrink_0()
                            .h(theme::caption() * 1.4)
                            .flex()
                            .items_center()
                            .child(gpui_kit::component::Icon::new(TOAST_WARN).size(px(12.))),
                    )
                    .child(div().flex_1().min_w_0().child(note))
            }));
        div()
            .id(crate::widgets::unique_id("font-preview"))
            .when(!stacked, |d| d.flex_1().h_full())
            .min_w_0()
            .overflow_y_scroll()
            .border_1()
            .border_color(p.stroke)
            .rounded(px(6.))
            .bg(p.layer)
            .child(content)
            .into_any_element()
    }

    /// Moves the pick `delta` rows up or down the list, keeping it in view
    /// (Argus `step_font`).
    fn step_font(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let picked = match &self.app.modal {
            ModalKind::Fonts(choice) => choice.picked.clone(),
            _ => return false,
        };
        let Some(rows) = self.font_rows() else {
            return false;
        };
        if rows.is_empty() {
            return false;
        }
        let at = rows.iter().position(|row| row.name == picked);
        let next = match at {
            Some(at) => (at as isize + delta).clamp(0, rows.len() as isize - 1) as usize,
            None => 0,
        };
        let name = rows[next].name.clone();
        self.font_list_scroll
            .scroll_to_item(next, ScrollStrategy::Nearest);
        let effects = reduce(&mut self.app, Action::FontPick(name));
        self.run_effects(effects, cx);
        true
    }
}

/// A line in place of the list: reading, or nothing found (Argus
/// `font_list_note`).
fn font_list_note(text: String) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .px(px(12.))
        .text_size(theme::body())
        .text_color(theme::palette().muted)
        .child(text)
}

/// The family saved for `role`; a value that names no family (written by
/// hand or by another version) is the theme's (Argus
/// `appearance::saved_family`).
fn saved_family(settings: &bangumi_view_logic::prefs::Settings, role: FontRole) -> Option<String> {
    let slot = match role {
        FontRole::Interface => &settings.font_family,
        FontRole::Mono => &settings.mono_font_family,
    };
    fonts::saved(slot)
}

/// Whether the digits of `family`, with the tabular figures the interface
/// asks for, all have one width: changing readings then keep their place
/// (Argus `fonts.rs` `tabular_digits`).
fn tabular_digits(family: &SharedString, window: &Window, cx: &gpui_kit::App) -> bool {
    let size = theme::body();
    let width = |digit: char| {
        let text: String = std::iter::repeat_n(digit, 8).collect();
        let mut run = theme::text_run(&text, gpui_kit::FontWeight::NORMAL, cx);
        run.font.family = family.clone();
        window
            .text_system()
            .layout_line(&text, size, &[run], None)
            .width
            .as_f32()
    };
    let first = width('0');
    "123456789"
        .chars()
        .all(|digit| (width(digit) - first).abs() < 0.05)
}

/// Whether `name`'s narrow and wide Latin letters measure alike: fixed-pitch
/// families and the ones pairing Latin with double-width CJK characters
/// (Argus's `Family::monospaced` reading, measured instead of declared).
#[cfg(not(target_os = "windows"))]
fn monospaced_like(system: &std::sync::Arc<gpui_kit::TextSystem>, name: &str) -> bool {
    let id = system.resolve_font(&gpui_kit::font(name.to_string()));
    let size = gpui_kit::px(16.);
    let width = |ch: char| system.layout_width(id, size, ch).as_f32();
    let narrow = width('i');
    narrow > 0. && (width('W') - narrow).abs() <= narrow * 0.02
}

/// The installed families the font picker lists, as Argus lists them: a
/// family without the basic Latin letters and digits is left out
/// (`fonts::LATIN_SAMPLE`, Argus `system_fonts::usable`: symbol and icon
/// fonts cannot show the interface), and `covers` asks whether the family
/// itself has the interface language's sample — not its fallback.
///
/// Windows reads the list with DirectWrite like Argus (`system_fonts.rs`:
/// English name and the interface language's shown name); elsewhere the
/// shared text system's names are used for both (see the module doc).
fn enumerate_families(cx: &gpui_kit::App, locale: bangumi_core::i18n::Locale) -> Vec<Family> {
    #[cfg(target_os = "windows")]
    {
        let _ = cx;
        crate::system_fonts::installed_families(locale)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let system = cx.text_system();
        let script = fonts::script_sample(locale);
        system
            .all_font_names()
            .into_iter()
            .filter_map(|name| {
                let id = system.resolve_font(&gpui_kit::font(name.clone()));
                // `resolve_font` falls back to the theme stack for a family
                // the system does not know; that font must not answer the
                // coverage probe for this name.
                system
                    .get_font_for_id(id)
                    .filter(|resolved| resolved.family.as_ref() == name.as_str())
                    .map(|_| ())?;
                let has_all = |sample: &str| {
                    sample
                        .chars()
                        .all(|ch| system.advance(id, gpui_kit::px(16.), ch).is_ok())
                };
                if !has_all(fonts::LATIN_SAMPLE) {
                    return None;
                }
                Some(Family {
                    shown: name.clone(),
                    monospaced: monospaced_like(system, &name),
                    name,
                    covers: has_all(script),
                })
            })
            .collect()
    }
}
