//! Popover content: scrim, dialog panel, episode panel, share menu.

use super::*;
use bangumi_view_logic::domain;
use bangumi_view_logic::layout as vlayout;
use bangumi_view_logic::menu_layout;

// ---------------------------------------------------------------------------
// Episode panel (component popover content)
// ---------------------------------------------------------------------------

/// A neutral trigger wrapper: the component `Popover` wants a `Selectable`
/// trigger, while the open state is ours (`Popover::open`), so selection is
/// a no-op and the tile renders exactly as built.
pub struct PopoverTrigger(pub AnyElement);

impl gpui_kit::base::Selectable for PopoverTrigger {
    fn selected(self, _selected: bool) -> Self {
        self
    }

    fn is_selected(&self) -> bool {
        false
    }
}

impl IntoElement for PopoverTrigger {
    type Element = AnyElement;

    fn into_element(self) -> Self::Element {
        self.0
    }
}

/// The padding beside a quiet button label in the status row — the choice
/// control's 10 px a side, the bar's own segment rule.
const QUIET_BUTTON_PAD: f32 = 20.;

/// Minimum target width for a quiet text button.
const QUIET_BUTTON_MIN: f32 = 40.;

/// The gap between the status bar and the quiet 撤销 button beside it.
const REVOKE_GAP: f32 = 8.;

/// Size Undo to its label and padding with a floor of [`QUIET_BUTTON_MIN`].
fn quiet_button_width(label: &str, window: &Window, cx: &gpui_kit::App) -> f32 {
    let text = theme::label_width(label, theme::body(), window, cx).as_f32();
    (text + QUIET_BUTTON_PAD).ceil().max(QUIET_BUTTON_MIN)
}

/// Render episode information in the tile popover. Status actions require a signed-in
/// session.
pub fn episode_panel_body(
    ep: &EpisodeForSort,
    loading: bool,
    logged_in: bool,
    avail: f32,
    view: gpui_kit::WeakEntity<View>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Div {
    let p = crate::theme::palette();
    let ep = ep.clone();
    let current = ep.ep_status;
    // Offer the batch action before a status is chosen. Keep Undo separate from the status
    // segments.
    let segments: Vec<StatusSegment> = if current == EpStatusType::Remove {
        vec![
            StatusSegment {
                label: theme::label(domain::ep_status_key(EpStatusType::Watched)),
                action: Action::SetEpStatus(ep.id, EpStatusType::Watched),
                color: ep_status_color(&p, EpStatusType::Watched),
                selected: false,
            },
            StatusSegment {
                label: theme::label("pages.episode.markUpToHere"),
                action: Action::BatchSeen(ep.id),
                color: ep_status_color(&p, EpStatusType::Watched),
                selected: false,
            },
            StatusSegment {
                label: theme::label(domain::ep_status_key(EpStatusType::Queue)),
                action: Action::SetEpStatus(ep.id, EpStatusType::Queue),
                color: ep_status_color(&p, EpStatusType::Queue),
                selected: false,
            },
            StatusSegment {
                label: theme::label(domain::ep_status_key(EpStatusType::Drop)),
                action: Action::SetEpStatus(ep.id, EpStatusType::Drop),
                color: ep_status_color(&p, EpStatusType::Drop),
                selected: false,
            },
        ]
    } else {
        vec![
            StatusSegment {
                label: theme::label(domain::ep_status_key(EpStatusType::Watched)),
                action: Action::SetEpStatus(ep.id, EpStatusType::Watched),
                color: ep_status_color(&p, EpStatusType::Watched),
                selected: current == EpStatusType::Watched,
            },
            StatusSegment {
                label: theme::label(domain::ep_status_key(EpStatusType::Queue)),
                action: Action::SetEpStatus(ep.id, EpStatusType::Queue),
                color: ep_status_color(&p, EpStatusType::Queue),
                selected: current == EpStatusType::Queue,
            },
            StatusSegment {
                label: theme::label(domain::ep_status_key(EpStatusType::Drop)),
                action: Action::SetEpStatus(ep.id, EpStatusType::Drop),
                color: ep_status_color(&p, EpStatusType::Drop),
                selected: current == EpStatusType::Drop,
            },
        ]
    };
    let revoke_label = theme::label(domain::ep_status_key(EpStatusType::Remove));

    // The rows, built once: their measured widths pick the content-sized
    // panel width below and the very same strings draw after it (量宽公式
    // 同 `menu_layout::measure` 的先例 — 测量与绘制共用一份文案).
    let title_text = format!("ep.{} {}", trim_sort(ep.sort), ep.display_name());
    let name_cn_row = (!ep.name_cn.is_empty())
        .then(|| bangumi_core::tr!("pages.episode.info.nameCn", value = ep.name_cn.clone()));
    let airdate_row = bangumi_core::tr!("pages.episode.info.airDate", value = ep.airdate.clone());
    let duration_row =
        bangumi_core::tr!("pages.episode.info.duration", value = ep.duration.clone());
    let discuss_row = bangumi_core::tr!("pages.episode.discussion", count = ep.comment);

    // The natural content width: every row at its own face, plus the root's
    // 4 px padding a side. A guest's panel never reserves the status row.
    let body_font = theme::body();
    let mut widest = theme::label_width(&title_text, theme::subtitle(), window, cx).as_f32();
    for row in [&airdate_row, &duration_row, &discuss_row] {
        widest = widest.max(f32::from(theme::text_width(row, body_font, window, cx)));
    }
    if let Some(name_cn) = &name_cn_row {
        widest = widest.max(f32::from(theme::text_width(name_cn, body_font, window, cx)));
    }
    if logged_in {
        let mut status_w = status_segmented_fit_width_of(&segments, window, cx);
        if current != EpStatusType::Remove {
            status_w += REVOKE_GAP + quiet_button_width(&revoke_label, window, cx);
        }
        widest = widest.max(status_w);
    }
    let panel_w = vlayout::episode_panel_width(8. + widest, avail);

    // Fit the labels first, then split the available width evenly. Reserve Undo only for a
    // saved status.
    let inner_w = panel_w - 8.;
    let mut status_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(REVOKE_GAP))
        .child(status_segmented_fit_capped(
            "ep",
            &segments,
            inner_w,
            !loading,
            view.clone(),
            window,
            cx,
        ));
    // Offer undo only for an episode with a status.
    if current != EpStatusType::Remove {
        let view = view.clone();
        let ep_id = ep.id;
        status_row = status_row.child(
            div()
                .id("ep-revoke")
                .flex()
                .items_center()
                .justify_center()
                .w(px(quiet_button_width(&revoke_label, window, cx)))
                .h(px(30.))
                .rounded(px(5.))
                .text_size(theme::body())
                .font_weight(theme::LABEL_WEIGHT)
                .text_color(p.muted)
                .hover(move |s| s.bg(p.hover).text_color(p.ink))
                .when(!loading, |d| {
                    d.on_click(move |_, _, cx: &mut gpui_kit::App| {
                        cx.stop_propagation();
                        view.update(cx, |this, cx| {
                            this.dispatch(Action::SetEpStatus(ep_id, EpStatusType::Remove), cx)
                        })
                        .ok();
                    })
                })
                .child(revoke_label.clone()),
        );
    }
    // While a save is in flight the bar dims under a spinner and ignores
    // presses; it springs back when the job lands (`EpisodePop::loading`).
    let status_row = if loading {
        div().relative().child(status_row.opacity(0.35)).child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .swallow()
                .child(gpui_kit::component::spinner::Spinner::new()),
        )
    } else {
        div().relative().child(status_row)
    };

    let url = ep.url.clone();
    let mut body = div().w(px(panel_w)).flex().flex_col().p(px(4.)).child(
        div()
            .text_size(theme::subtitle())
            .font_weight(theme::LABEL_WEIGHT)
            .text_color(p.accent)
            .child(title_text),
    );
    // Hide the rule and the status row together for guests.
    if logged_in {
        body = body
            .child(div().w_full().h(px(1.)).bg(p.card_border).mt(px(10.)))
            .child(status_row.mt(px(10.)));
    }
    body = body
        .child(div().w_full().h(px(1.)).bg(p.card_border).mt(px(10.)))
        .child({
            let mut info = div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .mt(px(10.))
                .text_size(body_font)
                .text_color(p.ink);
            // Only show the translation row for a supplied translation. The title already
            // carries the fallback.
            if let Some(name_cn) = name_cn_row {
                info = info.child(name_cn);
            }
            info.child(airdate_row).child(duration_row)
        })
        .child(div().w_full().h(px(1.)).bg(p.card_border).mt(px(10.)))
        .child({
            let view = view.clone();
            div()
                .id(("ep-discuss", ep.id as usize))
                .mt(px(10.))
                .text_size(body_font)
                .text_color(p.danger)
                .hover(move |s| s.text_color(p.accent))
                // The discussion link jumps to the site page (the
                // discussion link is a hyperlink and takes the pointer cursor).
                .cursor_pointer()
                .on_click(move |_, _, cx: &mut gpui_kit::App| {
                    cx.stop_propagation();
                    view.update(cx, |this, cx| {
                        this.dispatch(Action::OpenAirSite(url.clone()), cx)
                    })
                    .ok();
                })
                .child(discuss_row)
        });
    body
}

