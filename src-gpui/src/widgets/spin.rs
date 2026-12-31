//! Numeric steppers follow Argus `pages/settings/language.rs` and
//! `scrollbar.rs`. Step on press, wait 250 ms, then repeat every 50 ms.
//! Book progress buttons commit once per click and do not use this timer.
//!
//! Capture release at the window so dragging outside cannot leave a repeat
//! running. Key press state by control ID across listener registration on
//! successive paints. Replace this implementation when Kit provides both
//! hold-to-repeat and a custom stepper face.

use super::*;
use crate::assets;
use gpui_kit::component::input::InputState;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// When a held spin button starts repeating (Argus `scrollbar.rs:15-16`).
pub const REPEAT_DELAY: Duration =
    Duration::from_millis(bangumi_view_logic::number_box::REPEAT_DELAY_MS);
/// The interval between repeats once it starts.
pub const REPEAT_INTERVAL: Duration =
    Duration::from_millis(bangumi_view_logic::number_box::REPEAT_INTERVAL_MS);

/// One step of a number box's text in `up`'s direction (the box shows it;
/// the value commits on release). Wired by `pages/settings/cards.rs`.
pub type StepText = Rc<dyn Fn(&mut View, bool, &mut Window, &mut Context<View>)>;
/// Commits what a number box shows: parse, apply and show the result
/// (Argus `commit_appearance`).
pub type CommitBox = Rc<dyn Fn(&mut View, &mut Window, &mut Context<View>)>;

/// What a held spin button is doing, kept across frames (Argus
/// `widgets.rs:146-155` `Spin`: the half under the pointer, the repeat).
#[derive(Default, Clone, Copy)]
struct Hold {
    /// The press in flight: a new press or a release retires its repeat.
    session: u32,
    /// Steps again while it stays held.
    held: bool,
    /// The half under the pointer while held (`Some(up)`), `None` off the
    /// button — held but stepping nothing (Argus `Spin::over`).
    over: Option<bool>,
    /// The half the pointer rests on, for the lit arrow (Argus `spin_hover`).
    hover: Option<bool>,
    /// The button's bounds in window px, stashed at paint for the
    /// window-level tracking (the scrollbar's `gutter_top` precedent).
    bounds: [f32; 4],
}

thread_local! {
    static HOLD: RefCell<HashMap<String, Hold>> = RefCell::new(HashMap::new());
}

/// Whether the spin button of `key` is held down (its box shows the stepper
/// without hover then — Argus `appearance_setting`'s `held`).
pub fn held(key: &str) -> bool {
    HOLD.with(|h| h.borrow().get(key).is_some_and(|h| h.held))
}

/// Starts a hold on `key` and retires the repeat of any press before it.
fn begin(key: &str, over: Option<bool>) -> u32 {
    HOLD.with(|h| {
        let mut h = h.borrow_mut();
        let state = h.entry(key.to_owned()).or_default();
        state.session = state.session.wrapping_add(1);
        state.held = true;
        state.over = over;
        state.session
    })
}

/// Ends the hold on `key`, if any: the repeat stops and `release` runs once,
/// wherever the button was let go (Argus `spin_release` — the box commits
/// what it shows). The caller's window is passed in, as Argus's
/// `spin_track`/`spin_release` do: `update_in` cannot find the window from
/// an event handler's `App` alone.
fn end(
    key: &str,
    release: Option<&CommitBox>,
    view: &gpui_kit::WeakEntity<View>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let was_held = HOLD.with(|h| {
        h.borrow_mut().get_mut(key).map(|state| {
            let was = state.held;
            state.held = false;
            state.session = state.session.wrapping_add(1);
            state.over = None;
            was
        })
    });
    if was_held == Some(true)
        && let Some(release) = release
    {
        let _ = view.update(cx, |this, cx| release(this, window, cx));
    }
}

/// The repeat of a press on `key`: `step` at every repeat of Blink's
/// autoscroll timer, counted from `started` (Argus `spin_press`: the timer
/// fires on the system tick, so waiting the interval after each step would
/// drift to 62.5 ms). While the pointer is off the button (`over == None`)
/// the schedule keeps its place but steps nothing, as Argus does.
fn repeat(
    key: &str,
    session: u32,
    started: Instant,
    step: StepText,
    cx: &mut Context<View>,
    window: &mut Window,
) {
    let key = key.to_owned();
    let view = cx.entity().downgrade();
    cx.spawn_in(window, async move |_, cx| {
        for round in 0u32.. {
            let due = started + bangumi_view_logic::number_box::repeat_due(round);
            let wait = due.saturating_duration_since(Instant::now());
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let (held_now, over) = HOLD.with(|h| {
                h.borrow()
                    .get(&key)
                    .map(|h| (h.held && h.session == session, h.over))
                    .unwrap_or((false, None))
            });
            if !held_now {
                break;
            }
            if let Some(up) = over
                && view
                    .update_in(cx, |this, window, cx| step(this, up, window, cx))
                    .is_err()
            {
                break;
            }
        }
    })
    .detach();
}

