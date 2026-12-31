//! Keep gpui-component's Rating keyboard behavior. Capture pointer presses before the stars
//! can toggle so clicks and drags both set an absolute 0–10 score.
//! Map the pointer against the painted bounds. Window-level listeners track movement and
//! release outside the row. End the view-scoped gesture on release.

use super::*;
use bangumi_view_logic::rating_drag as rating_pointer;
use std::rc::Rc;

/// The painted row and the state of one pointer gesture, keyed by element id.
#[derive(Clone, Copy, Default)]
struct Row {
    /// The row's painted left edge and width in window px.
    left: f32,
    width: f32,
    /// A left press started on this row and no release has come yet.
    held: bool,
    /// The last score this gesture produced (what the view last received).
    last: usize,
}

thread_local! {
    static ROWS: RefCell<HashMap<String, Row>> = RefCell::new(HashMap::new());
}

fn row(key: &str) -> Option<Row> {
    ROWS.with(|rows| rows.borrow().get(key).copied())
}

/// The drag-aware variant of the component `Rating`: 0–`max` stars whose
/// value follows the pointer while the left button is held and settles on
/// release. `on_change` receives every score the gesture picks; the caller
/// folds it into its state (the collection-edit dialog sends `EditRating`).
/// `enabled: false` draws the disabled component with no pointer gesture —
/// an inert row (the collection dialog's loading mask) must not carry the
/// capture-phase press hook, which a veil behind it cannot swallow.
pub fn drag_rating(
    id: &str,
    value: i64,
    max: usize,
    color: Hsla,
    enabled: bool,
    on_change: impl Fn(&mut View, i64, &mut Context<View>) + 'static,
    cx: &mut Context<View>,
) -> AnyElement {
    let value = value.clamp(0, max as i64) as usize;
    let stars_id = unique_id(format!("{id}-stars"));
    let row_id = unique_id(format!("{id}-drag"));
    type OnChange = Rc<dyn Fn(&mut View, i64, &mut Context<View>)>;
    let change: OnChange = Rc::new(on_change);
    let view = cx.entity().downgrade();
    let set = Rc::new(move |score: usize, cx: &mut gpui_kit::App| {
        let _ = view.update(cx, |this, cx| change(this, score as i64, cx));
    });

    let stars = Rating::new(stars_id.clone())
        .max(max)
        .value(value)
        .color(color)
        .disabled(!enabled)
        .on_click({
            let set = set.clone();
            move |picked: &usize, _, cx| set(*picked, cx)
        });

    let down_key = stars_id.clone();
    let down_set = set.clone();
    let down = move |event: &MouseDownEvent, _: &mut Window, cx: &mut gpui_kit::App| {
        if event.button != MouseButton::Left {
            return;
        }
        let Some(row) = row(&down_key) else {
            return;
        };
        let Some(score) =
            rating_pointer::score_at(event.position.x.as_f32(), row.left, row.width, max)
        else {
            return;
        };
        ROWS.with(|rows| {
            if let Some(row) = rows.borrow_mut().get_mut(&down_key) {
                row.held = true;
                row.last = score;
            }
        });
        // The stars' own mouse click handler must not also fire on the
        // release: the press is this gesture now, before the bubble phase
        // registers the component's pending click.
        cx.stop_propagation();
        if score != value {
            down_set(score, cx);
        }
    };

    let move_key = stars_id.clone();
    let move_set = set.clone();
    let out_key = stars_id.clone();
    let up_key = stars_id;
    let up_set = set;
    // A press anywhere else ends an orphaned session: a dialog that closed
    // with the button still down would otherwise keep `held` set when the
    // same row comes back in a later frame.
    let outside = move |_: &MouseDownEvent, _: &mut Window, _: &mut gpui_kit::App| {
        ROWS.with(|rows| {
            if let Some(row) = rows.borrow_mut().get_mut(&out_key) {
                row.held = false;
            }
        });
    };
    let probe = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            ROWS.with(|rows| {
                let mut rows = rows.borrow_mut();
                let row = rows.entry(move_key.clone()).or_default();
                row.left = bounds.origin.x.as_f32();
                row.width = bounds.size.width.as_f32();
            });
            window.on_mouse_event({
                let key = move_key.clone();
                let set = move_set.clone();
                move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let Some(row) = row(&key) else {
                        return;
                    };
                    if event.pressed_button != Some(MouseButton::Left) {
                        // The release was lost (outside the window, …): stop the
                        // gesture; the value the view already holds stays.
                        if row.held {
                            ROWS.with(|rows| {
                                if let Some(row) = rows.borrow_mut().get_mut(&key) {
                                    row.held = false;
                                }
                            });
                        }
                        return;
                    }
                    if !row.held {
                        return;
                    }
                    let Some(score) = rating_pointer::score_at(
                        event.position.x.as_f32(),
                        row.left,
                        row.width,
                        max,
                    ) else {
                        return;
                    };
                    if score != row.last {
                        ROWS.with(|rows| {
                            if let Some(row) = rows.borrow_mut().get_mut(&key) {
                                row.last = score;
                            }
                        });
                        set(score, cx);
                    }
                }
            });
            window.on_mouse_event({
                let key = up_key.clone();
                let set = up_set.clone();
                move |event: &MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    let Some(row) = row(&key) else {
                        return;
                    };
                    if !row.held {
                        return;
                    }
                    ROWS.with(|rows| {
                        if let Some(row) = rows.borrow_mut().get_mut(&key) {
                            row.held = false;
                        }
                    });
                    let Some(score) = rating_pointer::score_at(
                        event.position.x.as_f32(),
                        row.left,
                        row.width,
                        max,
                    ) else {
                        return;
                    };
                    if score != row.last {
                        set(score, cx);
                    }
                }
            });
        },
    );

    let row = div()
        .id(row_id)
        .relative()
        // The dialog's body stretches its children across the column: the
        // row must shrink to the stars' own width, or the lane mapping would
        // assign the trailing empty space to the last stars.
        .self_start()
        .child(stars)
        .child(probe.absolute().inset_0())
        .on_mouse_down_out(outside);
    // The press hook runs in the capture phase: an inert row carries none
    // (a veil behind it cannot swallow a capture-phase press).
    let row = if enabled {
        row.capture_any_mouse_down(down)
    } else {
        row
    };
    row.into_any_element()
}
