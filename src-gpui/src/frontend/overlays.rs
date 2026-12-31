//! Overlay layer: the modal dialog stack (component `Dialog` shell) and the
//! shared scrim under it. A dialog that was closed keeps rendering through
//! its exit with the pose it left at (Argus `dialogs/frame.rs:807-845`).

use super::*;
use gpui_kit::base::ElementExt as _;

impl View {
    /// Kit grants the focus trap, Escape and outside presses only to the
    /// top window dialog. Keep one registration across redraws and remove
    /// that specific layer once its exit finishes.
    pub(super) fn modal_layer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use gpui_kit::component::WindowExt as _;

        let now = Instant::now();
        let reduce = cx.reduce_motion();
        if self.app.modal.dialog_key().is_none() {
            self.modal_shown = None;
            self.scrim.remove_panel(now, reduce);
            if let Some(leaving) = &self.modal_leaving {
                let pose = bangumi_view_logic::motion::dialog_pose(
                    now.saturating_duration_since(leaving.shown),
                    Some(now.saturating_duration_since(leaving.leaving)),
                );
                if reduce || pose.gone {
                    self.modal_leaving = None;
                }
            }
        } else {
            self.modal_leaving = None;
            let key = self.app.modal.presence_key();
            if self.modal_shown.is_none_or(|(shown, _)| shown != key) {
                self.modal_shown = Some((key, now));
            }
            self.scrim.show(now);
        }

