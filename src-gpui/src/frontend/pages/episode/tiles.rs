//! The episode tile grid: one group per broadcast kind, each tile carrying
//! its Ep state colour and the anchored episode panel.
//!
//! The grid draws fixed-size rows, not a wrap container: the rows a frame
//! lays out are only those the window shows (plus overscan), the rest hold
//! their place as fixed-height slots — a subject with a thousand episodes
//! (the long-running series) costs the frame only what is on screen. The
//! row geometry itself is pure (`bangumi_view_logic::episode`), and the
//! tile model the frame draws is derived in reduce when the episode data
//! changes ([`crate::reduce::episode_tiles_refresh`]) — never rebuilt per
//! frame.

use super::*;
use crate::state::PopKey;
use crate::widgets::group_sticky;
use bangumi_view_logic::episode::{tile_columns, tile_row_count, visible_row_range};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A group heading's press guard: stop only the **primary button's** mouse
/// down, in the capture phase. The heading is not a button and covers tiles
/// the sticky clip hides — a left press on the title must not reach them
/// (it would open a hidden tile's EpisodePop or a header control behind).
///
/// Capture is what makes it hold for the laid-out twin too: its listener is
/// registered before the tile rows below it, so a bubble-phase `on_mouse_down`
/// would run after the hidden tile's handler and could not stop it. The
/// sticky twin registers late and would be fine either way. Every other
/// button keeps propagating: the window root's `MouseButton::Navigate`
/// back/forward capture depends on its hitbox staying hovered, which a
/// `block_mouse_except_scroll` hitbox would take away (it marks every hitbox
/// behind it unhovered) — so that blanket block is intentionally not used.
fn swallow_primary_press() -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui_kit::App) + 'static {
    |event, _, cx| {
        if event.button == MouseButton::Left {
            cx.stop_propagation();
        }
    }
}

const TILE: f32 = 40.;
/// The wrap gap of the tile rows (both axes).
const TILE_GAP: f32 = 8.;
/// Rows kept above and below the window so a fast scroll never shows a
/// blank row before the next frame catches up.
const ROW_OVERSCAN: f32 = 144.;

/// Each tile state has its own fill, foreground and border in both themes.
/// [`format::ep_tile_state`] gives personal status priority over broadcast state.
fn state_brushes(p: &theme::Palette, state: format::EpTileState) -> (Hsla, Hsla, Hsla) {
    match state {
        format::EpTileState::Watched => (p.ep.watched_bg, p.ep.watched_fg, p.ep.watched_border),
        format::EpTileState::Queue => (p.ep.queue_bg, p.ep.queue_fg, p.ep.queue_border),
        format::EpTileState::Drop => (p.ep.drop_bg, p.ep.drop_fg, p.ep.drop_border),
        format::EpTileState::Today => (p.ep.today_bg, p.ep.today_fg, p.ep.today_border),
        format::EpTileState::Air => (p.ep.air_bg, p.ep.air_fg, p.ep.air_border),
        format::EpTileState::Default => (p.ep.default_bg, p.ep.default_fg, p.ep.default_border),
    }
}

/// Where each group's row block sat last frame: `y0 = window y + scroll`
/// (a constant while the page scrolls — the window-time y of a row is
/// `y0 - scroll`, exact for this frame, no lag).
type RowProbes = Rc<RefCell<Vec<f32>>>;

