//! On a progress card, typing and arrow keys edit drafts. Enter and blur preserve them.
//! Update submits both counters together. The separate increment action sends one counter
//! immediately and coalesces pending changes.
//! On the chapter page, Enter and steppers change local counters. An unfocused input
//! mirrors the committed counter before GPUI delivers blur. Update sends both counters.
//! Drafts belong to a navigation slot. Both dispatch and the field builder check for slot
//! changes because some transitions bypass dispatch.

use super::*;
use bangumi_view_logic::number_box;
use gpui_kit::component::input::{InputEvent, InputState};
use std::rc::Rc;

/// The local counter write that carries one value into the item: `true` is
/// Chap., `false` Vol. (`Action::MarkNextChap`/`MarkNextVol` set the
/// counter and notify; the request itself is `Action::UpdateBook`, which
/// gathers both through `App::book_counters`).
fn count_action(subject_id: i64, is_chap: bool, value: i64) -> Action {
    if is_chap {
        Action::MarkNextChap(subject_id, value)
    } else {
        Action::MarkNextVol(subject_id, value)
    }
}

impl View {
    /// The committed value of one counter, through the one read rule of
    /// [`App::book_counters`](crate::state::App::book_counters) — the
    /// progress card's item first, the book chapter page's counters as the
    /// stand-in, 0 where neither store knows the subject.
    pub(in crate::frontend::pages) fn book_count_value(
        &self,
        subject_id: i64,
        is_chap: bool,
    ) -> i64 {
        let (chap, vol) = self.app.book_counters(subject_id).unwrap_or((0, 0));
        if is_chap { chap } else { vol }
    }

