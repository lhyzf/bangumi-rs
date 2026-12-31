//! Self-drawn scroll bars (Argus `src-gpui/src/frontend/scrollbar.rs:1-16`):
//! a 10 px transparent track and a 4 px rounded thumb, widening to 6 px
//! while the pointer is on it or it is held; the thumb length is the visible
//! share of the content and never shorter than 17 px (Blink), and a held
//! track press pages by 0.875 of the viewport (Chromium
//! `kFractionToStepWhenPaging`), repeating after 250 ms every 50 ms until
//! the thumb reaches the pointer (Argus `page_toward`). The page glides
//! there on the wheel's spring (Argus `scrollbar.rs:605` `handle.glide_to`)
//! when animations are on, and lands in one frame when they are off —
//! smoothness reads the same switch as every other animation (Argus
//! `charts.rs:2072-2078` takes the `Immediate` curve for reduced motion).
//!
//! Why hand-rolled: the platform overlay bar cannot adopt these metrics or
//! the `scroll-thumb` tokens; replaceable once a component draws one. The
//! inertia under wheel scrolling (`wheel_glide`) is already in the vendored
//! gpui and needs no port.
//!
//! Scroll offsets are 0 at the top and negative further down (GPUI
//! `ScrollHandle::set_offset`); every signed↔distance conversion goes through
//! `bangumi_view_logic::layout`, whose tests pin the convention.
//!
//! Pointer events carry window-space positions while the bar's geometry is
//! track-local (`layout`), so the two are never mixed: the thumb's own
//! hitbox is its press zone, and the gutter's top — stashed at paint, where
//! element bounds already carry the scroll translation — anchors every
//! window↔track conversion. Dragging and release ride window-level listeners
//! (`frontend/shell/nav.rs::drag_capture` precedent): element listeners need
//! their hitbox hovered, so a drag would stall at the thumb's 4 px edge and
//! a release outside the bar would leave the page repeat running.

use super::spin::{REPEAT_DELAY, REPEAT_INTERVAL};
use super::*;
use bangumi_view_logic::layout;
use std::cell::RefCell;
use std::collections::HashMap;

/// Scrollbar gutter thickness in logical pixels (Argus `scrollbar.rs:7`).
pub const SIZE: f32 = 10.;
/// The shortest thumb: Blink gives a custom thumb the platform bar's
/// thickness, 17 px (`scrollbar.rs:9-10`).
const MIN_THUMB: f32 = 17.;
/// Chromium's page step, as a share of the visible length (`:11-12`).
const PAGE: f32 = 0.875;

thread_local! {
    /// The scroll handle of each container, shared by the container and its
    /// bar across frames.
    static HANDLES: RefCell<HashMap<String, gpui_kit::ScrollHandle>> =
        RefCell::new(HashMap::new());
    /// What the pointer is doing with a bar (`scrollbar.rs:40-52`).
    static BAR_STATE: RefCell<HashMap<String, BarState>> = RefCell::new(HashMap::new());
}

#[derive(Default, Clone, Copy)]
struct BarState {
    hovered: bool,
    /// While the thumb is held: where in the thumb it was taken (track px).
    grab: Option<f32>,
    /// A track press is being held: its page repeat runs.
    paging: bool,
    /// Where the gutter's top sits in window px, stashed at paint (the
    /// bounds there already carry the scroll translation). The anchor for
    /// the window↔track conversions.
    gutter_top: f32,
}

/// A section reveal or rail jump uses the wheel's glide (`ScrollHandle::glide_to`,
/// the same curve, spring and settle tokens as the scroll bar's page step)
/// while animations are on, or the landing offset at once under reduced
/// motion — the same `cx.reduce_motion` switch.
pub fn glide_scroll(handle: &gpui_kit::ScrollHandle, to: Point<Pixels>, reduce_motion: bool) {
    if reduce_motion {
        handle.set_offset(to);
    } else {
        handle.glide_to(to);
    }
}

/// The scroll handle of a container, shared between the container and its
/// bar (keyed by the container's id).
pub fn scroll_handle(id: &str) -> gpui_kit::ScrollHandle {
    HANDLES.with(|handles| {
        handles
            .borrow_mut()
            .entry(id.to_owned())
            .or_default()
            .clone()
    })
}