impl View {
    /// A large episode list appears together (`EnterPolicy::Never`).
    /// Marking an episode changes its colour without moving the tile.
    pub(super) fn episode_tiles(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        clip_line: Rc<Cell<f32>>,
    ) -> Div {
        let p = self.palette();
        // Another subject's episode set replaces this one outright: the
        // lists never choreograph across subjects.
        self.lists
            .tiles
            .reset_on(self.app.episode.subject_id as u64);
        // The derived tile model (reduce rebuilds it when the episode data
        // changes); `Rc` rows make the frame's list hand-off a pointer copy.
        let model = self.app.episode.tiles.clone();
        let items: Vec<(String, Rc<bangumi_view_logic::episode::EpisodeTile>)> = model
            .iter()
            .flat_map(|(_, eps)| eps.iter().map(|tile| (tile.key.clone(), tile.clone())))
            .collect();
        let built = self.lists.tiles.sync(items, cx.reduce_motion());

        // All tiles share the row geometry for this frame.
        let nav_w = self.nav_current_width();
        let drawn_nav = self.nav_morph_draw.unwrap_or(nav_w);
        let cols = tile_columns(
            self.app.window_size.0 - drawn_nav - 2. * bangumi_view_logic::layout::PAGE_GUTTER,
            TILE,
            TILE_GAP,
        );
        // Size the panel to the same width as the grid. Omit the status row for guests.
        let panel_avail =
            (self.app.window_size.0 - drawn_nav - 2. * bangumi_view_logic::layout::PAGE_GUTTER)
                .max(0.);
        let panel_logged_in = self.app.is_login();
        let scroll = self.page_scroll();
        let scroll_y = scroll.offset().y.as_f32();
        let win_h = self.app.window_size.1;
        // The group row-blocks of the previous frame: the exact y of each
        // row follows from the block top and the fixed 48 px row pitch.
        let probes: RowProbes = self.tile_row_probes.clone();
        let probes_at = probes.borrow().clone();
        // The frame's shared heading slots (one view-space box top per
        // EpisodeType group), published by each laid-out heading's prepaint
        // and read by the sticky twins and the clip line after every group —
        // the schedule's one-spelling slot table (`group_sticky::FrameSlots`).
        let slots: group_sticky::FrameSlots = Rc::new(RefCell::new(vec![None; model.len()]));
        // The heading box height (probed where it is laid out), and the gap
        // between its ruler and the first tile row (the row block's `mt`):
        // the covered band's bottom takes this gap before the clip line.
        let head_h = Rc::new(Cell::new(0.));
        let content_gap = 6.;

        let pop_state = match &self.app.modal {
            ModalKind::EpisodePop(pop) => Some((pop.ep.id, pop.flip_down, pop.loading)),
            _ => None,
        };
        // While the panel is open its row is pinned; the timestamp ages the
        // pin out just after the flyout's exit has played (167/100 ms).
        if let Some((id, _, _)) = pop_state {
            self.ep_pop_recent = Some((id, Instant::now()));
        }
        let pop_recent = self.ep_pop_recent;
        // The pop-up panel anchors to its tile: its row draws wherever the
        // window is, and a just-dismissed panel keeps its row until the
        // flyout's exit has played out.
        let mut forced_rows: Vec<usize> = Vec::new();

        let boundary = {
            let (win_w, win_h) = self.app.window_size;
            Bounds::new(
                point(px(drawn_nav), px(0.)),
                size(px((win_w - drawn_nav).max(1.)), px(win_h)),
            )
        };

        let mut rank = 0usize;
        let mut eps_content = self.lists.tiles.container(div().flex().flex_col().w_full());
        for (group_index, (kind_ep, eps)) in model.iter().enumerate() {
            // The group's stable element-id key: its EpisodeType identity
            // (`domain.epType.main`, …), never its index — the group set
            // changes as the data does (an absent 特别篇 shifts every index).
            let group_key = bangumi_view_logic::domain::ep_type_key(*kind_ep);
            let caption = theme::label(group_key);
            let rows = tile_row_count(eps.len(), cols);
            // Where the rows of this group sat last frame (0 = unknown yet,
            // the first frame after a load: draw the lot).
            let rows_y0 = probes_at.get(group_index).copied();
            let visible = rows_y0.map_or(0..rows, |y0| {
                visible_row_range(y0, scroll_y, win_h, ROW_OVERSCAN, TILE + TILE_GAP, rows)
            });
            // The row of the tile whose panel is open (or was just closed).
            forced_rows.clear();
            for (idx, tile) in eps.iter().enumerate() {
                let wants_row = pop_state.is_some_and(|(id, _, _)| id == tile.ep.id)
                    || pop_recent.is_some_and(|(id, at)| {
                        id == tile.ep.id && at.elapsed() < Duration::from_millis(400)
                    });
                if wants_row {
                    forced_rows.push(idx / cols);
                }
            }

            let probe_slot = probes.clone();
            let probe_scroll = scroll.clone();
            let rows_col = div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(TILE_GAP))
                // Keep 6 px between the ruler and the first tile.
                .mt(px(content_gap))
                .relative()
                .child(
                    // Notes where the row block is drawn so the next frame
                    // knows which rows the window shows (the list container
                    // probes its own box the same way, `flip::KeyedList`).
                    canvas(
                        move |bounds, _, _| {
                            let y0 = bounds.origin.y.as_f32() + probe_scroll.offset().y.as_f32();
                            let mut probes = probe_slot.borrow_mut();
                            if probes.len() <= group_index {
                                probes.resize(group_index + 1, 0.);
                            }
                            probes[group_index] = y0;
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                );

            let mut row_slots = rows_col;
            for row in 0..rows {
                if !visible.contains(&row) && !forced_rows.contains(&row) {
                    // An off-screen row keeps its place as an empty slot
                    // (the pitch: 40 px row + the 8 px wrap gap).
                    row_slots = row_slots.child(div().h(px(TILE)));
                    continue;
                }
                let mut row_div = div().flex().gap(px(TILE_GAP)).h(px(TILE));
                for tile in &eps[row * cols..((row + 1) * cols).min(eps.len())] {
                    let (bg, fg, border) = state_brushes(&p, tile.state);
                    let ep_id = tile.ep.id;
                    let pop_state = match &self.app.modal {
                        ModalKind::EpisodePop(pop) if pop.ep.id == ep_id => {
                            Some((pop.flip_down, pop.loading))
                        }
                        _ => None,
                    };
                    let panel_open = pop_state.is_some();
                    let pop_loading = pop_state.map(|(_, loading)| loading).unwrap_or(false);
                    // The panel's presence pose (the dialog rule,
                    // `frontend/mod.rs::pop_presence`): the popover stays
                    // mounted through its exit, and the anchor flip freezes
                    // at close so the leaving panel keeps the side it
                    // opened on.
                    let presence = self.pop_presence(
                        PopKey::Episode(ep_id),
                        panel_open,
                        pop_state.map(|(flip_down, _)| flip_down).unwrap_or(false),
                        window,
                        cx,
                    );
                    // Compensate for the 4 px increase in the top border with bottom
                    // padding, keeping the label centered and all state colors unchanged.
                    let tile_el = div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(TILE))
                        .h(px(TILE))
                        .bg(bg)
                        .text_color(fg)
                        .border_2()
                        .border_color(border)
                        .text_size(theme::content())
                        .font_weight(theme::LABEL_WEIGHT)
                        .id(("ep-tile", ep_id as usize))
                        // Pressed and hovered tiles share the same border treatment.
                        .hover(move |s| s.border_t(px(6.)).pb(px(4.)))
                        .active(move |s| s.border_t(px(6.)).pb(px(4.)))
                        .child(tile.label.clone())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                // Keep the press on the tile so the click-away
                                // handler does not close the panel first.
                                cx.stop_propagation();
                                let y = event.position.y.as_f32();
                                this.dispatch(Action::OpenEpisodePanel(y, ep_id), cx);
                            }),
                        );
                    // The panel is a component popover anchored to the tile:
                    // centred on the button, clamped to the content area so
                    // the side rail never covers it (edges pin instead of
                    // overflowing), with the library's popup shadow. The
                    // body reads the model's episode — no clone per tile.
                    let ep_for_panel = tile.clone();
                    let weak_close = cx.entity().downgrade();
                    let weak_body = cx.entity().downgrade();
                    let tile_el = crate::widgets::flyout_face(
                        gpui_kit::component::popover::Popover::new(("ep-pop", ep_id as usize)),
                        &p,
                    )
                    // Above the tile by default; tiles too close to the
                    // top flip the panel below the button, centred on
                    // it.
                    .anchor(if presence.flip_down {
                        Anchor::TopCenter
                    } else {
                        Anchor::BottomCenter
                    })
                    .offset(px(6.))
                    .boundary(boundary)
                    .open(presence.mounted)
                    .on_open_change(move |open, _, app| {
                        // Escape or a click-away dismisses the popover;
                        // a panel that has switched tiles is not closed
                        // by it.
                        if !*open {
                            weak_close
                                .update(app, |this, cx| {
                                    this.dispatch(Action::DismissEpisodePanel(ep_id), cx)
                                })
                                .ok();
                        }
                    })
                    .trigger(PopoverTrigger(tile_el.into_any_element()))
                    .content(move |_, window, cx| {
                        episode_panel_body(
                            &ep_for_panel.ep,
                            pop_loading,
                            panel_logged_in,
                            panel_avail,
                            weak_body.clone(),
                            window,
                            cx,
                        )
                    });
                    // The presence rides the popover's surface style: the
                    // whole panel — face, border and body — scales and
                    // fades as one in the paint pass, with layout, hit
                    // testing and the anchor resolution untouched
                    // (`widgets/modal.rs`'s drift lesson: paint transforms
                    // only).
                    let tile_el = match presence.pose {
                        Some(pose) => tile_el.paint_transform(pose),
                        None => tile_el,
                    };
                    row_div = row_div.child(self.lists.tiles.item(&tile.key, rank, tile_el, cx));
                    rank += 1;
                }
                row_slots = row_slots.child(row_div);
            }
            eps_content = eps_content.child(
                div()
                    .id(SharedString::from(unique_id(format!(
                        "episode-group-{group_key}"
                    ))))
                    .relative()
                    .w_full()
                    // The laid-out heading twin: its slot is its own painted
                    // box top (published to the frame's shared slots) and its
                    // height is the probe riding with it. It paints exactly
                    // while its slot is on screen; the sticky twin takes over
                    // at the pin line (`group_sticky::flow_head`).
                    .child(
                        div()
                            .id(SharedString::from(unique_id(format!(
                                "episode-head-{group_key}"
                            ))))
                            .relative()
                            .w_full()
                            // The heading is not a button: swallow only the
                            // primary press so it cannot reach the tiles the
                            // clip line hides under it (a left click on the
                            // title must not open a hidden tile's EpisodePop);
                            // other buttons (Navigate included) and the wheel
                            // keep propagating.
                            .capture_any_mouse_down(swallow_primary_press())
                            .child(
                                canvas(
                                    {
                                        let head_h = head_h.clone();
                                        move |bounds, _, _| {
                                            head_h.set(f32::from(bounds.size.height));
                                        }
                                    },
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .child(group_sticky::flow_head(
                                episode_group_head(&p, caption.clone()),
                                scroll.clone(),
                                group_index,
                                slots.clone(),
                            )),
                    )
                    // The tile rows, clipped at the frame's clip line — the
                    // covered band's bottom plus the heading's content gap,
                    // exactly where the rows start at rest. What scrolls
                    // under a pinned heading does not paint; the page header
                    // above shares this same clip line (`episode_page`).
                    .child(visual_clip_below(
                        row_slots.into_any_element(),
                        clip_line.clone(),
                    )),
            );
        }
        // A tile that left the set fades out where it was (83 ms linear).
        for entry in built.iter().filter(|entry| entry.ghost) {
            let (bg, fg, border) = state_brushes(&p, entry.value.state);
            let ghost = div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(TILE))
                .h(px(TILE))
                .bg(bg)
                .text_color(fg)
                .border_2()
                .border_color(border)
                .text_size(theme::content())
                .font_weight(theme::LABEL_WEIGHT)
                .child(trim_sort(entry.value.ep.sort));
            eps_content = eps_content.child(visual_clip_below(
                self.lists.tiles.ghost(&entry.key, rank, ghost, cx),
                clip_line.clone(),
            ));
        }
        // Mount sticky headings after all groups so they use this frame's measurements.
        // These headings have no picker.
        for (group_index, (kind_ep, _)) in model.iter().enumerate() {
            let key = bangumi_view_logic::domain::ep_type_key(*kind_ep);
            eps_content =
                eps_content.child(
                    div().absolute().top(px(0.)).left_0().right_0().child(
                        group_sticky::pinned_head(
                            div()
                                .id(SharedString::from(unique_id(format!(
                                    "episode-stick-{key}"
                                ))))
                                .w_full()
                                // Same primary-only press guard as the laid-out
                                // twin: the pinned title covers content the clip
                                // line hides, so a left press must not fall through
                                // to it while Navigate and the other buttons stay
                                // the window root's.
                                .capture_any_mouse_down(swallow_primary_press())
                                .child(episode_group_head(
                                    &p,
                                    theme::label(bangumi_view_logic::domain::ep_type_key(*kind_ep)),
                                )),
                            scroll.clone(),
                            slots.clone(),
                            group_index,
                            head_h.clone(),
                            content_gap,
                        ),
                    ),
                );
        }
        eps_content = eps_content.child(group_sticky::band_line(
            scroll.clone(),
            slots.clone(),
            head_h.clone(),
            content_gap,
            clip_line.clone(),
        ));
        eps_content
    }
}
