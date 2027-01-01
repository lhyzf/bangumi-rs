//! Full-window login guide. Successful login opens progress. Guest access restores the
//! entry page or falls back to the calendar for restricted or unavailable destinations.

use super::*;
use crate::assets::artwork;

impl View {
    /// The guide's whole window frame: title row + body + the toast and
    /// dialog layers above it (the login round trip's waiting dialog shows
    /// over the guide, as over any page).
    pub fn login_guide(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        div()
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .bg(p.background)
            .text_size(theme::body())
            .text_color(p.ink)
            .track_focus(&self.root_focus)
            .child(self.toolbar(window, cx))
            .child(self.login_guide_body(window, cx))
            .children(self.toast_layer(&p, window, cx))
            .children(self.modal_layer(window, cx))
            .into_any_element()
    }

    pub fn login_guide_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        // Reserve the caption, buttons and fixed spacing before fitting the illustration to
        // the remaining space at its native aspect ratio.
        let viewport = window.viewport_size();
        let (max_w, max_h) = (
            f32::from(viewport.width) - 32.,
            f32::from(viewport.height) - 48. - 32. - 42. - 24. - 30.,
        );
        // The expired-session illustration uses the same height limit as the welcome image.
        let (figure, (w, h)) = match self.app.login_guide_image {
            crate::state::GuideImage::Welcome => (
                artwork::WELCOME,
                bangumi_view_logic::startup::welcome_size(max_w, max_h),
            ),
            crate::state::GuideImage::Unauthorized => (
                artwork::UNAUTHORIZED,
                bangumi_view_logic::startup::figure_size(
                    bangumi_view_logic::startup::UNAUTHORIZED_W,
                    bangumi_view_logic::startup::UNAUTHORIZED_H,
                    max_w,
                    max_h,
                ),
            ),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .items_center()
            .child(div().h(px(32.)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .items_center()
                    .justify_center()
                    .child(img(figure).w(px(w)).h(px(h)).object_fit(ObjectFit::Cover)),
            )
            .child(
                div()
                    .flex()
                    .w_full()
                    .flex_wrap()
                    .justify_center()
                    .child(
                        flat_button(&p, theme::label("actions.login.confirm"))
                            .dispatch_on(Action::StartLogin, cx)
                            .min_w(px(80.))
                            .m(px(5.)),
                    )
                    .child(
                        flat_button(&p, theme::label("actions.login.guest"))
                            .dispatch_on(Action::GuestAccess, cx)
                            .min_w(px(80.))
                            .m(px(5.)),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .min_h(px(24.))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .text_center()
                    .text_size(theme::caption())
                    .text_color(p.muted)
                    .child(theme::label("pages.login.tagline")),
            )
            .child(
                div().w_full().flex().justify_center().child(
                    text_button(&p, "https://bgm.tv/")
                        .dispatch_on(Action::OpenAirSite("https://bgm.tv/".into()), cx)
                        .m(px(5.))
                        .text_color(p.accent),
                ),
            )
            .into_any_element()
    }
}