/// Share actions use the same row geometry and width measurement as other menus.
pub fn share_menu_items(
    view: gpui_kit::WeakEntity<View>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Div {
    let p = crate::theme::palette();
    let mut items = vec![
        (
            theme::label("pages.episode.share.copyLink"),
            Action::ShareLink,
        ),
        (
            theme::label("pages.episode.share.copySubjectId"),
            Action::CopySubjectId,
        ),
    ];
    // Offer the subject link through the share panel when supported.
    if crate::app::share_available() {
        items.push((
            theme::label("pages.episode.share.openOther"),
            Action::ShareOther,
        ));
    }
    // Size the panel the way `popup_menu` does (Argus `menus.rs:343-368`):
    // measure every row at the menu's own 13 px text and take the widest,
    // floor-clamped to MIN 120. The share rows carry no icon, hint, detail
    // or children. The face border and the 4 px inset live on the popover
    // content root, so the column takes what remains of that measured width.
    let body = theme::body();
    let rows: Vec<menu_layout::Row> = items
        .iter()
        .map(|(label, _)| menu_layout::Row {
            separator: false,
            label_w: f32::from(theme::text_width(label, body, window, cx).ceil()),
            hint_w: None,
            detail_w: None,
            has_children: false,
            glyph: false,
        })
        .collect();
    let metrics = menu_layout::measure(&rows, None);
    let inner_w = metrics.width - 2. * (menu_layout::INSET + menu_layout::FACE_BORDER);
    let mut col = div()
        .flex()
        .flex_col()
        .w(px(inner_w))
        .text_size(body)
        .line_height(theme::line_height())
        .text_color(p.ink)
        .whitespace_nowrap();
    for (index, (label, action)) in items.into_iter().enumerate() {
        col = col.child(menu_item(
            ("share-item", index),
            label,
            action,
            view.clone(),
        ));
    }
    col
}
