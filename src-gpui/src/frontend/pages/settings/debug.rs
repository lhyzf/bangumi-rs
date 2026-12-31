//! Debug controls use the shared settings row, like Argus diagnostics.

use super::*;

impl View {
    /// Hiding the status bar also hides its memory option, preserving the
    /// independently saved preference for the next time the bar is shown.
    pub(super) fn settings_debug_cards(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<SectionCard> {
        let p = self.palette();
        let s = self.app.prefs.clone();
        let mut cards = vec![self.setting_row(
            SET_STATUS_BAR,
            &theme::label("settings.debug.statusBar"),
            &theme::label("settings.debug.statusBarDesc"),
            switch_control(&p, s.show_status_bar, Action::ToggleStatusBar, window, cx),
        )];
        if s.show_status_bar {
            cards.push(self.setting_row(
                SET_MEMORY_USAGE,
                &theme::label("settings.debug.showMemory"),
                &theme::label("settings.debug.showMemoryDesc"),
                switch_control(&p, s.show_memory, Action::ToggleShowMemory, window, cx),
            ));
        }
        #[cfg(debug_assertions)]
        {
            // Argus pages/settings/shortcuts.rs: shortcut_keys.
            let key = div()
                .min_w(px(24.))
                .h(px(25.))
                .px(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_b_2()
                .border_color(p.stroke_strong)
                .rounded(px(5.))
                .bg(p.face)
                .text_size(theme::caption())
                .text_color(p.ink)
                .child("F12");
            cards.push(self.setting_row_in(
                SET_NETWORK_DEBUG,
                &theme::label("network.title"),
                &theme::label("network.description"),
                vec![
                        key.into_any_element(),
                        ghost_button(&p, theme::label("network.open"))
                            .dispatch_on(Action::OpenNetworkDebug, cx)
                            .into_any_element(),
                    ],
            ));
        }
        cards
    }
}