/// The window-level end of a hold: any release or a move without the button
/// down ends it (Argus `language.rs:322-352` `track`), wherever the pointer
/// is. Mounted always; it acts only while this control holds state.
fn track_release(
    key: &str,
    release: &CommitBox,
    cx: &mut Context<View>,
    place: impl Fn(&str, [f32; 4]) + 'static,
) -> gpui_kit::Canvas<()> {
    let key = key.to_owned();
    let release = release.clone();
    let view = cx.entity().downgrade();
    let view_up = cx.entity().downgrade();
    let release_up = release.clone();
    let key_up = key.clone();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let placed = [
                bounds.origin.x.as_f32(),
                bounds.origin.y.as_f32(),
                bounds.size.width.as_f32(),
                bounds.size.height.as_f32(),
            ];
            place(&key, placed);
            let move_key = key.clone();
            let move_release = release.clone();
            let move_view = view.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let held = HOLD.with(|h| h.borrow().get(&move_key).map(|h| (h.held, h.bounds)));
                let Some((true, b)) = held else {
                    return;
                };
                if event.pressed_button != Some(MouseButton::Left) {
                    // The press got lost (the pointer moving with no button
                    // down): the hold ends wherever the button was let go.
                    end(&move_key, Some(&move_release), &move_view, window, cx);
                    return;
                }
                let x = event.position.x.as_f32();
                let y = event.position.y.as_f32();
                let inside = x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3];
                let over =
                    inside.then(|| bangumi_view_logic::number_box::over_up_half(y - b[1], b[3]));
                HOLD.with(|h| {
                    if let Some(state) = h.borrow_mut().get_mut(&move_key) {
                        state.over = over;
                    }
                });
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                    return;
                }
                end(&key_up, Some(&release_up), &view_up, window, cx);
            });
        },
    )
}

/// One spin button (`+` / `−`) dispatching `action`: a small square face
/// whose press steps once and whose hold keeps stepping (the Argus `Spin`
/// construct; the progress card's book counters now use the plain click
/// button of `pages/progress/card.rs::step_button` instead). A release
/// anywhere ends the hold (see the module doc).
pub fn spin_button(
    p: &Palette,
    action: Action,
    glyph: IconName,
    label: &str,
    cx: &mut Context<View>,
) -> gpui_kit::base::Button {
    let tap = action.clone();
    spin_button_with(
        p,
        glyph,
        label,
        move |this, _, cx| this.dispatch(tap.clone(), cx),
        cx,
    )
}

