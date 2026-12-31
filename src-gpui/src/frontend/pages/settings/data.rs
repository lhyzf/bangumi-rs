//! Air-site settings and dataset updates. Automatic download includes
//! the periodic check and controls visibility of the interval setting.

use super::*;

impl View {
    /// The "bangumi-data 数据" section's cards: the master switch, its
    /// sub-settings, the auto-download row and the sites row.
    pub(super) fn settings_data_cards(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<SectionCard> {
        let p = self.palette();
        let s = self.app.settings.clone();
        let open = s.use_bangumi_data;
        // The master switch always stays visible; its sub-settings fold away
        // while it is off.
        let mut cards = vec![self.setting_row(
            SET_USE_BANGUMI_DATA,
            &theme::label("settings.data.useData"),
            &theme::label("settings.data.useDataDesc"),
            switch_control(&p, open, Action::ToggleUseBangumiData, window, cx),
        )];
        let data_children: [(IconName, String, String, bool, Action, &str); 3] = [
            (
                SET_AIR_SITES,
                theme::label("settings.data.airSites"),
                theme::label("settings.data.airSitesDesc"),
                s.use_bangumi_data_air_sites,
                Action::ToggleAirSites,
                "data-air-sites",
            ),
            (
                SET_BILI_APP,
                theme::label("settings.data.biliApp"),
                theme::label("settings.data.biliAppDesc"),
                s.use_bili_app,
                Action::ToggleBiliApp,
                "data-bili-app",
            ),
            (
                SET_AIR_TIME,
                theme::label("settings.data.airTime"),
                theme::label("settings.data.airTimeDesc"),
                s.use_bangumi_data_air_time,
                Action::ToggleAirTime,
                "data-air-time",
            ),
        ];
        for (icon, title, desc, on, action, key) in data_children {
            let control = switch_control(&p, on, action, window, cx);
            let card = self
                .setting_row(icon, &title, &desc, control)
                .folded(key, open);
            cards.push(card);
        }

        // The dataset version and last update date come from config.json. Refresh both
        // after each job and index both labels for settings search.
        let version = self.app.data_version.display();
        let date = self.app.data_version.date_display();
        let needs_download_hint = self.app.data_version.needs_download_hint();
        let value_line = div()
            .mt(px(2.))
            .flex()
            .items_baseline()
            .gap(px(10.))
            .child(
                div()
                    .text_size(theme::caption())
                    .text_color(p.muted)
                    .child(version.clone()),
            )
            .child(
                div()
                    .text_size(theme::caption())
                    .text_color(p.faint)
                    .child(date),
            );
        let mut lines = vec![value_line];
        if needs_download_hint {
            // Show the dataset source until a download sets data_version.has_data.
            lines.push(
                div()
                    .mt(px(4.))
                    .text_size(theme::caption())
                    .text_color(p.muted)
                    .child(theme::label("settings.data.versionNoneHint")),
            );
        }
        cards.push(
            SectionCard::new(
                self.setting_card_lines(
                    SET_DATA_VERSION,
                    &theme::label("settings.data.version"),
                    lines,
                    vec![],
                )
                .into_any_element(),
                [
                    theme::label("settings.data.version"),
                    theme::label("settings.data.updated"),
                    version,
                ],
            )
            .folded("data-version", open),
        );

        // Automatic checks and downloads share one switch.
        cards.push(
            self.setting_row_in(
                SET_DATA_AUTO_UPDATE,
                &theme::label("settings.data.autoDownload"),
                &theme::label("settings.data.autoDownloadDesc"),
                vec![
                    ghost_button(&p, theme::label("settings.data.checkUpdate"))
                        .dispatch_on(Action::UpdateBangumiData(false), cx)
                        .into_any_element(),
                    ghost_button(&p, theme::label("settings.data.forceUpdate"))
                        .dispatch_on(Action::UpdateBangumiData(true), cx)
                        .into_any_element(),
                    switch_control(
                        &p,
                        s.bangumi_data_auto_update,
                        Action::ToggleDataAutoUpdate,
                        window,
                        cx,
                    ),
                ],
            )
            .folded("data-auto-update", open)
            .with_terms([
                theme::label("settings.data.checkUpdate"),
                theme::label("settings.data.forceUpdate"),
            ]),
        );

        // The download interval commits on Enter or blur. Arrow keys and the
        // stepper apply immediately (Argus `settings/language.rs`).
        let input = self.number_box_input(
            self.interval_input.clone(),
            &s.bangumi_data_check_interval.to_string(),
            Action::DataInterval,
            DATA_INTERVAL_DEFAULT,
            DATA_INTERVAL_MIN..=DATA_INTERVAL_MAX,
            window,
            cx,
        );
        self.interval_input = Some(input.clone());
        let interval_box = self.number_box(
            "data-interval",
            &input,
            s.bangumi_data_check_interval,
            &theme::label("settings.data.days"),
            &theme::label("settings.data.interval"),
            DATA_INTERVAL_DEFAULT,
            DATA_INTERVAL_MIN..=DATA_INTERVAL_MAX,
            Action::DataInterval,
            None,
            window,
            cx,
        );
        cards.push(
            self.setting_row_in(
                SET_DATA_INTERVAL,
                &theme::label("settings.data.interval"),
                &theme::label("settings.data.intervalDesc"),
                interval_box,
            )
            .folded("data-interval", open)
            .folded("data-auto-update", s.bangumi_data_auto_update),
        );

        cards.push(
            self.setting_row(
                SET_DATA_SITES,
                &theme::label("settings.data.sitesTitle"),
                &theme::label("settings.data.sitesDesc"),
                ghost_button(&p, theme::label("settings.data.openSites"))
                    .dispatch_on(Action::SitesOpen, cx),
            )
            .folded("data-sites", open)
            .with_terms([theme::label("settings.data.openSites")]),
        );
        cards
    }
}
