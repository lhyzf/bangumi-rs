//! 关于

use super::*;

mod brand;
mod community;

/// Preserve the credited name across locales.
const COPYRIGHT_AUTHOR: &str = "猫苇"; // i18n-ignore

impl View {
    pub fn about_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();

        let support_rows = [
            (
                ABOUT_REPO,
                theme::label("pages.about.links.repoTitle"),
                theme::label("pages.about.links.repoDesc"),
                theme::label("pages.about.links.repoAction"),
                "https://github.com/lhyzf/bangumi-rs",
            ),
            (
                ABOUT_DATA_SOURCE,
                theme::label("pages.about.links.dataTitle"),
                theme::label("pages.about.links.dataDesc"),
                theme::label("pages.about.links.dataAction"),
                "https://github.com/bangumi-data/bangumi-data",
            ),
            (
                ABOUT_LICENSE,
                theme::label("pages.about.links.licenseTitle"),
                bangumi_core::tr!("pages.about.licenseDesc"),
                theme::label("pages.about.links.licenseAction"),
                "https://github.com/lhyzf/bangumi-rs/blob/main/LICENSE",
            ),
        ];
        let mut support = div().flex().flex_col().gap(px(10.));
        for (icon, title, desc, label, url) in support_rows {
            // The support rows are Argus's setting rows (its `setting_text`
            // cards under the "support" heading): plain rows, no card pose —
            // the lift belongs to the project link cards above (Argus
            // `pages/about.rs:35-59, 443-644`, one-to-one with
            // `project_link`).
            support = support.child(self.setting_card(
                icon,
                &title,
                &desc,
                // Row actions are Argus `btn(..., Tone::Plain)` cards
                // (`about.rs:253-337`); Ghost stays for the link cards'
                // foot pages.
                ghost_button(&p, &label).dispatch_on(Action::OpenAirSite(url.into()), cx),
            ));
        }

        // The link cards stack when they would squeeze (Argus
        // `about.rs:137-141`).
        let side = self.nav_current_width();
        let width = f32::from(window.viewport_size().width) - side;
        let narrow = px((width - 2. * bangumi_view_logic::layout::PAGE_GUTTER).min(780.))
            < theme::font(420.);

        div()
            .flex()
            .justify_center()
            .w_full()
            .p(px(bangumi_view_logic::layout::PAGE_GUTTER))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    // The column is as wide as the settings page's content
                    // (Argus `about.rs:13` `CONTENT`).
                    .max_w(px(780.))
                    .gap(px(14.))
                    .child(self.about_brand(narrow, window, cx))
                    .child(self.about_links(narrow, window, cx))
                    .child(self.section_title_plain(theme::label("pages.about.support")))
                    .child(support),
            )
            .into_any_element()
    }
}