        let mounted = self.modal_shown.is_some() || self.modal_leaving.is_some();
        if mounted && self.modal_host.is_none() {
            let owner = cx.entity().downgrade();
            self.modal_host = Some(window.open_dialog(cx, move |dialog, window, cx| {
                if let Some(owner) = owner.upgrade() {
                    owner.update(cx, |this, cx| this.window_dialog(dialog, window, cx))
                } else {
                    dialog
                }
            }));
        } else if !mounted && let Some(id) = self.modal_host.take() {
            window.close_dialog_by_id(id, cx);
        }
        self.scrim.active().then(|| self.scrim_element(window, cx))
    }

    fn window_dialog(
        &mut self,
        dialog: Dialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let now = Instant::now();
        let (kind, shown, leaving) = if let Some((_, shown)) = self.modal_shown {
            (self.app.modal.clone(), shown, None)
        } else if let Some(exit) = &self.modal_leaving {
            (
                exit.kind.clone(),
                exit.shown,
                Some(now.saturating_duration_since(exit.leaving)),
            )
        } else {
            return dialog;
        };
        let pose =
            bangumi_view_logic::motion::dialog_pose(now.saturating_duration_since(shown), leaving);
        let dialog = if !cx.reduce_motion() && !pose.settled {
            window.request_animation_frame();
            dialog.paint_transform(LiveTransformValue::zoom(pose.scale, pose.opacity))
        } else {
            dialog
        };
        let owner = cx.entity().downgrade();
        let presence = self.modal_shown;
        self.modal_dialog_for(dialog, kind, window, cx)
            // Only the explicit footer actions can commit a change.
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, window, cx| {
                if let Some((key, shown)) = presence
                    && let Some(owner) = owner.upgrade()
                {
                    window.defer(cx, move |_, cx| {
                        owner.update(cx, |this, cx| {
                            if this.modal_shown == Some((key, shown))
                                && this.app.modal.presence_key() == key
                            {
                                let action = if matches!(this.app.modal, ModalKind::Login) {
                                    Action::LoginCancel
                                } else {
                                    Action::CloseModal
                                };
                                this.dispatch(action, cx);
                            }
                        });
                    });
                }
                // The reducer starts our exit before Kit restores focus.
                false
            })
    }

    /// The dim behind all dialogs: a 167 ms linear fade (Argus
    /// `dialogs/scrim.rs:60-106`). It takes no input — the dialog's backdrop
    /// does (Argus `dialogs/frame.rs:776-777`).
    fn scrim_element(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (level, moving) = self.scrim.sample(Instant::now(), !cx.reduce_motion());
        if moving {
            window.request_animation_frame();
        }
        let color = theme::token("scrim", self.palette().dark);
        div()
            .absolute()
            .inset_0()
            .when(level > 0., |d| d.bg(color.opacity(level)))
            .into_any_element()
    }

    /// Our exit animation keeps the Kit registration alive until the last
    /// frame. Mirror Kit's closing shield over both interactive slots while
    /// it still considers the dialog open.
    pub(super) fn dialog_panel(
        &self,
        dialog: Dialog,
        title: String,
        width: f32,
        body: Div,
        footer: Div,
    ) -> Dialog {
        let slot = |part: Div| {
            part.when(self.modal_leaving.is_some(), |part| {
                part.relative()
                    .capture_key_down(|_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .capture_key_up(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .occlude()
                            .capture_any_mouse_down(|_, _, cx| cx.stop_propagation())
                            .capture_any_mouse_up(|_, _, cx| cx.stop_propagation())
                            .on_scroll(|_, _, cx| cx.stop_propagation()),
                    )
            })
        };
        let body_top = self.dialog_toasts.body_top.clone();
        let footer_bounds = self.dialog_toasts.footer.clone();
        modal_dialog(dialog, title, width)
            .child(slot(body).on_prepaint(move |bounds, _, _| body_top.set(bounds.top())))
            .footer(
                slot(footer)
                    .debug_selector(|| "dialog-footer".into())
                    .on_prepaint(move |bounds, _, _| footer_bounds.set(Some(bounds))),
            )
    }

    fn modal_dialog_for(
        &mut self,
        dialog: Dialog,
        kind: ModalKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let p = self.palette();
        match kind {
            ModalKind::None | ModalKind::EpisodePop(_) => dialog,
            ModalKind::LogoutConfirm => {
                // Name the action on the confirm button and explain its impact in the body.
                let body = div().flex().flex_col().gap(px(14.)).child(
                    div()
                        .text_size(theme::body())
                        .text_color(p.muted)
                        .child(theme::label("actions.logout.body")),
                );
                let footer = dialog_footer()
                    .child(
                        flat_button(&p, theme::label("common.cancel"))
                            .dispatch_on(Action::CloseModal, cx)
                            .min_w(px(96.)),
                    )
                    .child(
                        pink_button(&p, theme::label("actions.logout.confirm"))
                            .dispatch_on(Action::Logout, cx)
                            .min_w(px(96.)),
                    );
                self.dialog_panel(
                    dialog,
                    theme::label("actions.logout.title"),
                    340.,
                    body,
                    footer,
                )
            }
            ModalKind::Login => {
                // The web-login round trip: one line naming the
                // step the attempt is on, then the exits — walk away, or run
                // the authorization page again (the browser may not have
                // opened, or the wait may have run out). The code from the
                // browser's redirect needs no pasting: it arrives at the
                // `bangumi-rs://authorize` callback on its own.
                use bangumi_view_logic::login::{Failure, Phase};
                let hint = match self.app.login.phase() {
                    Phase::Waiting => "dialogs.login.waiting",
                    Phase::Exchanging => "dialogs.login.exchanging",
                    Phase::Failed(Failure::Denied) => "dialogs.login.denied",
                    Phase::Failed(Failure::Timeout) => "dialogs.login.timeout",
                    Phase::Failed(Failure::Invalid) => "dialogs.login.invalid",
                    Phase::Failed(Failure::Exchange) => "dialogs.login.failed",
                    // The dialog only opens alongside an attempt (or while
                    // the demo screenshot poses one).
                    Phase::Idle => "dialogs.login.waiting",
                };
                let body = div().flex().flex_col().gap(px(14.)).child(
                    div()
                        .text_size(theme::body())
                        .text_color(p.muted)
                        .child(theme::label(hint)),
                );
                let mut footer = dialog_footer().child(
                    flat_button(&p, theme::label("common.cancel"))
                        .dispatch_on(Action::LoginCancel, cx)
                        .min_w(px(96.)),
                );
                // While the exchange is in flight there is nothing to retry;
                // every other step keeps the pair of exits.
                if !matches!(self.app.login.phase(), Phase::Exchanging) {
                    footer = footer.child(
                        pink_button(&p, theme::label("actions.login.retry"))
                            .dispatch_on(Action::StartLogin, cx)
                            .min_w(px(96.)),
                    );
                }
                self.dialog_panel(
                    dialog,
                    theme::label("dialogs.login.title"),
                    420.,
                    body,
                    footer,
                )
            }
            ModalKind::CollectionEdit(edit) => {
                self.collection_edit_dialog(&edit, dialog, window, cx)
            }
            ModalKind::Sites => self.sites_dialog(dialog, window, cx),
            ModalKind::Fonts(choice) => self.font_dialog(&choice, dialog, window, cx),
        }
    }
}
