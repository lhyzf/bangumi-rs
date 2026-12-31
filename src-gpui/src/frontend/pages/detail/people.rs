//! The wrap grids of the detail page: character profiles and staff credits,
//! one hoverable row each.

use super::*;

/// Align name tokens on their baseline. Only add a separator for a translation. The view
/// logic supplies legal line breaks.
fn character_name_row(p: &theme::Palette, name: &str, name_cn: &str) -> Div {
    use bangumi_view_logic::person_name::{NameKind, name_row};
    let mut row = div().flex().flex_wrap().items_baseline().min_w(px(0.));
    for token in name_row(name, name_cn) {
        let (size, color) = match token.kind {
            NameKind::Original => (theme::content(), p.ink),
            NameKind::Separator => (theme::content(), p.muted),
            NameKind::Chinese => (theme::caption(), p.muted),
        };
        row = row.child(
            div()
                .flex_none()
                .text_size(size)
                .when(token.kind == NameKind::Original, |d| {
                    d.font_weight(theme::LABEL_WEIGHT)
                })
                .text_color(color)
                .child(token.text),
        );
    }
    row
}

impl View {
    /// The "角色资料" wrap grid (one row per character). The rows enter
    /// with the page's data (230 ms + 30 ms stagger, keyed by
    /// `character_id`; Argus `cpu_motion.rs:45-48`), a small stagger — a
    /// bulk arrival shows at once.
    pub(super) fn detail_characters(
        &mut self,
        characters: &[Character],
        item_w: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette();
        self.lists
            .characters
            .reset_on(self.app.episode.subject_id as u64);
        let items = characters
            .iter()
            .map(|c| (c.base.id.to_string(), c.clone()))
            .collect();
        self.lists.characters.sync(items, cx.reduce_motion());
        // Item padding provides all spacing. Keep the container gap in sync with the width
        // calculation.
        let mut row = self
            .lists
            .characters
            .container(div().flex().flex_wrap().w_full());
        for (rank, c) in characters.iter().enumerate() {
            let key = c.base.id.to_string();
            let url = c.base.url.clone();
            let entry = div()
                .id(format!("char-{}", c.base.id))
                .flex()
                .gap(px(5.))
                .w(px(item_w))
                .p(px(5.))
                .rounded(px(2.))
                .hover(move |s| s.bg(p.hover))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let effects = reduce(&mut this.app, Action::OpenAirSite(url.clone()));
                    this.run_effects(effects, cx);
                }))
                .child(portrait(&c.base.images.grid, 75.))
                .child({
                    let mut lines = div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        // Wrap names and actors, keeping the role on a single line.
                        .child(character_name_row(&p, &c.base.name, &c.name_cn))
                        .child(
                            clip_line()
                                .text_size(theme::content())
                                .text_color(p.ink)
                                .child(c.role_name.clone()),
                        );
                    // With no actors, omit the voice cast row entirely.
                    if let Some(actors) = bangumi_view_logic::character_card::actor_line(c) {
                        lines = lines.child(
                            div()
                                .min_w(px(0.))
                                .text_size(theme::content())
                                .text_color(p.ink)
                                .child(actors),
                        );
                    }
                    lines
                });
            row = row.child(self.lists.characters.item(&key, rank, entry, cx));
        }
        row
    }

    /// The "演职资料" wrap grid (one row per staff member), entering with
    /// the page's data like the character grid (keyed by `person_id`).
    pub(super) fn detail_staff(
        &mut self,
        staff: &[Person],
        item_w: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette();
        self.lists
            .staff
            .reset_on(self.app.episode.subject_id as u64);
        let items = staff
            .iter()
            .map(|s| (s.base.id.to_string(), s.clone()))
            .collect();
        self.lists.staff.sync(items, cx.reduce_motion());
        // The same butted stretch as the character row above.
        let mut row = self
            .lists
            .staff
            .container(div().flex().flex_wrap().w_full());
        for (rank, s) in staff.iter().enumerate() {
            let key = s.base.id.to_string();
            let url = s.base.url.clone();
            let entry = div()
                .id(format!("staff-{}", s.base.id))
                .flex()
                .gap(px(5.))
                .w(px(item_w))
                .p(px(5.))
                // The hover face is the template panel's own.
                .rounded(px(2.))
                .hover(move |s| s.bg(p.hover))
                // Web links again (the pointer cursor on hover).
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let effects = reduce(&mut this.app, Action::OpenAirSite(url.clone()));
                    this.run_effects(effects, cx);
                }))
                .child(portrait(&s.base.images.grid, 75.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        // Both staff names and job descriptions can wrap.
                        .child(character_name_row(&p, &s.base.name, &s.name_cn))
                        .child(
                            div()
                                .min_w(px(0.))
                                .text_size(theme::content())
                                .text_color(p.ink)
                                .child(s.jobs_desc()),
                        ),
                );
            row = row.child(self.lists.staff.item(&key, rank, entry, cx));
        }
        row
    }
}
