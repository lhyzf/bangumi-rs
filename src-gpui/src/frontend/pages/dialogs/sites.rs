//! Stage enabled sites and their order until Save. Reset restores all
//! on-air sites in dataset order without writing. The row model and drag
//! geometry live in `bangumi_view_logic::sites_dialog`.
//!
//! Only the grip starts reordering (Argus `columns/dialog.rs`). Measure
//! each row in window coordinates. Keep the FLIP container inside the
//! scroller so scrolling does not count as a move, and use `visual_clip`
//! to constrain transformed rows to the viewport.

use super::*;
use bangumi_view_logic::sites_dialog as sites_layout;
use std::cell::RefCell;
use std::collections::HashMap;

/// What is dragged: the site key of the row (Argus `columns/dialog.rs`
/// `ColumnDrag`). Nothing follows the pointer as the platform sees it — the
/// list draws the raised copy itself (`Lifted` below is the empty drag
/// image, `reorder.rs` `Lift`).
struct SiteDrag(String);

struct Lifted;

impl Render for Lifted {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The row under drag: where under the pointer it was taken, and where the
/// pointer is now (window px — the space the box probes report).
#[derive(Clone)]
struct RowDrag {
    key: String,
    /// The pointer's offset within the row when it was taken.
    grab_dy: f32,
    /// The pointer now.
    pointer_y: f32,
    /// The row's height when taken.
    row_h: f32,
}

thread_local! {
    /// The row being dragged, if any.
    static DRAG: RefCell<Option<RowDrag>> = const { RefCell::new(None) };
    /// Each row's box and the list viewport's as last drawn (window px),
    /// stashed at paint like the scroll bars' gutter top
    /// (`widgets/scrollbar.rs`): drag events carry the pointer in the same
    /// window space, so the hit math never converts between spaces. The
    /// entries are keyed by `row:<site>` and `view` and bounded by the site
    /// set; stale keys are harmless.
    static ROW_BOXES: RefCell<HashMap<String, (f32, f32, f32, f32)>> =
        RefCell::new(HashMap::new());
}

/// A paint probe that stashes `key`'s window-space box (x, y, w, h).
fn probe_box(
    key: String,
) -> impl Fn(gpui_kit::Bounds<gpui_kit::Pixels>, &mut Window, &mut gpui_kit::App) + 'static {
    move |bounds, _, _| {
        ROW_BOXES.with(|boxes| {
            boxes.borrow_mut().insert(
                key.clone(),
                (
                    bounds.origin.x.as_f32(),
                    bounds.origin.y.as_f32(),
                    bounds.size.width.as_f32(),
                    bounds.size.height.as_f32(),
                ),
            );
        });
    }
}

fn boxed(key: &str) -> Option<(f32, f32, f32, f32)> {
    ROW_BOXES.with(|boxes| boxes.borrow().get(key).copied())
}

impl View {
    /// Follows a drag over the panel: the dragged row takes the place it
    /// has come to and the rows it passed trade places at once, gliding
    /// there (Argus `columns/dialog.rs::order_drag_move`, `reorder.rs`
    /// `follow`). One neighbour per step, looped until the row rests — the
    /// moves are synchronous (`View::dispatch` runs the reduce inline).
    fn sites_drag_move(&mut self, event: &DragMoveEvent<SiteDrag>, cx: &mut Context<Self>) {
        let Some(drag) = DRAG.with(|state| state.borrow().clone()) else {
            return;
        };
        let pointer = event.event.position.y.as_f32();
        DRAG.with(|state| {
            if let Some(drag) = state.borrow_mut().as_mut() {
                drag.pointer_y = pointer;
            }
        });
        let middle = pointer - drag.grab_dy + drag.row_h / 2.;
        for _ in 0..self.app.sites.rows.len() {
            let Some(index) = self
                .app
                .sites
                .rows
                .iter()
                .position(|row| row.key == drag.key)
            else {
                break;
            };
            // The rows' slot middles in layout order (window px), from the
            // last paint: the places a drag shuffles the rows through.
            let mut middles = Vec::with_capacity(self.app.sites.rows.len());
            for row in &self.app.sites.rows {
                let Some((_, top, _, h)) = boxed(&format!("row:{}", row.key)) else {
                    middles.clear();
                    break;
                };
                middles.push(top + h / 2.);
            }
            if middles.len() != self.app.sites.rows.len() {
                break;
            }
            let Some(to) = sites_layout::drag_step(&middles, index, middle) else {
                break;
            };
            self.dispatch(Action::SitesMove(index, to), cx);
        }
        cx.notify();
    }

    /// Ends a drag: the row settles into its place (the list has already
    /// glided it there) and the raised copy goes.
    fn sites_drag_end(&mut self, cx: &mut Context<Self>) {
        DRAG.with(|state| state.borrow_mut().take());
        cx.notify();
    }

