//! Collection actions and the saved progress order.

use super::*;

impl View {
    /// The "收藏与进度" section.
    pub(super) fn settings_collection_cards(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<SectionCard> {
        let p = self.palette();
        let s = &self.app.settings;
        let mut cards = Vec::with_capacity(3);
        for (icon, title, desc, on, action) in [
            (
                SET_EPS_BATCH,
                theme::label("settings.collection.epsBatch"),
                theme::label("settings.collection.epsBatchDesc"),
                s.eps_batch,
                Action::ToggleEpsBatch,
            ),
            (
                SET_SUBJECT_COMPLETE,
                theme::label("settings.collection.subjectComplete"),
                theme::label("settings.collection.subjectCompleteDesc"),
                s.subject_complete,
                Action::ToggleSubjectComplete,
            ),
        ] {
            let control = switch_control(&p, on, action, window, cx);
            cards.push(self.setting_row(icon, &title, &desc, control));
        }
        let order = crate::widgets::open_select(
            crate::actions::SelectKind::ProgressOrder,
            &self.app,
            &p,
            window,
            cx,
        );
        cards.push(self.setting_row(
            SET_ORDER_BY_AIR_TIME,
            &theme::label("settings.collection.progressOrder"),
            &theme::label("settings.collection.progressOrderDesc"),
            order,
        ));
        cards
    }
}
