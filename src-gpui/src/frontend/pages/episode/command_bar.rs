//! Episode command bar and share menu. The bar replaces the status bar and folds labels
//! into icons using the widths in bangumi_view_logic::command_bar.

use super::*;
use crate::state::PopKey;

impl View {
    /// Share and web need only the requested subject ID. Collection and details require a
    /// valid loaded record.
    pub fn episode_command_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let subject_id = self.app.episode.subject_id;
        // A status can arrive even for a withheld subject. It must not
        // enable collection before the separate detail request succeeds.
        let detail_ready = self.app.detail_ready();
        let status_ready = detail_ready && !self.app.episode.status_loading;
        let status_entry = self.app.episode.collection_status.clone();
        // The filled star indicates membership. The label distinguishes individual
        // statuses.
        let collected = status_entry
            .as_ref()
            .and_then(|entry| entry.status.status_type())
            .is_some_and(|status| status != CollectionStatusType::Dropped);
        let status_text = status_entry
            .as_ref()
            .map(|s| s.status.name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| theme::label("pages.episode.collectAction"));
        // The four labels of the row — the shown text or its empty fold
        // stand-in; every button keeps its name as aria label, and the hover
        // hint stays with the icon-only fold state (`tip_when_folded`).
        let labels = [
            status_text,
            theme::label("pages.name.detail"),
            theme::label("pages.episode.shareButton"),
            theme::label("pages.episode.openWeb"),
        ];
        let shown = if self.command_bar_labels(window, cx, &labels) {
            labels.clone()
        } else {
            std::array::from_fn(|_| String::new())
        };
        let share = self.share_button(&shown[2], &labels[2], window, cx);
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(6.))
            .w_full()
            .h(px(52.))
            .flex_shrink_0()
            .px(px(18.))
            .bg(p.command_bar)
            .child(tip_when_folded(
                command_button(
                    &p,
                    if collected {
                        Glyph::filled(EP_FAVORITE_FILLED)
                    } else {
                        Glyph::outline(EP_FAVORITE)
                    },
                    &shown[0],
                )
                .named(&labels[0])
                .inert_dimmed(!status_ready)
                .dispatch_on(Action::EditCollectionOpen(subject_id), cx),
                &shown[0],
                &labels[0],
            ))
            .child(tip_when_folded(
                command_button(&p, EP_DETAIL, &shown[1])
                    .named(&labels[1])
                    .inert_dimmed(!detail_ready)
                    .dispatch_on(Action::OpenDetail, cx),
                &shown[1],
                &labels[1],
            ))
            .child(div().w(px(1.)).h(px(24.)).bg(p.on_accent.opacity(0.267)))
            .child(share)
            .child(tip_when_folded(
                command_button(&p, EP_WEB, &shown[3])
                    .named(&labels[3])
                    .dispatch_on(Action::OpenSubjectWeb, cx),
                &shown[3],
                &labels[3],
            ))
    }

    /// Whether the bar keeps its labels (the fold rule of
    /// `bangumi_view_logic::command_bar`): measured from the button text at
    /// the face's own 13 px, so the answer only moves when the room does.
    fn command_bar_labels(
        &self,
        window: &Window,
        cx: &Context<Self>,
        labels: &[String; 4],
    ) -> bool {
        let label_w = labels.each_ref().map(|text| {
            theme::label_width(text, theme::body(), window, cx)
                .ceil()
                .as_f32()
        });
        bangumi_view_logic::command_bar::labels_fit(&label_w, self.page_bar_width(window))
    }

    /// The share button and its popover menu: anchored above the button and
    /// centred on it — never on the raw pointer. The trigger passes its press
    /// to the popover's anchor wrapper (which opens the menu); a swallowing
    /// button would eat that press and nothing would appear.
    fn share_button(
        &mut self,
        shown_label: &str,
        aria: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::component::popover::Popover {
        let p = self.palette();
        let open = self.app.share_menu_open;
        // The menu's presence pose (the dialog rule,
        // `frontend/mod.rs::pop_presence`): 0.96→1 over 250 ms `settle` with
        // an 83 ms fade-in, 167/100 ms out, carried by the popover's
        // surface style (the whole face scales and fades in the paint
        // pass; layout stays put).
        let presence = self.pop_presence(PopKey::Share, open, false, window, cx);
        let trigger = tip_when_folded(
            command_button(&p, EP_SHARE, shown_label)
                .named(aria)
                .build_popover_trigger("share-trigger", cx),
            shown_label,
            aria,
        );
        let weak_open = cx.entity().downgrade();
        let weak_items = cx.entity().downgrade();
        let menu = crate::widgets::flyout_face(
            gpui_kit::component::popover::Popover::new("share-pop"),
            &p,
        )
        // The menu system's inset (Argus `menus.rs:11`: INSET 4), not
        // the component Popover's default `p_3()` — 0.75rem = 12 px at
        // the theme's 16 px unit (gpui-component `popover.rs:322/371`).
        // The caller's style refines after that component padding
        // (`popover.rs:371-376`), so this explicit p(4) replaces it;
        // the share menu column adds no padding of its own.
        .p(px(bangumi_view_logic::menu_layout::INSET))
        .anchor(Anchor::BottomCenter)
        .offset(px(6.))
        .open(presence.mounted)
        .on_open_change(move |open, _, app| {
            weak_open
                .update(app, |this, cx| {
                    this.dispatch(
                        if *open {
                            Action::OpenShareMenu
                        } else {
                            Action::CloseMenu
                        },
                        cx,
                    )
                })
                .ok();
        })
        .trigger(trigger)
        .content(move |_, window, cx| share_menu_items(weak_items.clone(), window, cx));
        match presence.pose {
            Some(pose) => menu.paint_transform(pose),
            None => menu,
        }
    }
}

/// Keep the tooltip available when the bar hides labels.
fn button_tip(
    label: &str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    let tip = label.to_string();
    move |window, cx| crate::widgets::tooltip(tip.clone(), window, cx)
}

/// Show the command name as a tooltip only in the icon-only layout.
fn tip_when_folded(
    button: gpui_kit::base::Button,
    shown: &str,
    label: &str,
) -> gpui_kit::base::Button {
    if shown.is_empty() {
        button.tooltip(button_tip(label))
    } else {
        button
    }
}
