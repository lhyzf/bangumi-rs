//! Shared settings rows, section headings and controls. Geometry follows
//! Argus `pages/settings/cards.rs` and the numeric input follows
//! `pages/settings/language.rs`.

use super::section_rail::SectionCard;
use super::*;
use bangumi_view_logic::number_box;
use std::ops::RangeInclusive;
use std::rc::Rc;

/// Where a card's own body lines up with its title (Argus `BODY_INDENT`,
/// `pages/settings/cards.rs:11`).
const BODY_INDENT: f32 = 36.;

impl View {
    /// One settings row card: icon + title + description, control at the
    /// right. Its searchable terms are the title and description (the rail's
    /// search box matches them).
    pub(super) fn setting_row(
        &mut self,
        icon: IconName,
        title: &str,
        desc: &str,
        control: impl IntoElement,
    ) -> SectionCard {
        let element = self.setting_card(icon, title, desc, control);
        SectionCard::new(
            element.into_any_element(),
            [title.to_string(), desc.to_string()],
        )
    }

    /// [`Self::setting_row`] with several controls in one cluster (Argus
    /// `setting`, `cards.rs:130-145`).
    pub(super) fn setting_row_in(
        &mut self,
        icon: IconName,
        title: &str,
        desc: &str,
        controls: Vec<AnyElement>,
    ) -> SectionCard {
        let element = self.setting_card_in(icon, title, desc, controls);
        SectionCard::new(
            element.into_any_element(),
            [title.to_string(), desc.to_string()],
        )
    }

    /// One settings row card: icon + title + description, control at the right.
    /// Card outside a settings group (about page): never counted.
    pub(in crate::frontend::pages) fn setting_card(
        &mut self,
        icon: IconName,
        title: &str,
        desc: &str,
        control: impl IntoElement,
    ) -> Div {
        self.setting_card_in(icon, title, desc, vec![control.into_any_element()])
    }

    /// [`Self::setting_card`] with several controls in one cluster.
    pub(in crate::frontend::pages) fn setting_card_in(
        &mut self,
        icon: IconName,
        title: &str,
        desc: &str,
        controls: Vec<AnyElement>,
    ) -> Div {
        let p = self.palette();
        let lines: Vec<Div> = (!desc.is_empty())
            .then(|| {
                div()
                    .mt(px(2.))
                    .text_size(theme::caption())
                    .text_color(p.muted)
                    .child(desc.to_string())
            })
            .into_iter()
            .collect();
        self.setting_card_lines(icon, title, lines, controls)
    }

    /// [`Self::setting_row`] with a faint scope line under the description
    /// (Argus `pages/settings/ai.rs` `setting`: the desc block carries the
    /// capability boundary, `settings.ai.scope`).
    pub(super) fn setting_row_scope(
        &mut self,
        icon: IconName,
        title: &str,
        desc: &str,
        scope: &str,
        control: impl IntoElement,
    ) -> SectionCard {
        let p = self.palette();
        let lines = vec![
            div()
                .mt(px(2.))
                .text_size(theme::caption())
                .text_color(p.muted)
                .child(desc.to_string()),
            div()
                .mt(px(2.))
                .text_size(theme::caption())
                .text_color(p.faint)
                .child(scope.to_string()),
        ];
        let element = self.setting_card_lines(icon, title, lines, vec![control.into_any_element()]);
        SectionCard::new(
            element.into_any_element(),
            [title.to_string(), desc.to_string(), scope.to_string()],
        )
    }

    /// [`Self::setting_row`] with a part of its own below the title and
    /// description: text kept as it will be copied (Argus `setting_card`'s
    /// `body`, `pages/settings/cards.rs:181-200` — the AI cards' instruction
    /// and command text). The body lines up with the title (`BODY_INDENT`).
    pub(super) fn setting_row_body(
        &mut self,
        icon: IconName,
        title: &str,
        desc: &str,
        controls: Vec<AnyElement>,
        body: AnyElement,
    ) -> SectionCard {
        let p = self.palette();
        let lines: Vec<Div> = (!desc.is_empty())
            .then(|| {
                div()
                    .mt(px(2.))
                    .text_size(theme::caption())
                    .text_color(p.muted)
                    .child(desc.to_string())
            })
            .into_iter()
            .collect();
        let element = self.setting_card_lines(icon, title, lines, controls).child(
            div()
                .pt(px(10.))
                .pl(px(BODY_INDENT))
                .text_size(theme::body())
                .text_color(p.ink)
                .child(body),
        );
        SectionCard::new(
            element.into_any_element(),
            [title.to_string(), desc.to_string()],
        )
    }

