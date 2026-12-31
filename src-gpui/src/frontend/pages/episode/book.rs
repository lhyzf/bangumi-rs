//! Book progress editor. The custom frame aligns chapter and volume fields with the
//! progress card until Argus provides a shared edit card.
//! Enter and stepper actions update local counters. Update submits both together. See
//! pages/progress/input.rs for blur handling.

use super::*;
use bangumi_view_logic::watch::count_string;

/// The width the stepper takes at the box's right end (`widgets/spin.rs`):
/// the rows' field column keeps it inside its measured width so the `/ n`
/// column still lines up.
const STEPPER_W: f32 = 15.;

impl View {
    /// Books use the progress editor in place of episode tiles.
    pub(super) fn book_chapter_content(
        &mut self,
        subject: &SubjectLarge,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let subject_id = self.app.episode.subject_id;
        // The counters read through the one rule of `App::book_counters` —
        // the same numbers the 更新 button submits.
        let chap = self.book_count_value(subject_id, true);
        let vol = self.book_count_value(subject_id, false);
        // Show an unknown total as two question marks.
        let chap_total = count_string(subject.eps_count);
        let vol_total = count_string(subject.vols_count);
        // Match the progress card's broadcast color.
        let ep_line = if self.app.episode.ep_pink {
            p.accent
        } else {
            p.ep_gray
        };

        // Measure labels and totals across both rows so changing a counter never moves its
        // column.
        let body = theme::body();
        let label_w = f32::from(theme::text_width("Chap.", body, window, cx))
            .max(f32::from(theme::text_width("Vol.", body, window, cx)));
        let count_w = f32::from(theme::figures_width(
            &format!("8{chap_total}"),
            body,
            window,
            cx,
        ))
        .max(f32::from(theme::figures_width(
            &format!("8{vol_total}"),
            body,
            window,
            cx,
        )))
        .max(52.)
            + STEPPER_W;
        let slash_w = f32::from(theme::text_width(
            &format!("/ {chap_total}"),
            body,
            window,
            cx,
        ))
        .max(f32::from(theme::text_width(
            &format!("/ {vol_total}"),
            body,
            window,
            cx,
        )));

        // Labels and totals inherit the broadcast color while editors keep their default
        // text color.
        let mut rows = div().flex().flex_col().gap(px(10.));
        for (is_chap, label, value, total) in [
            (true, "Chap.", chap, chap_total.clone()),
            (false, "Vol.", vol, vol_total.clone()),
        ] {
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(body)
                    .text_color(ep_line)
                    .child(
                        div()
                            .flex_none()
                            .w(px(label_w))
                            .whitespace_nowrap()
                            .child(label),
                    )
                    .child(self.book_count_field(
                        subject_id,
                        is_chap,
                        value,
                        px(count_w),
                        body,
                        true,
                        window,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_none()
                            .w(px(slash_w))
                            .whitespace_nowrap()
                            .child(format!("/ {total}")),
                    ),
            );
        }

        // Keep the spinner inside the button while the update is pending.
        let updating = self.app.book_pushing.contains(&subject_id);
        let update_btn = if updating {
            pink_button(&p, "")
                .inert(true)
                .build_with(
                    crate::widgets::unique_id(format!("book-update-busy-{subject_id}")),
                    cx,
                )
                .child(crate::widgets::card_spinner(false))
        } else {
            pink_button(&p, theme::label("pages.progress.update"))
                .dispatch_on(Action::UpdateBook(subject_id), cx)
        };

        let edit_card = div()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(2.))
            .bg(p.control_face)
            .border_1()
            .border_color(p.card_border)
            .p(px(16.))
            .gap(px(12.))
            .child(rows)
            // The divider band (卡片面/分隔/组头 vocabulary): the action row
            // below it is the 更新 button's own band.
            .child(div().w_full().h(px(1.)).bg(p.card_border))
            .child(
                div()
                    .flex()
                    .items_center()
                    // Keep the action aligned with the leading edge of the counter grid.
                    .justify_start()
                    .w_full()
                    // The primary action of the page, below the counters at
                    // the card face's start.
                    .child(update_btn),
            );

        div()
            .flex()
            .flex_col()
            .w_full()
            .child(episode_group_head(
                &p,
                theme::label("pages.episode.readingProgress"),
            ))
            .child(div().mt(px(6.)).child(edit_card))
            .into_any_element()
    }
}