    pub fn sites_dialog(
        &mut self,
        dialog: Dialog,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let p = self.palette();
        // A drag that ended without a drop over the panel is settled at the
        // next frame (Argus `columns/dialog.rs::column_order` settles when
        // `!cx.has_active_drag()` the same way).
        if !cx.has_active_drag() {
            DRAG.with(|state| state.borrow_mut().take());
        }
        // The rows' choreography: a `SitesMove` glides the rows past each
        // other (220 ms `ease_out`, `lists.sites`) — the drag reuses the
        // same glide. The row set is the whole `siteMeta` and never
        // changes while the panel is up (checking a row only flips its
        // staging flag), so a ghost only appears if the dataset changed
        // under an open dialog.
        let rows: Vec<(String, (String, String))> = self
            .app
            .sites
            .rows
            .iter()
            .map(|row| {
                (
                    format!("row:{}", row.key),
                    (row.key.clone(), row.title.clone()),
                )
            })
            .collect();
        let built = self.lists.sites.sync(rows, cx.reduce_motion());

        let dialog_w = sites_layout::dialog_width(self.app.window_size.0);
        let dragging = DRAG.with(|state| state.borrow().as_ref().map(|drag| drag.key.clone()));

        let mut rank = 0;
        let mut rows_col = div().flex().flex_col().gap(px(6.)).w_full();
        for (i, row) in self.app.sites.rows.clone().into_iter().enumerate() {
            let key = row.key.clone();
            let checked = row.checked;
            let list_key = format!("row:{key}");
            let lifted = dragging.as_deref() == Some(key.as_str());
            let toggle = Action::SitesToggle(i, !checked);

            // 1. The drag handle (⣿): the one place a reorder drag starts
            // (Argus `columns/dialog.rs:664-674` puts its grip in the row
            // margin); the rest of the row never starts one.
            let handle = div()
                .id(unique_id(format!("site-handle-{key}")))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(px(sites_layout::HANDLE_W))
                .cursor_grab()
                .text_color(p.muted)
                .child(gpui_kit::component::Icon::new(REORDER_HANDLE).size(px(14.)))
                .on_drag(SiteDrag(key.clone()), {
                    let weak = cx.entity().downgrade();
                    move |dragged, _, window, cx| {
                        // The row keeps to the pointer from where the
                        // handle was pressed (Argus `reorder.rs::Lift`).
                        let pointer = window.mouse_position().y.as_f32();
                        if let Some((_, top, _, h)) = boxed(&format!("row:{}", dragged.0)) {
                            DRAG.with(|state| {
                                *state.borrow_mut() = Some(RowDrag {
                                    key: dragged.0.clone(),
                                    grab_dy: pointer - top,
                                    pointer_y: pointer,
                                    row_h: h,
                                });
                            });
                        }
                        weak.update(cx, |_, cx| cx.notify()).ok();
                        cx.new(|_| Lifted)
                    }
                });

            // 2. The enable checkbox: checked = the site is enabled.
            let checkbox = checkbox_box(&key, checked, &row.title, toggle.clone(), cx);

            // 3. Clicking the truncated name also toggles the site.
            let name = div()
                .id(unique_id(format!("site-name-{key}")))
                .min_w_0()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(p.ink)
                .child(row.title.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.dispatch(toggle.clone(), cx);
                }));

            // 4. The site type at the row end (`siteMeta.type`).
            let kind = div()
                .flex_shrink_0()
                .w(px(sites_layout::KIND_W))
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .text_size(theme::caption())
                .text_color(p.muted)
                .child(theme::label(sites_layout::kind_label_key(&row.kind)));

            let face = div()
                .flex()
                .items_center()
                .gap(px(sites_layout::ROW_GAP))
                .w_full()
                .child(handle)
                .child(checkbox)
                .child(name)
                .child(kind);
            let mut row_el = div()
                .id(unique_id(format!("site-row-{key}")))
                .relative()
                .flex()
                .items_center()
                .px(px(sites_layout::ROW_PAD_X))
                .py(px(6.))
                .rounded(px(3.));
            row_el = if lifted {
                // The place the dragged row left stays as a tinted slot,
                // its face hidden but kept for the height (Argus
                // `columns/dialog.rs::order_row`).
                row_el.bg(p.accent.opacity(0.08)).child(face.invisible())
            } else {
                row_el.bg(p.card).hover(move |s| s.bg(p.hover)).child(face)
            };
            // Drag steps use each row’s bounds in window coordinates.
            let row_el = row_el.child(
                canvas(probe_box(format!("row:{key}")), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            );
            rows_col = rows_col.child(self.lists.sites.item(&list_key, rank, row_el, cx));
            rank += 1;
        }
        // The leaving rows fade out over the list where they were (only
        // when the dataset changed under the open dialog).
        for entry in built.iter().filter(|entry| entry.ghost) {
            let (_, title) = entry.value.clone();
            let ghost_row = div()
                .flex()
                .items_center()
                .px(px(sites_layout::ROW_PAD_X))
                .py(px(6.))
                .rounded(px(3.))
                .text_color(p.muted)
                .child(title);
            rows_col = rows_col.child(self.lists.sites.ghost(&entry.key, rank, ghost_row, cx));
        }

