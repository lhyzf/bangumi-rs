//! 评分和吐槽：the collection-edit dialog body (status segments, rating,
//! comment, privacy and the footer actions).

use super::*;
use gpui_kit::base::Disableable;

/// Allow 300 px for the body plus the shell's horizontal insets and border.
const EDIT_DIALOG_WIDTH: f32 = 342.;

impl View {
    pub fn collection_edit_dialog(
        &mut self,
        edit: &CollectionEdit,
        dialog: Dialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let p = self.palette();
        let kind = edit.kind;
        // Keep the content inert until the entry arrives.
        let loading = !edit.loaded || edit.detail_pending;
        // The comment box shows the entry being edited, not whatever an
        // earlier dialog left in the shared buffer: a state-side change
        // (opening another entry's dialog, the entry's comment landing)
        // resets the buffer — an empty comment clears the box — while user
        // typing mirrors the buffer into `EditComment` as it happens, so a
        // mismatch can only mean the state moved first. A composing IME
        // owns the buffer until it commits (marked text emits no
        // `InputEvent::Change`), so its draft is left alone.
        let seeded = self.comment_input.read(cx).value();
        if seeded.as_ref() != edit.comment && !self.comment_input.read(cx).is_composing() {
            self.comment_input.update(cx, |state, cx| {
                state.set_value(edit.comment.clone(), window, cx);
            });
        }
        let segments: Vec<StatusSegment> = CollectionStatusType::ALL
            .into_iter()
            .map(|status| StatusSegment {
                label: status.desc(kind).to_string(),
                action: Action::EditStatus(status),
                color: p.status_color(status),
                // Leave the group unselected until a status is chosen.
                selected: edit.has_status && edit.status == status,
            })
            .collect();
        // The panel's painted width (the component caps the surface to the
        // viewport, `widgets::modal::dialog_surface_width`).
        let surface_w = dialog_surface_width(EDIT_DIALOG_WIDTH, window, cx);
        // Size the segments to their labels and align the group to the left.
        let status_row = status_segmented_fit(
            "edit",
            &segments,
            !loading,
            cx.entity().downgrade(),
            window,
            cx,
        );

        // Track a 0–10 score through the drag and commit on release.
        let rating_row = drag_rating(
            "edit-rating",
            edit.rating,
            10,
            p.accent,
            !loading,
            |this, value, cx| {
                let effects = reduce(&mut this.app, Action::EditRating(value));
                this.run_effects(effects, cx);
            },
            cx,
        );

        let body = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(status_row)
            .child(
                div()
                    .text_size(theme::body())
                    .text_color(p.muted)
                    .child(bangumi_core::tr!(
                        "dialogs.collectionEdit.rating",
                        value = format::rate_desc(edit.rating)
                    )),
            )
            .child(rating_row)
            .child(
                div()
                    .text_size(theme::body())
                    .text_color(p.muted)
                    .child(theme::label("dialogs.collectionEdit.comment")),
            )
            .child(
                // Use the Argus widgets.rs edit menu. While loading, reject edits and
                // remove the input from the tab order.
                crate::widgets::textarea(&self.comment_input)
                    .h(px(84.))
                    .appearance(true)
                    .disabled(loading),
            )
            .child(
                checkbox_control(
                    &p,
                    edit.privacy,
                    &theme::label("dialogs.collectionEdit.private"),
                    Action::EditPrivacy(!edit.privacy),
                    cx,
                )
                .disabled(loading),
            );
        // The loading mask absorbs pointer input above the footer. Move focus away from
        // disabled controls while keeping Escape routed to the dialog.
        let body = div()
            .relative()
            .track_focus(&self.edit_shield_focus)
            // Enter is not a confirm under the shield: the content is inert
            // and the confirm button is disabled until the entry lands.
            .on_action(|_: &gpui_kit::base::actions::Confirm, _, cx| cx.stop_propagation())
            .child(body)
            .when(loading, |body| {
                body.child(
                    div()
                        .absolute()
                        .inset_0()
                        .debug_selector(|| "collection-loading-mask".into())
                        .occlude()
                        .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(p.flyout.opacity(0.7))
                        .child(crate::widgets::collection_spinner(p.ink)),
                )
            });
        if loading && self.edit_shield_for != Some(edit.subject_id) {
            // Take the key focus once per load, before any interaction: a
            // focus left over from the previous dialog must not keep the
            // keyboard while the content is inert.
            self.edit_shield_for = Some(edit.subject_id);
            window.focus(&self.edit_shield_focus, cx);
        }
        // Follow Argus dialogs.rs with the primary action first and cancel on the right.
        let footer = dialog_footer()
            .child(
                pink_button(
                    &p,
                    theme::label(if edit.saving {
                        "dialogs.collectionEdit.submitting"
                    } else {
                        "dialogs.collectionEdit.submit"
                    }),
                )
                // Keep confirmation disabled until the current entry has loaded.
                .inert_dimmed(loading || edit.saving)
                .dispatch_on(Action::EditSubmit, cx)
                .min_w(px(96.)),
            )
            .child(
                flat_button(&p, theme::label("common.cancel"))
                    .dispatch_on(Action::CloseModal, cx)
                    .min_w(px(96.)),
            );
        self.dialog_panel(dialog, edit.subject_name.clone(), surface_w, body, footer)
    }
}
