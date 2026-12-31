//! 用户信息

use super::*;
use crate::assets::artwork;
use gpui_kit::component::Sizable as _;

/// Diameter of the circular profile image.
const AVATAR_SIZE: f32 = 64.;
/// The gap between the avatar and the name / username / UID block.
const AVATAR_GAP: f32 = 16.;

impl View {
    pub fn user_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let (name, id, username) = match &self.app.user {
            Some(u) => (u.nickname.clone(), u.id, u.username.clone()),
            None => (theme::label("pages.user.notLoggedIn"), 0, String::new()),
        };
        let login = self.app.is_login();
        // The avatar is a remote picture: the GPUI `img` path runs through
        // the app's proxy HTTP client and the shared in-memory + on-disk
        // image cache (`src-gpui/src/http.rs`), so it uses the existing
        // cover chain without any page-side loading.
        let avatar_url = self
            .app
            .user
            .as_ref()
            .map(|user| user.avatar.best())
            .unwrap_or_default();
        let avatar = gpui_kit::component::avatar::Avatar::new()
            .src(artwork::picture(&avatar_url, artwork::NO_AVATAR))
            .with_size(px(AVATAR_SIZE))
            .rounded_full()
            .border_color(p.card_border)
            .bg(p.control_face)
            .text_color(p.muted);
        let info = panel(&p).p(px(20.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(AVATAR_GAP))
                .child(avatar)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(theme::title())
                                .font_weight(theme::LABEL_WEIGHT)
                                .text_color(p.ink)
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .text_size(theme::body())
                                .text_color(p.muted)
                                .child(bangumi_core::tr!("pages.user.name", value = username)),
                        )
                        .child(
                            div()
                                .text_size(theme::body())
                                .text_color(p.muted)
                                .child(format!("UID：{id}")),
                        ),
                ),
        );
        let actions = if login {
            flat_button(&p, theme::label("actions.logout.confirm"))
                .dispatch_on(Action::LogoutConfirm, cx)
        } else {
            pink_button(&p, theme::label("actions.login.confirm"))
                .dispatch_on(Action::StartLogin, cx)
        };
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
                    .max_w(px(620.))
                    .gap(px(14.))
                    .child(info)
                    .child(div().flex().child(actions)),
            )
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // 登录
    // ------------------------------------------------------------------
}