    /// The card frame with its description block built by the caller
    /// (`pub(super)` so a section can style one value line itself — the
    /// 数据版本 row's secondary date).
    pub(super) fn setting_card_lines(
        &mut self,
        icon: IconName,
        title: &str,
        desc_lines: Vec<Div>,
        controls: Vec<AnyElement>,
    ) -> Div {
        let p = self.palette();
        div()
            .flex()
            .flex_col()
            .w_full()
            .px(px(16.))
            .py(px(12.))
            .rounded(px(6.))
            // Match Argus setting_frame: the translucent stroke follows the
            // backdrop even while Windows is still switching its tint.
            .bg(p.layer)
            .border_1()
            .border_color(p.stroke)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(16.))
                    .gap_y(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .flex_grow(1.)
                            .flex_basis(px(176.))
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            // A card is at least 68 high: this less its
                            // padding and border (Argus `cards.rs:203-205`).
                            .min_h(px(42.))
                            .child(
                                // The glyph stands centred in its slot
                                // (Argus `:212-219`): a bare `IconName` draws
                                // at the inherited text size and would sit
                                // off the slot's centre.
                                div()
                                    .w(px(20.))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(p.muted)
                                    .child(gpui_kit::component::Icon::new(icon).size(px(16.))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_color(p.ink).child(title.to_string()))
                                    .children(desc_lines),
                            ),
                    )
                    .when(!controls.is_empty(), |row| {
                        row.child(
                            div()
                                .max_w_full()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.))
                                .children(controls),
                        )
                    }),
            )
    }

    pub(in crate::frontend::pages) fn section_title_plain(&self, text: impl Into<String>) -> Div {
        let p = self.palette();
        div()
            .flex()
            .items_center()
            .mt(px(24.))
            .mb(px(10.))
            .text_size(theme::subtitle())
            .font_weight(theme::LABEL_WEIGHT)
            .text_color(p.ink)
            .child(text.into())
    }

    // -- number box (Argus `appearance_setting`) ----------------------------

    /// The input of a number box, kept across frames (Argus
    /// `appearance_input`, `pages/settings/language.rs:188-214`): Enter and
    /// blur parse the box text and commit it, and the box shows what
    /// committed (text that is no number shows the default again).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn number_box_input(
        &mut self,
        existing: Option<Entity<InputState>>,
        initial: &str,
        commit: fn(i64) -> Action,
        default: i64,
        range: RangeInclusive<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(input) = existing {
            return input;
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial.to_string()));
        self.subs.push(cx.subscribe_in(
            &input,
            window,
            move |this, state, event: &gpui_kit::component::input::InputEvent, window, cx| {
                if !matches!(
                    event,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                        | gpui_kit::component::input::InputEvent::Blur
                ) {
                    // Keep composition and pasted text intact; validate on
                    // commit (Argus `language.rs:196-201`).
                    return;
                }
                let text = state.read(cx).value().to_string();
                let value = number_box::parse(&text, default, range.clone());
                this.dispatch(commit(value), cx);
                let shown = value.to_string();
                if state.read(cx).value().as_ref() != shown {
                    state.update(cx, |state, cx| state.set_value(shown, window, cx));
                }
            },
        ));
        input
    }

    /// One number box (Argus `appearance_setting`'s box,
    /// `pages/settings/language.rs:77-165`): the value field with its in-box
    /// spin stepper at the right end, the unit after it and — where the
    /// setting has one — the restore-default button. The box commits on
    /// Enter and blur and on the stepper's release; ↑/↓ step and commit at
    /// once (Argus `:134-145`). `key` names the box for its element ids and
    /// hold state; `commit` is what a commit dispatches, and the box then
    /// shows the committed value (Argus `commit_appearance`) — the
    /// write-back keeps the text in step after any commit, including the
    /// reset button's.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn number_box(
        &self,
        key: &str,
        input: &Entity<InputState>,
        value: i64,
        unit: &str,
        name: &str,
        default: i64,
        range: RangeInclusive<i64>,
        commit: fn(i64) -> Action,
        reset_label: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let p = self.palette();
        let stepper_key = crate::widgets::unique_id(format!("number-box-{key}"));
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        let spinning = crate::widgets::spin::held(&stepper_key);
        // The box mirrors the committed value while it is not being edited
        // or stepped; a commit writes the text back itself.
        let shown = value.to_string();
        if !focused && !spinning && input.read(cx).value().as_ref() != shown {
            input.update(cx, |state, cx| state.set_value(shown.clone(), window, cx));
        }
        // One commit (Argus `commit_appearance`): the value applies and the
        // box shows it.
        type CommitValue = Rc<dyn Fn(&mut View, i64, &mut Window, &mut Context<View>)>;
        let commit_value: CommitValue = {
            let input = input.clone();
            Rc::new(move |this, value, window, cx| {
                this.dispatch(commit(value), cx);
                let shown = value.to_string();
                if input.read(cx).value().as_ref() != shown {
                    input.update(cx, |state, cx| state.set_value(shown, window, cx));
                }
            })
        };
        // One step of the box's text (Argus `spin_step`): the value commits
        // when the stepper is let go.
        let step_text: crate::widgets::spin::StepText = {
            let input = input.clone();
            let range = range.clone();
            Rc::new(move |_this, up, window, cx| {
                let text = input.read(cx).value().to_string();
                if let Some(next) = number_box::spin(&text, up, range.clone()) {
                    let shown = next.to_string();
                    if text != shown {
                        input.update(cx, |state, cx| state.set_value(shown, window, cx));
                    }
                }
            })
        };
        // A release of the stepper commits what the box shows (Argus
        // `spin_release`).
        let commit_box: crate::widgets::spin::CommitBox = {
            let input = input.clone();
            let commit_value = commit_value.clone();
            let range = range.clone();
            Rc::new(move |this, window, cx| {
                let text = input.read(cx).value().to_string();
                let value = number_box::parse(&text, default, range.clone());
                commit_value(this, value, window, cx);
            })
        };
        let group = SharedString::from(format!("{stepper_key}-group"));
        // The digits scale with the font; the spin button, frame padding and
        // borders, and the caret margin are fixed (Argus `language.rs:126-131`).
        let number = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .id(crate::widgets::unique_id(format!("{stepper_key}-field")))
                    .group(group.clone())
                    .relative()
                    .w(theme::body() * 2.25 + px(15. + 16. + 10.))
                    .h(theme::body() * 1.4 + px(12.))
                    .px(px(7.))
                    .flex()
                    .items_center()
                    .border_1()
                    .border_color(p.stroke)
                    .rounded(px(4.))
                    .bg(p.control_face)
                    // ↑/↓ step and commit at once (Argus `:134-145`).
                    .on_key_down({
                        let commit_value = commit_value.clone();
                        let input = input.clone();
                        let range = range.clone();
                        cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                            let up = match event.keystroke.key.as_str() {
                                "up" => true,
                                "down" => false,
                                _ => return,
                            };
                            cx.stop_propagation();
                            let text = input.read(cx).value().to_string();
                            if let Some(next) = number_box::spin(&text, up, range.clone()) {
                                commit_value(this, next, window, cx);
                            }
                        })
                    })
                    .child(
                        // The input keeps its own 32 px height: centred, its
                        // line sits where the box's text did (Argus `:137-155`).
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .child(
                                crate::widgets::input(input)
                                    .appearance(false)
                                    .px_0()
                                    .py_0()
                                    // Named, for assistive technology, by
                                    // the setting it changes.
                                    .aria_label(name),
                            ),
                    )
                    .child(crate::widgets::spin::stepper(
                        &p,
                        &stepper_key,
                        group,
                        focused || spinning,
                        input,
                        step_text,
                        commit_box,
                        cx,
                    ))
                    // 2 px focus ring in `Palette::ink` (Argus `:157-158`).
                    .when(focused, |d| {
                        d.child(crate::widgets::focus_ring(p.ink, px(1.)))
                    }),
            )
            .child(div().text_color(p.ink).child(unit.to_string()))
            .into_any_element();
        let mut controls = vec![number];
        if let Some(reset_label) = reset_label {
            // "恢复默认" (Argus `:161-170`): plain, inert at the default,
            // and its commit shows the default in the box at once.
            let reset = flat_button(&p, reset_label)
                .inert(value == default)
                .build_with(
                    crate::widgets::unique_id(format!("{stepper_key}-reset")),
                    cx,
                )
                .on_click({
                    let commit_value = commit_value.clone();
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        commit_value(this, default, window, cx);
                    })
                });
            controls.push(reset.into_any_element());
        }
        controls
    }
}