/// The bar of a vertical scroll container, laid over its right edge: track
/// 10 px transparent, thumb 4 px rounded (`scroll-thumb(-hover)` tokens).
/// The caller places it over the container it belongs to (see
/// `widgets/select.rs`).
pub fn scrollbar<T: 'static>(
    id: &str,
    handle: &gpui_kit::ScrollHandle,
    p: &Palette,
    cx: &mut Context<T>,
) -> Div {
    let key = id.to_owned();
    let state = BAR_STATE.with(|s| s.borrow().get(&key).copied().unwrap_or_default());
    // Hover and dragging widen the thumb and take the hover ink (Argus
    // `scrollbar.rs` `paint`: `active` insets the fill 2 px instead of 3 and
    // paints `scroll-thumb-hover`; `layout::thumb_face` holds the metrics).
    let active = state.hovered || state.grab.is_some();
    let color = if active {
        p.scroll_thumb_hover
    } else {
        p.scroll_thumb
    };
    let (face, radius) = layout::thumb_face(SIZE, active);
    // Thumb length and position: the visible share of the content (Blink,
    // `scrollbar.rs:215-222`), truncated like the platform's.
    let viewport = f32::from(handle.bounds().size.height);
    let max = f32::from(handle.max_offset().y).max(0.);
    // The offset is 0 at the top and negative further down; the thumb works
    // in the distance from the top (`layout::scroll_distance`).
    let offset = layout::scroll_distance(f32::from(handle.offset().y)).min(max);
    let track = viewport;
    let thumb_len = layout::thumb_len(viewport, max, MIN_THUMB, track);
    let pos = layout::thumb_pos(offset, max, track, thumb_len);

    // The thumb's own press takes it: its hitbox *is* the press zone (no
    // geometric guess against another coordinate space).
    let key_down = key.clone();
    let down = cx.listener(
        move |_this, event: &gpui_kit::MouseDownEvent, _window, cx| {
            cx.stop_propagation();
            let gutter_top = BAR_STATE
                .with(|s| s.borrow().get(&key_down).map(|s| s.gutter_top))
                .unwrap_or_default();
            BAR_STATE.with(|s| {
                let mut s = s.borrow_mut();
                let state = s.entry(key_down.clone()).or_default();
                // Where in the thumb it was taken (window px − the thumb's top).
                state.grab = Some(event.position.y.as_f32() - (gutter_top + pos));
            });
            cx.notify();
        },
    );
    // The track press pages toward the pointer (or does nothing while the
    // thumb is already under its row), then repeats (`page`).
    let key_track = key.clone();
    let handle_track = handle.clone();
    let track_down = cx.listener(move |_this, event: &gpui_kit::MouseDownEvent, window, cx| {
        cx.stop_propagation();
        let gutter_top = BAR_STATE
            .with(|s| s.borrow().get(&key_track).map(|s| s.gutter_top))
            .unwrap_or_default();
        let at = event.position.y.as_f32() - gutter_top;
        // The thumb is already under the pointer's row: nothing to page
        // (Argus `scrollbar.rs:574-582` `page_toward`).
        if layout::thumb_contains(pos, thumb_len, at) {
            return;
        }
        page(&key_track, &handle_track, at, cx);
        let _ = window;
    });
    let key_up = key.clone();
    let up = cx.listener(move |this, _, window, cx| {
        BAR_STATE.with(|s| {
            if let Some(state) = s.borrow_mut().get_mut(&key_up) {
                state.grab = None;
                state.paging = false;
            }
        });
        let _ = (this, window);
        cx.notify();
    });
    let key_hover = key.clone();
    let hover = cx.listener(move |this, hovered: &bool, window, cx| {
        BAR_STATE.with(|s| {
            s.borrow_mut().entry(key_hover.clone()).or_default().hovered = *hovered;
        });
        let _ = (this, window);
        cx.notify();
    });

    // Window-level moves and releases (the `drag_capture` precedent in
    // `frontend/shell/nav.rs`): while the bar is held they follow the
    // pointer anywhere and let go on any release, so a drag cannot stall at
    // the thumb's edge and an escaped mouse-up cannot leave the page repeat
    // running. Mounted always; they act only while this bar holds state.
    let key_move = key.clone();
    let handle_move = handle.clone();
    let view_move = cx.entity().downgrade();
    let key_capture_up = key.clone();
    let view_up = cx.entity().downgrade();
    let capture = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            BAR_STATE.with(|s| {
                s.borrow_mut()
                    .entry(key_move.clone())
                    .or_default()
                    .gutter_top = bounds.origin.y.as_f32();
            });
            window.on_mouse_event(move |event: &gpui_kit::MouseMoveEvent, phase, window, cx| {
                if phase != gpui_kit::DispatchPhase::Capture {
                    return;
                }
                let held = BAR_STATE.with(|s| {
                    s.borrow()
                        .get(&key_move)
                        .map(|s| (s.grab, s.gutter_top, s.paging))
                        .unwrap_or((None, 0., false))
                });
                let (grab, gutter_top, paging) = held;
                if event.pressed_button != Some(MouseButton::Left) {
                    // A release that arrived while the bar was held
                    // (possibly outside its elements): let go. Without
                    // this the page repeat would keep re-pinning the
                    // offset wherever it stands.
                    if grab.is_some() || paging {
                        BAR_STATE.with(|s| {
                            if let Some(state) = s.borrow_mut().get_mut(&key_move) {
                                state.grab = None;
                                state.paging = false;
                            }
                        });
                        let _ = view_move.update(cx, |_, cx| cx.notify());
                    }
                    return;
                }
                let Some(grab) = grab else {
                    return;
                };
                // The thumb follows the pointer wherever it goes
                // (Argus `scrollbar.rs:450-456`): where the thumb's
                // start belongs this move, as a scroll distance.
                let y = event.position.y.as_f32();
                let viewport = f32::from(handle_move.bounds().size.height);
                let max = f32::from(handle_move.max_offset().y).max(0.);
                let thumb = layout::thumb_len(viewport, max, MIN_THUMB, viewport);
                let target = y - gutter_top - grab;
                let distance = layout::distance_for_thumb(target, max, viewport, thumb);
                handle_move.set_offset(point(px(0.), px(layout::offset_y_of(distance, max))));
                let _ = view_move.update(cx, |_, cx| cx.notify());
                let _ = window;
            });
            window.on_mouse_event(move |event: &gpui_kit::MouseUpEvent, phase, _window, cx| {
                if phase != gpui_kit::DispatchPhase::Capture || event.button != MouseButton::Left {
                    return;
                }
                // Any release ends the hold (Argus `scrollbar.rs:527-540`
                // clears on its window-level mouse-up).
                let held = BAR_STATE
                    .with(|s| {
                        s.borrow()
                            .get(&key_capture_up)
                            .map(|s| s.grab.is_some() || s.paging)
                    })
                    .unwrap_or(false);
                if held {
                    BAR_STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().get_mut(&key_capture_up) {
                            state.grab = None;
                            state.paging = false;
                        }
                    });
                    let _ = view_up.update(cx, |_, cx| cx.notify());
                }
            });
        },
    );

    div()
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .w(px(SIZE))
        .when(thumb_len > 0., |bar| {
            bar.child(
                div()
                    .id(format!("scroll-thumb-{key}"))
                    .absolute()
                    .top(px(pos))
                    .right(px((SIZE - face) / 2.))
                    .w(px(face))
                    .h(px(thumb_len))
                    .rounded(px(radius))
                    .bg(color)
                    .on_mouse_down(MouseButton::Left, down)
                    .on_hover(hover),
            )
        })
        .child(capture)
        .on_mouse_down(MouseButton::Left, track_down)
        .on_mouse_up(MouseButton::Left, up)
}

