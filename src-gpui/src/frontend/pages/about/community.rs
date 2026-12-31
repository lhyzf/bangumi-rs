//! The link cards of the about page: the project's two places on the web,
//! side by side — Argus `pages/about.rs:364-644` `project_links`/
//! `project_link`, 1:1. Each card wears its own colour and carries the lift
//! pose (rise, hover face, growing top line, leaving arrow — the pose parts
//! live on the card, Argus `about.rs:470-644`); a whole card opens its
//! address, and the quiet buttons along its foot open the pages there.

use super::*;

/// A link card's mark slot and insets (Argus `pages/about.rs:20-24`).
const MARK: f32 = 40.;
const INSET: f32 = 16.;

impl View {
    /// One of the project's links (Argus `project_link`): its `mark` beside
    /// its name and address in `tone`, the arrow that says it leaves the
    /// app, and along its foot the `links` there, each a quiet button of
    /// its own (Argus `btn_small` Ghost with glyph — the icon motion rides
    /// the shared button face, Argus `widgets.rs:949-952`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn link_card(
        &self,
        cx: &mut Context<Self>,
        window: &mut Window,
        id: &'static str,
        tone: Hsla,
        mark: Div,
        title: String,
        address: String,
        url: String,
        links: &[(String, String, IconName)],
    ) -> AnyElement {
        let p = self.palette();
        let fill = theme::mix(p.layer, tone, 0.06);
        let lifted = theme::mix(p.layer, tone, 0.12);
        let link = theme::mix(tone, p.ink, 0.25);
        // The address under the name: in the link's colour where it has one,
        // muted where the link is drawn in ink (Argus `about.rs:474-476`).
        let address_color = if tone == p.ink { p.muted } else { link };
        // The pages there: quiet buttons on a strip under a hairline. Their
        // press stays theirs (buttons swallow it), so the card neither sinks
        // nor opens its own address (Argus `about.rs:512-537`).
        let mut foot = div()
            .flex()
            .flex_wrap()
            .gap(px(2.))
            .px(px(INSET - 8.))
            .py(px(6.))
            .border_t_1()
            .border_color(tone.opacity(0.16));
        for (label, page, glyph) in links {
            foot = foot.child(
                text_button(&p, label.clone())
                    .icon(*glyph)
                    .small()
                    .dispatch_on(Action::OpenAirSite(page.clone()), cx),
            );
        }
        let open = url.clone();
        crate::widgets::lift_with(&format!("about-link-{id}"), window, cx, move |pose| {
            let head = div()
                .flex_1()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(INSET))
                .pt(px(14.))
                .pb(px(12.))
                .child(div().flex_shrink_0().size(px(MARK)).child(mark))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .text_size(theme::subtitle())
                                .font_weight(theme::LABEL_WEIGHT)
                                .text_color(p.ink)
                                .child(title),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(theme::caption())
                                .text_color(address_color)
                                .child(address),
                        ),
                )
                // The arrow leans out on hover and takes the link's
                // colour (Argus `about.rs:500-511`).
                .child(div().relative().flex_shrink_0().size(px(14.)).child(
                    crate::widgets::lift_arrow(pose, p.muted, link, LINK_EXTERNAL),
                ));
            div()
                .relative()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .items_stretch()
                .justify_start()
                .border_1()
                .border_color(tone.opacity(0.28))
                .rounded(px(8.))
                .bg(fill)
                // The hover face, fading in over the card's own: a
                // stronger fill and edge in the link's colour (Argus
                // `about.rs:562-581`, covering the border at −1 px).
                .child(
                    div()
                        .absolute()
                        .top(px(-1.))
                        .bottom(px(-1.))
                        .left(px(-1.))
                        .right(px(-1.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(tone.opacity(0.55))
                        .bg(lifted)
                        .opacity(pose.hover),
                )
                // A line of the link's colour along the top edge, longer
                // on hover (Argus `about.rs:583-595`; at rest it shows
                // at its 32 px, `:51-54` scales it to 96).
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(INSET))
                        .w(px(pose.line_width()))
                        .h(px(2.))
                        .rounded(px(1.))
                        .bg(tone),
                )
                .child(head)
                .child(foot)
        })
        // A whole card opens its address (Argus `about.rs:639-643`).
        .on_click(cx.listener(move |this, _, _, cx| {
            this.dispatch(Action::OpenAirSite(open.clone()), cx);
        }))
        .into_any_element()
    }

    /// The row holding the two link cards of the page (Argus
    /// `project_links`): the website under the app's mark and accent, the
    /// repository under GitHub's mark in ink; one column when narrow.
    pub(super) fn about_links(
        &self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette();
        // Use the same mark as the title bar (Argus `widgets::logo`).
        let website_mark = crate::widgets::app_logo(MARK, window);
        // The repository's mark: GitHub's, in ink (Argus `about.rs:412-424`).
        let repository_mark = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(MARK))
            .rounded(px(9.))
            .bg(p.ink)
            // The glyph draws in the *opaque* window colour (Argus
            // `solid(window-bg)`): `background` is clear over the backdrop
            // and the mark would go all ink (seen on Windows Mica).
            .text_color(p.window_bg)
            .child(gpui_kit::component::Icon::new(LINK_GITHUB).size(px(24.)));
        let mut links = vec![(
            theme::label("pages.about.community.issues"),
            "https://github.com/lhyzf/bangumi-rs/issues".to_owned(),
            LINK_ISSUES,
        )];
        if !bangumi_core::MICROSOFT_STORE {
            links.push((
                theme::label("pages.about.community.releases"),
                "https://github.com/lhyzf/bangumi-rs/releases".to_owned(),
                LINK_RELEASES,
            ));
        }
        div()
            .mt(px(8.))
            .grid()
            .grid_cols(if narrow { 1 } else { 2 })
            .gap(px(8.))
            .child(self.link_card(
                cx,
                window,
                "website",
                p.accent,
                website_mark,
                theme::label("common.appTitle"),
                "bgm.tv".to_owned(),
                "https://bgm.tv/".to_owned(),
                &[(
                    theme::label("pages.about.community.website"),
                    "https://bgm.tv/".to_owned(),
                    LINK_HOME,
                )],
            ))
            .child(self.link_card(
                cx,
                window,
                "repository",
                p.ink,
                repository_mark,
                theme::label("pages.about.community.repository"),
                "github.com/lhyzf/bangumi-rs".to_owned(),
                "https://github.com/lhyzf/bangumi-rs".to_owned(),
                &links,
            ))
    }
}
