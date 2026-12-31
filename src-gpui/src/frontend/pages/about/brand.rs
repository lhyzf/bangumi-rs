//! The brand card of the about page: logo tile, name, version, the one-line
//! descriptions, the copyright rows and the "更新内容" action.

use super::*;
use gpui_kit::gpui::{HighlightStyle, InteractiveText, StyledText, UnderlineStyle};

impl View {
    fn artwork_credit(&self, cx: &Context<Self>) -> InteractiveText {
        const ARTIST: &str = "ekibun";
        const PROFILE: &str = "https://bgm.tv/user/ekibun";
        let text = bangumi_core::tr!("pages.about.artworkCredit", artist = ARTIST);
        let ranges: Vec<_> = text
            .match_indices(ARTIST)
            .map(|(start, name)| start..start + name.len())
            .collect();
        let link = HighlightStyle {
            color: Some(self.palette().link),
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            ..Default::default()
        };
        let text = StyledText::new(text)
            .with_highlights(ranges.iter().cloned().map(|range| (range, link)));
        InteractiveText::new(crate::widgets::unique_id("about-artwork-credit"), text).on_click(
            ranges,
            cx.processor(|this, _, _, cx| this.dispatch(Action::OpenAirSite(PROFILE.into()), cx)),
        )
    }

    /// The brand card at the top of the about page. `narrow` stacks the
    /// actions under the text before they would squeeze it (Argus
    /// `about.rs:144-146`).
    pub(super) fn about_brand(&self, narrow: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let version = env!("CARGO_PKG_VERSION");
        let changelog = "https://github.com/lhyzf/bangumi-rs/blob/main/changelog/CHANGELOG.md";
        div()
            .flex()
            .items_start()
            .justify_between()
            .when(narrow, |d| d.flex_col().items_stretch())
            .w_full()
            .gap(px(20.))
            .p(px(22.))
            .rounded(px(10.))
            .bg(p.layer)
            .border_1()
            .border_color(p.stroke)
            .child(
                div()
                    .flex()
                    .items_start()
                    // The logo would leave too little width for the name and
                    // attribution when the sidebar also takes up space.
                    .when(narrow, |d| d.flex_col().items_stretch())
                    .gap(px(18.))
                    // The text side shrinks and wraps; it never pushes the
                    // actions out of the card (Argus `about.rs:172-173`).
                    .min_w_0()
                    .child(crate::widgets::app_logo(72., window))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .when(!narrow, |d| d.flex_1())
                            .min_w_0()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_baseline()
                                    .gap_x(px(10.))
                                    .child(
                                        // A flex item sizes to its text's
                                        // min-content, which for a text leaf
                                        // is its unwrapped width — cap both
                                        // children at the row so long copy
                                        // wraps instead of spilling out.
                                        div()
                                            .max_w_full()
                                            .text_size(theme::headline())
                                            .font_weight(theme::LABEL_WEIGHT)
                                            .text_color(p.ink)
                                            .child(theme::label("common.appTitle")),
                                    )
                                    .child(
                                        div()
                                            .max_w_full()
                                            .text_size(theme::body())
                                            .text_color(p.muted)
                                            .child(bangumi_core::tr!(
                                                "pages.about.edition",
                                                version = version
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(theme::body())
                                    .text_color(p.ink)
                                    .child(theme::label("pages.about.tagline")),
                            )
                            .child(
                                div()
                                    .text_size(theme::caption())
                                    .text_color(p.muted)
                                    .child(theme::label("pages.about.credit")),
                            )
                            .child(
                                div()
                                    .debug_selector(|| "about-artwork".into())
                                    .text_size(theme::caption())
                                    .text_color(p.muted)
                                    .child(self.artwork_credit(cx)),
                            )
                            .child(
                                div()
                                    .text_size(theme::caption())
                                    .text_color(p.muted)
                                    // The legal attribution rows; the
                                    // author's name is a proper noun passed
                                    // verbatim at the call site.
                                    .child(bangumi_core::tr!("pages.about.copyrightBangumi")),
                            )
                            .child(div().text_size(theme::caption()).text_color(p.muted).child(
                                bangumi_core::tr!(
                                    "pages.about.copyrightAuthor",
                                    author = COPYRIGHT_AUTHOR
                                ),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .when(narrow, |d| d.flex_wrap())
                    .gap(px(8.))
                    .child(
                        // The hero's actions are Argus `btn(..., Tone::Plain)`
                        // (`about.rs:224-250`).
                        ghost_button(&p, theme::label("pages.about.whatsNew"))
                            .dispatch_on(Action::OpenAirSite(changelog.into()), cx),
                    ),
            )
    }
}
