//! Follow Argus settings/language.rs for language, navigation, scale and fonts. See
//! debug.rs for the status bar.

use super::*;
use bangumi_view_logic::fonts::FontRole;
use bangumi_view_logic::prefs::{UI_SCALE_DEFAULT, UI_SCALE_MAX, UI_SCALE_MIN};

impl View {
    /// The "语言与外观" section: the language choice, theme, nav position,
    /// the two appearance scales and the font families.
    pub(super) fn settings_appearance_cards(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<SectionCard> {
        let p = self.palette();
        let s = self.app.settings.clone();
        let nav_side = self.app.prefs.nav_on_side();

        // 界面语言 (Argus `language_select`, `language.rs:12-50`): the
        // drop-down names every option in its own language (原生名规矩,
        // i18n.md:37) and the choice applies at once.
        let language = crate::widgets::open_select(
            crate::actions::SelectKind::Language,
            &self.app,
            &p,
            window,
            cx,
        );

        // Argus `Desktop::segments` preserves per-item clicks. Kit's
        // `ToggleGroup` replaces item handlers with its group callback.
        let theme_pick = choice_segments(
            "theme-pick",
            &[
                ChoiceSegment {
                    label: theme::label("common.languageSystem"),
                    icon: None,
                    action: Action::ThemeMode("system"),
                    selected: s.theme_mode != "light" && s.theme_mode != "dark",
                },
                ChoiceSegment {
                    label: theme::label("settings.appearance.theme.light"),
                    icon: None,
                    action: Action::ThemeMode("light"),
                    selected: s.theme_mode == "light",
                },
                ChoiceSegment {
                    label: theme::label("settings.appearance.theme.dark"),
                    icon: None,
                    action: Action::ThemeMode("dark"),
                    selected: s.theme_mode == "dark",
                },
            ],
            window,
            cx,
        );
        let nav_pick = choice_segments(
            "nav-pick",
            &[
                ChoiceSegment {
                    label: theme::label("settings.appearance.navSide"),
                    icon: Some(SET_NAV_SIDE),
                    action: Action::SetNavSide,
                    selected: nav_side,
                },
                ChoiceSegment {
                    label: theme::label("settings.appearance.navTop"),
                    icon: Some(SET_NAV_TOP),
                    action: Action::SetNavTop,
                    selected: !nav_side,
                },
            ],
            window,
            cx,
        );

        // Preserve cover width while switching between square and portrait aspect ratios.
        let portrait = self.app.prefs.cover_shape_portrait();
        let cover_pick = choice_segments(
            "cover-shape",
            &[
                ChoiceSegment {
                    label: theme::label("settings.appearance.coverSquare"),
                    icon: Some(SET_COVER_SQUARE),
                    action: Action::CoverShape("square"),
                    selected: !portrait,
                },
                ChoiceSegment {
                    label: theme::label("settings.appearance.coverPortrait"),
                    icon: Some(SET_COVER_PORTRAIT),
                    action: Action::CoverShape("portrait"),
                    selected: portrait,
                },
            ],
            window,
            cx,
        );

        // Scale affects the entire interface, independently of font size.
        let scale_input = self.number_box_input(
            self.ui_scale_input.clone(),
            &s.ui_scale.to_string(),
            Action::SetUiScale,
            UI_SCALE_DEFAULT,
            UI_SCALE_MIN..=UI_SCALE_MAX,
            window,
            cx,
        );
        self.ui_scale_input = Some(scale_input.clone());
        let scale_box = self.number_box(
            "ui-scale",
            &scale_input,
            s.ui_scale,
            "%",
            &theme::label("settings.appearance.scaleTitle"),
            UI_SCALE_DEFAULT,
            UI_SCALE_MIN..=UI_SCALE_MAX,
            Action::SetUiScale,
            Some(&theme::label("common.restoreDefault")),
            window,
            cx,
        );

        let input = self.number_box_input(
            self.font_size_input.clone(),
            &s.font_size.to_string(),
            Action::SetFontSize,
            FONT_SIZE_DEFAULT,
            FONT_SIZE_MIN..=FONT_SIZE_MAX,
            window,
            cx,
        );
        self.font_size_input = Some(input.clone());
        let font_box = self.number_box(
            "font-size",
            &input,
            s.font_size,
            "px",
            &theme::label("settings.appearance.fontSize"),
            FONT_SIZE_DEFAULT,
            FONT_SIZE_MIN..=FONT_SIZE_MAX,
            Action::SetFontSize,
            Some(&theme::label("common.restoreDefault")),
            window,
            cx,
        );

        let family = self.font_family_row(FontRole::Interface, cx);
        let mono = self.font_family_row(FontRole::Mono, cx);

        vec![
            self.setting_row(
                SET_LANGUAGE,
                &theme::label("settings.language.title"),
                "",
                language,
            )
            .with_terms([
                theme::label("common.languageSystem"),
                theme::label("common.languageName.zhCN"),
                theme::label("common.languageName.enUS"),
            ]),
            // A choice's labels join the card's terms, so the search finds
            // "深色" on the theme row (Argus `settings/mod.rs` theme card).
            self.setting_row(
                SET_THEME,
                &theme::label("settings.appearance.theme.label"),
                "",
                theme_pick,
            )
            .with_terms([
                theme::label("common.languageSystem"),
                theme::label("settings.appearance.theme.light"),
                theme::label("settings.appearance.theme.dark"),
            ]),
            self.setting_row(
                SET_NAV_SIDE,
                &theme::label("shell.nav.positionMenu"),
                &theme::label("settings.appearance.navDesc"),
                nav_pick,
            )
            .with_terms([
                theme::label("settings.appearance.navSide"),
                theme::label("settings.appearance.navTop"),
            ]),
            self.setting_row(
                SET_COVER_SHAPE,
                &theme::label("settings.appearance.coverShape"),
                &theme::label("settings.appearance.coverShapeDesc"),
                cover_pick,
            )
            .with_terms([
                theme::label("settings.appearance.coverSquare"),
                theme::label("settings.appearance.coverPortrait"),
            ]),
            self.setting_row_in(
                SET_UI_SCALE,
                &theme::label("settings.appearance.scaleTitle"),
                &theme::label("settings.appearance.scaleDesc"),
                scale_box,
            ),
            self.setting_row_in(
                SET_FONT_SIZE,
                &theme::label("settings.appearance.fontSize"),
                &theme::label("settings.appearance.fontSizeDesc"),
                font_box,
            ),
            family,
            mono,
        ]
    }
}
