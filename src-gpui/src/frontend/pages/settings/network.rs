//! Network settings for the API and remote assets.

use super::*;

impl View {
    /// Show the proxy URL only when the mode is "custom".
    pub(super) fn settings_network_cards(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<SectionCard> {
        let p = self.palette();
        let s = self.app.settings.clone();
        let proxy_select = crate::widgets::open_select(
            crate::actions::SelectKind::ProxyMode,
            &self.app,
            &p,
            window,
            cx,
        );
        // 网络代理：不使用 / 系统代理 / 自定义。
        let proxy_mode = s.proxy_mode.clone();
        let is_custom = proxy_mode == "custom";
        let proxy_input = match self.proxy_input.clone() {
            Some(input) => input,
            None => {
                let input =
                    cx.new(|cx| InputState::new(window, cx).default_value(s.proxy_url.clone()));
                self.subs.push(cx.subscribe(
                    &input,
                    |this, state, event: &gpui_kit::component::input::InputEvent, cx| {
                        if matches!(event, gpui_kit::component::input::InputEvent::Change) {
                            let text = state.read(cx).value().to_string();
                            let effects = reduce(&mut this.app, Action::ProxyUrl(text));
                            this.run_effects(effects, cx);
                        }
                    },
                ));
                self.proxy_input = Some(input.clone());
                input
            }
        };
        let proxy_row = self.setting_row(
            SET_PROXY_MODE,
            &theme::label("settings.network.proxyTitle"),
            &theme::label("settings.network.proxyDesc"),
            proxy_select,
        );

        // The example address remains a hint. Screen readers use the row title
        // even after the user has entered a value.
        let save_value = proxy_input.read(cx).value().to_string();
        let name = theme::label("settings.network.customProxy");
        let custom_row = self.setting_row(
            SET_CUSTOM_PROXY,
            &name,
            &theme::label("settings.network.customProxyDesc"),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().w(px(280.)).child(crate::widgets::labelled_text_field(
                    &proxy_input,
                    crate::widgets::input(&proxy_input),
                    "http://127.0.0.1:7890".into(),
                    name.clone().into(),
                    true,
                    window,
                    cx,
                )))
                .child(
                    flat_button(&p, theme::label("common.save"))
                        .dispatch_on(Action::ProxyUrl(save_value), cx),
                ),
        );
        vec![proxy_row, custom_row.folded("custom-proxy", is_custom)]
    }
}