/// One spin button whose press runs `tap` and whose hold repeats it on
/// Blink's autoscroll timer while the pointer stays on the button (Argus
/// `Spin::over`: off the button the schedule holds its place and steps
/// nothing). A release anywhere ends the hold: `tap` decides what each step
/// commits (the counters dispatch their action per step).
pub fn spin_button_with(
    p: &Palette,
    glyph: IconName,
    label: &str,
    tap: impl Fn(&mut View, &mut Window, &mut Context<View>) + 'static,
    cx: &mut Context<View>,
) -> gpui_kit::base::Button {
    let id = super::unique_id(format!("spin-{glyph:?}-{label}"));
    let key = id.clone();
    let tap = Rc::new(tap);
    let release: CommitBox = Rc::new(|_, _, _| {});
    let press_tap = tap.clone();
    let press_key = key.clone();
    let pressed = cx.listener(move |this, _, window, cx| {
        // A spin button inside a card must not press the card.
        cx.stop_propagation();
        press_tap(this, window, cx);
        let session = begin(&press_key, Some(true));
        let step: StepText = {
            let tap = press_tap.clone();
            Rc::new(move |this, _, window, cx| tap(this, window, cx))
        };
        repeat(&press_key, session, Instant::now(), step, cx, window);
        cx.notify();
    });
    let track = track_release(&key, &release, cx, |key, bounds| {
        HOLD.with(|h| {
            if let Some(state) = h.borrow_mut().get_mut(key) {
                state.bounds = bounds;
            }
        });
    });
    let (face, arrow) = (p.spin_face, p.spin_arrow);
    let hover_arrow = p.spin_arrow_hover;
    gpui_kit::base::Button::new(id)
        .relative()
        .w(px(24.))
        .h(px(24.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(p.stroke)
        .bg(face)
        .text_color(arrow)
        .hover(move |s| s.text_color(hover_arrow))
        .active(move |s| s.bg(p.press))
        .child(control_edge(p))
        // The glyph is an icon at its fixed slot size: a bare `IconName`
        // renders at the inherited text size and would not sit centred.
        .child(gpui_kit::component::Icon::new(glyph).size(px(14.)))
        .accessibility_label(label)
        .on_mouse_down(MouseButton::Left, pressed)
        .child(track)
}

/// One half of a number box's stepper: its 15 × 9 arrow — lit while the
/// pointer rests on the half — and its press, which takes focus, steps the
/// box once and repeats while held (Argus `language.rs:242-317`).
fn half_button(
    key: &str,
    up: bool,
    p: &Palette,
    input: &Entity<InputState>,
    step: &StepText,
    cx: &mut Context<View>,
) -> Stateful<Div> {
    let hover_key = key.to_owned();
    let paint_key = key.to_owned();
    let press_key = key.to_owned();
    let press_step = step.clone();
    let press_input = input.clone();
    let face = p.spin_arrow;
    let lit_face = p.spin_arrow_hover;
    div()
        .id(format!("{key}-{}", if up { "up" } else { "down" }))
        .relative()
        .flex_1()
        .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
            HOLD.with(|h| {
                if let Some(state) = h.borrow_mut().get_mut(&hover_key) {
                    state.hover = hovered.then_some(up);
                }
            });
            let _ = (this, window);
            cx.notify();
        }))
        .child(
            // The 15 × 9 arrow in the middle of the half, on whole device
            // pixels (Argus `language.rs:273-292`).
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    let lit = HOLD.with(|h| {
                        h.borrow()
                            .get(&paint_key)
                            .is_some_and(|h| h.hover == Some(up))
                    });
                    let color = if lit { lit_face } else { face };
                    let scale = window.scale_factor();
                    let Some(arrow) = assets::spin_arrow(up, color, scale, cx) else {
                        return;
                    };
                    let centre = bounds.center();
                    let (x, y) = bangumi_view_logic::number_box::arrow_origin(
                        (centre.x.as_f32(), centre.y.as_f32()),
                        scale,
                    );
                    let slot = Bounds::new(
                        point(px(x), px(y)),
                        size(
                            px(bangumi_view_logic::number_box::ARROW_W),
                            px(bangumi_view_logic::number_box::ARROW_H),
                        ),
                    );
                    let _ = window.paint_image(
                        slot,
                        slot,
                        gpui_kit::Corners::default(),
                        arrow,
                        0,
                        false,
                    );
                },
            )
            .absolute()
            .size_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                // The box takes focus and steps once (Argus `spin_press`),
                // then keeps stepping while the button is held.
                press_input.update(cx, |state, cx| state.focus(window, cx));
                press_step(this, up, window, cx);
                let session = begin(&press_key, Some(up));
                repeat(
                    &press_key,
                    session,
                    Instant::now(),
                    press_step.clone(),
                    cx,
                    window,
                );
                cx.notify();
            }),
        )
}

/// A number box's spin button: 15 px wide at the end of the box's text, its
/// two halves stepping up and down (Argus `language.rs:241-372`). It shows
/// while the box is pointed at or focused, the arrow under the pointer lit
/// (`spin-arrow-hover`); held, it steps once, again after [`REPEAT_DELAY`],
/// and then every [`REPEAT_INTERVAL`], and the box commits on release.
///
/// `key` names the box (`widgets::unique_id`), `group` is the box's hover
/// group (the stepper shows on its hover), `step` advances the box text and
/// `release` commits it.
// Argus-shaped builder signature; a param struct would only obscure it.
#[allow(clippy::too_many_arguments)]
pub fn stepper(
    p: &Palette,
    key: &str,
    group: SharedString,
    shown: bool,
    input: &Entity<InputState>,
    step: StepText,
    release: CommitBox,
    cx: &mut Context<View>,
) -> Div {
    let up = half_button(key, true, p, input, &step, cx);
    let down = half_button(key, false, p, input, &step, cx);
    let track = track_release(key, &release, cx, |key, bounds| {
        HOLD.with(|h| {
            if let Some(state) = h.borrow_mut().get_mut(key) {
                state.bounds = bounds;
            }
        });
    });
    let face = p.spin_face;
    div()
        .relative()
        .flex_shrink_0()
        .w(px(15.))
        .h(theme::body() * 1.4)
        .flex()
        .flex_col()
        .bg(face)
        .opacity(if shown { 1. } else { 0. })
        .when(!shown, |d| d.group_hover(group, |s| s.opacity(1.)))
        .child(up)
        .child(down)
        .child(track)
}
