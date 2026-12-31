//! Argus `layout.rs::statusbar`: version badge, optional figures
//! and a trailing action. Only debug builds have the network inspector.

use super::*;
use bangumi_view_logic::nav_layout;

impl View {
    /// The Status zone (Argus `layout.rs:1701-1853`): pt 6 / pb 8 / px 16,
    /// 20 px gaps, `font(12)`, faint colour, 20 px badges with a −2 px
    /// margin against the bar's padding.
    pub(in crate::frontend) fn status_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let cache = self.app.service.read(|s| s.cache_file_len());
        let narrow = self.statusbar_narrow(window, cx);
        let figures =
            |p: &Palette| {
                // The value column reserves the widest reading in its 8-form
                // (Argus `tables/widths.rs:310-315`): the group's digits are
                // tabular, so one measurement keeps every value's place.
                let reserve = theme::figures_width("8888.88MB", theme::caption(), window, cx);
                let figure = |index: usize, name: &str, value: String| {
                    div()
                        .flex()
                        .gap(px(4.))
                        .when(index > 0, |d| d.pl(px(20.)))
                        .whitespace_nowrap()
                        .child(name.to_string())
                        .child(div().text_color(p.muted).min_w(reserve).child(value))
                };
                div()
                    .flex()
                    .flex_wrap()
                    .flex_1()
                    .min_w(px(0.))
                    // One line (`1lh`): figures that do not fit drop out whole
                    // (Argus `layout.rs:1713-1725`).
                    .h(px(17.)
                        + theme::text_growth(bangumi_view_logic::layout::TextSize::Caption, 1.4))
                    .overflow_hidden()
                    .child(div().w(px(0.)).h_full())
                    .child(figure(
                        0,
                        &theme::label("shell.statusbar.cache"),
                        bangumi_view_logic::format::file_size(cache),
                    ))
                    // The memory toggle leaves the cache figure visible.
                    .when(self.app.prefs.show_memory, |row| {
                        row.child(figure(
                            1,
                            &theme::label("shell.statusbar.memory"),
                            bangumi_view_logic::format::file_size(self.memory.max(1)),
                        ))
                    })
            };
        let bar = div()
            .flex()
            .items_center()
            .w_full()
            .flex_shrink_0()
            .pt(px(6.))
            .pb(px(8.))
            .px(px(if narrow { 8. } else { 16. }))
            .gap(px(if narrow { 4. } else { 20. }))
            .text_size(theme::caption())
            .text_color(p.faint)
            .whitespace_nowrap()
            .child(self.version_badge(&p))
            // The figures make way first: none come back into the room the
            // narrow bar leaves (Argus `layout.rs:1786-1795`).
            .child(if narrow {
                div().flex_1().into_any_element()
            } else {
                figures(&p).into_any_element()
            });
        #[cfg(debug_assertions)]
        let bar = bar.child(self.inspector_button(narrow, cx));
        bar.into_any_element()
    }

    /// Argus layout.rs::version_badge interaction and update_badge geometry.
    #[cfg(debug_assertions)]
    fn inspector_button(&self, narrow: bool, cx: &mut Context<Self>) -> gpui_kit::base::Button {
        let p = self.palette();
        let title = theme::label("network.title");
        let hint = format!("{title} (F12)");
        gpui_kit::base::Button::new(unique_id("status-network-debug"))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(5.))
            .h(px(20.))
            .my(px(-2.))
            .px(px(8.))
            .border_1()
            .border_color(p.stroke)
            .rounded_full()
            .text_color(p.muted)
            .hover(move |s| s.bg(p.hover).text_color(p.ink))
            .active(move |s| s.bg(p.press))
            .accessibility_label(hint.clone())
            .tooltip(move |window, cx| crate::widgets::tooltip(hint.clone(), window, cx))
            .child(gpui_kit::component::Icon::new(SET_NETWORK_DEBUG).size(px(12.)))
            .when(!narrow, |button| button.child(title))
            .on_click(cx.listener(|this, _, _, cx| this.dispatch(Action::OpenNetworkDebug, cx)))
    }

    /// The version badge (Argus `layout.rs:1866-1930` form): a 20 px
    /// outlined pill.
    fn version_badge(&self, p: &Palette) -> Div {
        div()
            .flex()
            .items_center()
            .h(px(20.))
            .my(px(-2.))
            .px(px(8.))
            .border_1()
            .border_color(p.stroke)
            .rounded_full()
            .text_color(p.muted)
            .font_features(theme::tabular())
            .child(format!("v{}", env!("CARGO_PKG_VERSION")))
    }

    /// Whether the status bar keeps only the icons of its badges, closer
    /// together: while the page column is narrower than the bar with all
    /// their names (Argus `layout.rs:1858-1886`). Measured from the text, so
    /// it does not change between frames; the figures drop out whole before
    /// this kicks in (their one-line band wraps them away).
    fn statusbar_narrow(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let size = theme::caption();
        let text = |t: &str| f32::from(theme::text_width(t, size, window, cx)).ceil();
        // An outlined pill's insets and border.
        let pill = |label: f32| 8. * 2. + 2. + label;
        let version = pill(text(&format!("v{}", env!("CARGO_PKG_VERSION"))));
        let need = 16. * 2. + version + 20.;
        #[cfg(debug_assertions)]
        let need = need + 20. + pill(12. + 5. + text(&theme::label("network.title")));
        nav_layout::statusbar_narrow(need, self.page_bar_width(window))
    }
}