/// One page step of a track press toward `press_y` (Argus `scrollbar.rs:581-605`
/// `page_toward`): the step heads out from where the offset is *going* — a
/// running page step's target — so a held press chains pages without waiting
/// out each glide, and the hold is satisfied once the thumb at that target
/// covers the press. Returns whether the target moved.
fn page_toward<T: 'static>(
    handle: &gpui_kit::ScrollHandle,
    press_y: f32,
    cx: &mut Context<T>,
) -> bool {
    let viewport = f32::from(handle.bounds().size.height);
    let max = f32::from(handle.max_offset().y).max(0.);
    let thumb = layout::thumb_len(viewport, max, MIN_THUMB, viewport);
    let target = layout::scroll_distance(f32::from(handle.wheel_target().y)).min(max);
    let Some(next) = layout::page_toward(target, max, viewport, thumb, press_y, PAGE, viewport)
    else {
        return false;
    };
    if next == target {
        // Clamped at an end: nowhere further to page.
        return false;
    }
    let to = point(px(0.), px(layout::offset_y_of(next, max)));
    if cx.reduce_motion() {
        // Animations off: the page lands in the next frame (Argus gives
        // reduced motion the `Immediate` curve, `charts.rs:2072-2078`; the
        // smoothness of a page reads the same switch as every other motion).
        handle.set_offset(to);
    } else {
        // Animations on: the page glides on the wheel's spring (Argus
        // `scrollbar.rs:605` `handle.glide_to`).
        handle.glide_to(to);
    }
    true
}

/// One page step toward `press_y`, held presses repeating every 50 ms after
/// 250 ms (Argus `scrollbar.rs:12-16`) until the thumb reaches the press
/// point (`page_toward`) or the page can move no further (Argus
/// `scrollbar.rs:527-558`).
fn page<T: 'static>(key: &str, handle: &gpui_kit::ScrollHandle, press_y: f32, cx: &mut Context<T>) {
    page_toward(handle, press_y, cx);
    BAR_STATE.with(|s| {
        s.borrow_mut().entry(key.to_owned()).or_default().paging = true;
    });
    let handle = handle.clone();
    let key = key.to_owned();
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(REPEAT_DELAY).await;
        loop {
            let alive = BAR_STATE.with(|s| s.borrow().get(&key).is_some_and(|state| state.paging));
            if !alive {
                break;
            }
            let key_step = key.clone();
            let handle_step = handle.clone();
            let stop = this
                .update(cx, move |_, cx| {
                    if page_toward(&handle_step, press_y, cx) {
                        cx.notify();
                        false
                    } else {
                        // The thumb now covers the press (or the scroller is
                        // at an end): the hold has done all it can.
                        BAR_STATE.with(|s| {
                            if let Some(state) = s.borrow_mut().get_mut(&key_step) {
                                state.paging = false;
                            }
                        });
                        true
                    }
                })
                .unwrap_or(true);
            if stop {
                break;
            }
            cx.background_executor().timer(REPEAT_INTERVAL).await;
        }
    })
    .detach();
}