    /// The input state of one book counter, kept across frames in
    /// [`View::book_count_inputs`](crate::frontend::View::book_count_inputs)
    /// under `(subject_id, is_chap)`. `commit_on_edit` picks the surface's
    /// commit timing (the module doc): the stepper box subscribes the
    /// TwoWay write-back, the draft box keeps its text to itself.
    fn book_count_input(
        &mut self,
        subject_id: i64,
        is_chap: bool,
        value: i64,
        commit_on_edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        // Catch page transitions that bypassed dispatch before reusing a draft.
        self.sync_book_count_drafts();
        if let Some(input) = self.book_count_inputs.get(&(subject_id, is_chap)) {
            return input.clone();
        }
        // The instance this field is built for: a blur that arrives after the
        // nav slot has moved on is a discard, not a commit.
        let instance = self.app.nav.current_slot();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()));
        if commit_on_edit {
            // Enter commits locally. Blur normally sees the mirrored value.
            self.subs.push(cx.subscribe_in(
                &input,
                window,
                move |this, state, event: &InputEvent, window, cx| {
                    if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        // Keep composition and pasted text intact; validate
                        // on commit.
                        return;
                    }
                    // Ignore late blur events from a previous page regardless of frame order.
                    if matches!(event, InputEvent::Blur) && this.app.nav.current_slot() != instance
                    {
                        return;
                    }
                    let text = state.read(cx).value().to_string();
                    let fallback = this.book_count_value(subject_id, is_chap);
                    let value = number_box::parse(&text, fallback, 0..=i64::MAX);
                    this.dispatch(count_action(subject_id, is_chap, value), cx);
                    let shown = value.to_string();
                    if state.read(cx).value().as_ref() != shown {
                        state.update(cx, |state, cx| state.set_value(shown, window, cx));
                    }
                },
            ));
        }
        self.book_count_inputs
            .insert((subject_id, is_chap), input.clone());
        input
    }

    /// The same text engine serves the compact card and the chapter page with its optional
    /// stepper.
    // Argus-shaped builder signature; a param struct would only obscure it.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::frontend::pages) fn book_count_field(
        &mut self,
        subject_id: i64,
        is_chap: bool,
        value: i64,
        width: Pixels,
        text_size: Pixels,
        stepper: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette();
        let input = self.book_count_input(subject_id, is_chap, value, stepper, window, cx);
        // The stepper's hold state key — shared by its mirror guard and the
        // stepper itself (`unique_id` keeps one mount point on one id).
        let stepper_key = stepper
            .then(|| crate::widgets::unique_id(format!("book-stepper-{subject_id}-{is_chap}")));
        if stepper {
            // The box mirrors the committed counter while it is not being
            // edited (the settings number box's write-back rule) — and not
            // while its stepper is held either, where the write-back would
            // fight the repeat (pages/episode/book.rs's guard).
            let focused = input.read(cx).focus_handle(cx).is_focused(window);
            let held = stepper_key
                .as_deref()
                .is_some_and(crate::widgets::spin::held);
            let shown = value.to_string();
            if !focused && !held && input.read(cx).value().as_ref() != shown {
                input.update(cx, |state, cx| state.set_value(shown.clone(), window, cx));
            }
        }
        let name = if is_chap { "Chap." } else { "Vol." };
        let field = div()
            .id(crate::widgets::unique_id(format!(
                "book-count-{subject_id}-{is_chap}"
            )))
            .flex()
            .items_center()
            .flex_none()
            .w(width)
            .h(px(26.))
            .rounded(px(3.))
            .border_1()
            .border_color(p.stroke)
            .bg(p.control_face)
            .px(px(6.))
            .text_color(p.ink)
            // The press and the click belong to the field; a clickable
            // card under it keeps its navigation for clicks outside the box.
            .swallow()
            .on_click(|_, _, cx| cx.stop_propagation())
            // ↑/↓ step like a NumberBox's arrow keys — the draft box steps
            // its text only, the stepper box lands the step in the local
            // counter at once.
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let up = match event.keystroke.key.as_str() {
                    "up" => true,
                    "down" => false,
                    _ => return,
                };
                cx.stop_propagation();
                if let Some(next) = this.book_count_step(subject_id, is_chap, up, window, cx)
                    && stepper
                {
                    this.dispatch(count_action(subject_id, is_chap, next), cx);
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        crate::widgets::input(&input)
                            .appearance(false)
                            .text_size(text_size)
                            .px_0()
                            .py_0()
                            .aria_label(name),
                    ),
            );
        if stepper {
            // Apply each step immediately so release preserves the displayed value.
            let step_text: crate::widgets::spin::StepText = {
                Rc::new(move |this, up, window, cx| {
                    if let Some(next) = this.book_count_step(subject_id, is_chap, up, window, cx) {
                        this.dispatch(count_action(subject_id, is_chap, next), cx);
                    }
                })
            };
            let commit_box: crate::widgets::spin::CommitBox = {
                let input = input.clone();
                Rc::new(move |this, window, cx| {
                    let text = input.read(cx).value().to_string();
                    let fallback = this.book_count_value(subject_id, is_chap);
                    let value = number_box::parse(&text, fallback, 0..=i64::MAX);
                    this.dispatch(count_action(subject_id, is_chap, value), cx);
                    let shown = value.to_string();
                    if input.read(cx).value().as_ref() != shown {
                        input.update(cx, |state, cx| state.set_value(shown, window, cx));
                    }
                })
            };
            let key = stepper_key.unwrap_or_default();
            let group = SharedString::from(format!("{key}-group"));
            field.child(crate::widgets::spin::stepper(
                &p, &key, group, true, &input, step_text, commit_box, cx,
            ))
        } else {
            field
        }
    }

    /// One step of a counter's text — the `+` button, the field's ↑/↓ keys
    /// and the stepper all land here: the box text moves one notch (the
    /// `number_box::spin` NumberBox semantics) and the stepped value comes
    /// back for the caller to commit or to leave as a draft.
    pub(in crate::frontend::pages) fn book_count_step(
        &mut self,
        subject_id: i64,
        is_chap: bool,
        up: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<i64> {
        let input = self
            .book_count_inputs
            .get(&(subject_id, is_chap))
            .cloned()?;
        let text = input.read(cx).value().to_string();
        let next = number_box::spin(&text, up, 0..=i64::MAX)?;
        let shown = next.to_string();
        if text != shown {
            input.update(cx, |state, cx| state.set_value(shown, window, cx));
        }
        Some(next)
    }

    /// Send a single increment. The reducer queues another write if a request is in flight.
    pub(in crate::frontend::pages) fn book_count_mark(
        &mut self,
        subject_id: i64,
        is_chap: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(next) = self.book_count_step(subject_id, is_chap, true, window, cx) {
            self.dispatch(count_action(subject_id, is_chap, next), cx);
            self.dispatch(Action::UpdateBook(subject_id), cx);
        }
    }

    /// Consume both drafts before sending a single [`Action::UpdateBook`] request.
    pub(in crate::frontend::pages) fn book_count_commit(
        &mut self,
        subject_id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for is_chap in [true, false] {
            let current = self.book_count_value(subject_id, is_chap);
            let text = self
                .book_count_inputs
                .get(&(subject_id, is_chap))
                .map(|input| input.read(cx).value().to_string());
            // Clamp to zero and keep the current counter for invalid text.
            let value = number_box::parse(text.as_deref().unwrap_or(""), current, 0..=i64::MAX);
            self.dispatch(count_action(subject_id, is_chap, value), cx);
            if let Some(input) = self.book_count_inputs.get(&(subject_id, is_chap)) {
                let shown = value.to_string();
                if input.read(cx).value().as_ref() != shown {
                    input.update(cx, |state, cx| state.set_value(shown, window, cx));
                }
            }
        }
        self.dispatch(Action::UpdateBook(subject_id), cx);
    }
}