        // The flip container is the scrolling content: the scroll moves
        // the container and the rows together, so a scroll never counts as
        // a move (no glide-on-scroll, no rows drawn past the box).
        let scroll_handle = crate::widgets::scroll_handle("sites");
        let list_content = self
            .lists
            .sites
            .container(rows_col.pr(px(sites_layout::SCROLL_GUTTER)));

        // The raised copy that follows the pointer (Argus
        // `columns/dialog.rs::column_order` `raised`): the row lifted out of
        // the list, drawn over the others, kept within the viewport.
        let raised = dragging.as_ref().and_then(|drag_key| {
            let (_, view_top, _, view_h) = boxed("view")?;
            let (_, _, _, row_h) = boxed(&format!("row:{drag_key}"))?;
            let row = self
                .app
                .sites
                .rows
                .iter()
                .find(|row| &row.key == drag_key)?;
            let drag = DRAG.with(|state| state.borrow().clone())?;
            let top =
                sites_layout::raised_top(drag.pointer_y - drag.grab_dy - view_top, view_h, row_h);
            let name = row.title.clone();
            let kind_label = theme::label(sites_layout::kind_label_key(&row.kind));
            let checked = row.checked;
            Some(
                div()
                    .absolute()
                    .left(px(0.))
                    .right(px(sites_layout::SCROLL_GUTTER))
                    .top(px(top))
                    .h(px(row_h))
                    .px(px(sites_layout::ROW_PAD_X))
                    .flex()
                    .items_center()
                    .gap(px(sites_layout::ROW_GAP))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(p.accent.opacity(0.6))
                    .bg(p.card)
                    .text_color(p.ink)
                    .cursor_grabbing()
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .w(px(sites_layout::HANDLE_W))
                            .text_color(p.muted)
                            .child(gpui_kit::component::Icon::new(REORDER_HANDLE).size(px(14.))),
                    )
                    .child(
                        gpui_kit::component::checkbox::Checkbox::new(unique_id(format!(
                            "site-lift-check-{drag_key}"
                        )))
                        .checked(checked),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .w(px(sites_layout::KIND_W))
                            .flex()
                            .justify_end()
                            .whitespace_nowrap()
                            .text_size(theme::caption())
                            .text_color(p.muted)
                            .child(kind_label),
                    ),
            )
        });

        // One list box: the rows scroll once they run past it,
        // the self-drawn bar rides over the right edge, gutter reserved
        // (`widgets/select.rs`), and every transformed row paint is
        // clipped to the box (`widgets/clip.rs`).
        let list_box = div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(sites_layout::LIST_H))
            .p(px(sites_layout::LIST_PAD))
            .rounded(px(4.))
            .border_1()
            .border_color(p.card_border)
            .bg(p.control_face)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(visual_clip(
                        list_content
                            .id(unique_id("sites-list"))
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll_handle)
                            .into_any_element(),
                    ))
                    .child(crate::widgets::scrollbar("sites", &scroll_handle, &p, cx))
                    .child(
                        canvas(probe_box("view".to_owned()), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .children(raised),
            );

        let body = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .w_full()
            .child(
                div()
                    .text_size(theme::caption())
                    .text_color(p.muted)
                    .child(theme::label("dialogs.sites.hint")),
            )
            .child(list_box)
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<SiteDrag>, _, cx| {
                    this.sites_drag_move(event, cx);
                }),
            )
            // A drop anywhere in the dialog settles the drag (the raised
            // copy goes) even when it lands outside the list.
            .on_drop(cx.listener(move |this, _: &SiteDrag, _, cx| {
                this.sites_drag_end(cx);
            }));

        // The footer follows Argus's dialog button form (Argus
        // `welcome/update_reader.rs:701-717` and `dialogs.rs:580-608`):
        // 恢复默认 is a quiet side action at content width pinned left by
        // an auto right margin, and the primary comes before
        // 取消, the cancel at the right end. The buttons'
        // 96 px floor is what the dialog width allows (a narrow dialog
        // gives it up so the three never spill past the strip).
        let button_min_w = px(sites_layout::button_min_w(dialog_w));
        let footer = dialog_footer()
            .child(
                ghost_button(&p, theme::label("common.restoreDefault"))
                    .dispatch_on(Action::SitesReset, cx)
                    .mr_auto(),
            )
            .child(
                pink_button(&p, theme::label("common.save"))
                    .dispatch_on(Action::SitesSave, cx)
                    .min_w(button_min_w),
            )
            .child(
                flat_button(&p, theme::label("common.cancel"))
                    .dispatch_on(Action::CloseModal, cx)
                    .min_w(button_min_w),
            );
        self.dialog_panel(
            dialog,
            theme::label("dialogs.sites.title"),
            dialog_w,
            body,
            footer,
        )
    }
}
