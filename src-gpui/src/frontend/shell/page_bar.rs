//! Responsive page toolbar, drag region and shared refresh/loading slot.
//! See Argus layout.rs for the compact toolbar and overflow menu.

use super::*;
use bangumi_view_logic::nav_layout;

/// The page bar's drag stretch before it steps down a compact level (Argus
/// `layout.rs:28` `BAR_STRETCH`).
const BAR_STRETCH: f32 = 16.;
/// The page bar's inset after "More" (Argus `layout.rs:30` `BAR_INSET`).
const BAR_INSET: f32 = 12.;
/// "More"'s id (Argus `layout.rs:37` `MORE`).
const MORE: &str = "toolbar-more";
const REFRESH_BUTTON: &str = "page-refresh";

impl View {
    /// The page bar (Argus `layout.rs:1039-1136`): `leading`, the window's
    /// drag stretch, the page's controls and "More". Measurement probes
    /// feed `fit_toolbar` (Argus `track_bar`, `:2436-2468`).
    pub(in crate::frontend) fn page_bar(
        &mut self,
        leading: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        // The level to draw; the regions measure that one (Argus `:1046-1050`).
        let level = {
            let mut fit = self.toolbar_fit.borrow_mut();
            fit.drawn = Some(fit.level);
            fit.level
        };
        let controls = self.page_bar_controls(level, window, cx);
        let trailing = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_shrink_0()
            .occlude()
            .when_some(controls, |d, controls| {
                d.child(controls)
                    .child(div().w(px(1.)).h(px(20.)).mx(px(4.)).bg(p.stroke))
            })
            // Place the network indicator and refresh slot before the overflow menu.
            .children(self.network_slot())
            .children(self.refresh_slot(cx))
            .child(self.more_button(cx))
            .child(self.bar_probe(0, level, cx));
        let stretch = self.drag_gesture(
            div()
                .id("page-bar-stretch")
                .relative()
                .flex_1()
                .min_w(px(BAR_STRETCH))
                .h(px(32.))
                .window_control_area(WindowControlArea::Drag)
                .child(self.bar_probe(2, level, cx)),
            cx,
        );
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .pl(px(if self.navigation_at_top(window) {
                12.
            } else {
                16.
            }))
            .pr(px(BAR_INSET))
            .pb(px(6.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .child(leading)
                    .child(stretch)
                    .child(trailing),
            )
            .child(self.bar_probe(1, level, cx))
            .into_any_element()
    }

    /// A measurement probe for `fit_toolbar` (Argus `layout.rs:2436-2468`
    /// `track_bar`): records the element's bounds, keeps a frame that does
    /// not fit from being presented while the bar settles, and re-runs the
    /// level check deferred. Another page's controls move them on its first
    /// frame; the bar steps to another level only if it no longer fits at
    /// the level drawn.
    fn bar_probe(&self, index: usize, level: u8, cx: &mut Context<Self>) -> impl IntoElement {
        let regions = self.bar_regions.clone();
        let settling = self.bar_settling.clone();
        let owner = cx.entity().downgrade();
        canvas(
            move |bounds, window, cx| {
                if regions.borrow()[index] == bounds {
                    return;
                }
                regions.borrow_mut()[index] = bounds;
                if index == 2 {
                    return;
                }
                if settling.get() && level < nav_layout::OWN_ROW {
                    let [trailing, bar, _] = *regions.borrow();
                    if trailing.size.width > px(0.)
                        && bar.size.width > px(0.)
                        && trailing_overflow(trailing, bar) > 0.5
                    {
                        window.defer_presentation_until_layout();
                    }
                }
                let owner = owner.clone();
                window.defer(cx, move |window, cx| {
                    let _ = owner.update(cx, |this, cx| this.fit_toolbar(window, cx));
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Keeps the page bar inside the window (the interface's `fitToolbar`,
    /// Argus `layout.rs:1518-1590`): while its end controls run past the
    /// row — the drag stretch already at its least — the bar goes one
    /// compact level further, learning the room the level wanted; it goes
    /// back once the bar has that room. Each page keeps what it learned.
    /// Returns the level to draw.
    pub(in crate::frontend) fn fit_toolbar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u8 {
        let at_top = self.navigation_at_top(window);
        // What the levels are keyed to: page, font epoch, navigation (the
        // Argus shape leaves room for text size and locale).
        let key = format!("{}|{}|{}", self.app.page.key(), theme::font_epoch(), at_top);
        let regions = *self.bar_regions.borrow();
        let room = self.page_bar_width(window);
        let mut state = self.toolbar_fit.borrow_mut();
        if state.key != key {
            let mut learned = std::mem::take(&mut state.learned);
            let previous = std::mem::take(&mut state.key);
            if !previous.is_empty() {
                learned.insert(previous, state.need);
            }
            let need = learned.get(&key).copied().unwrap_or_default();
            // The first level this room does not rule out (unknown need fits).
            let level = nav_layout::fit_level(&need, room, 0);
            *state = ToolbarFit {
                key,
                level,
                need,
                drawn: None,
                learned,
            };
            self.bar_settling.set(true);
        }
        let before = state.level;
        state.level = nav_layout::fit_level(&state.need, room, state.level);
        // The regions measure the level last drawn: once the current one is
        // drawn, see whether it fits.
        if state.drawn == Some(state.level)
            && regions[0].size.width > px(0.)
            && regions[1].size.width > px(0.)
        {
            let overflow = trailing_overflow(regions[0], regions[1]);
            if overflow > 0.5 && state.level < nav_layout::OWN_ROW {
                let need = room + overflow;
                let mut level = state.level;
                state.need[level as usize] = need;
                level += 1;
                // A level that would draw the same bar needs the same room.
                while level < nav_layout::OWN_ROW && !self.draws_level(level, at_top) {
                    state.need[level as usize] = need;
                    level += 1;
                }
                state.level = level;
            } else {
                self.bar_settling.set(false);
            }
        }
        let level = state.level;
        if level != before {
            // Measure the new level on the next frame even if nothing in the
            // bar changes size.
            let owner = cx.entity().downgrade();
            window.defer(cx, move |_, cx| {
                let _ = owner.update(cx, |_, cx| cx.notify());
            });
        }
        level
    }

    /// Whether the compact `level` draws the bar otherwise than the one
    /// before it: `fit_toolbar` passes over those that do not (Argus
    /// `layout.rs:1617-1625`).
    fn draws_level(&self, level: u8, at_top: bool) -> bool {
        match level {
            nav_layout::FOLD => self.has_choices(),
            nav_layout::ICONS => at_top,
            _ => true,
        }
    }

    /// Pages whose bar has labelled choices to fold into "More" (`FOLD`):
    /// the calendar, collection, search and progress dropdowns. Argus keeps
    /// `has_choices` false — its filters live in the table headers — while
    /// bangumi's choices are page-bar controls, so the level is live here.
    fn has_choices(&self) -> bool {
        matches!(
            self.app.page,
            Page::Collection | Page::Search | Page::Progress | Page::Calendar
        )
    }

    /// Keep spacing inside [`Self::back_slot`] so the tab strip slides
    /// continuously as the back button appears or disappears.
    pub(in crate::frontend) fn tabs_leading(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            // Give the labels their natural width until the filter folds.
            // Otherwise horizontal scrolling hides all overflow from fit_toolbar.
            .min_w(px(0.))
            .when(
                self.has_choices() && self.bar_level() < nav_layout::FOLD,
                |row| row.flex_shrink_0(),
            )
            .children(self.back_slot(window, cx))
            .child(self.top_tabs(window, cx))
            .into_any_element()
    }

    /// Use the Argus layout.rs display heading. [`Self::back_slot`] owns its spacing so the
    /// title moves with the animated back button.
    pub(in crate::frontend) fn page_header(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        div()
            .flex()
            .items_center()
            .h(px(32.))
            .flex_shrink_0()
            .children(self.back_slot(window, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .flex_shrink_0()
                    .font_family(theme::display_font())
                    .text_size(theme::title())
                    .font_weight(theme::LABEL_WEIGHT)
                    .text_color(p.ink)
                    .whitespace_nowrap()
                    .child(self.app.page.title()),
            )
            .into_any_element()
    }

    /// Animate the back slot from 0 to 40 px. The parent retains the transition
    /// state across unmounts. Width eases while the icon fades linearly.
    pub(super) fn back_slot(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.can_go_back();
        let target = if shown { 1. } else { 0. };
        let width = self
            .back_morph
            .sample(target, theme::transition_slow(cx), window, cx);
        let fade =
            self.back_morph_fade
                .sample(target, theme::transition_slow(cx).ease(|t| t), window, cx);
        // Hidden and finished receding: the slot stops rendering — and with
        // it the button's element id — until the arrow is called for again.
        if !shown && width.value <= 0. {
            return None;
        }
        let (slot_width, glyph_opacity) =
            bangumi_view_logic::motion::back_slot_frame(width.value, fade.value);
        let p = self.palette();
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .w(px(slot_width))
                // The face and its glyph are cut away as the strip recedes,
                // while the fade keeps a half-cut glyph from lingering.
                .overflow_hidden()
                .child(
                    div()
                        .id("back")
                        .relative()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(32.))
                        .h(px(32.))
                        .rounded(px(6.))
                        .text_color(p.muted)
                        .opacity(glyph_opacity)
                        .hover(move |s| s.bg(p.hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            // Through the dispatch bridge, like every page step: it
                            // books the entrance slide and the theme sync.
                            this.dispatch(Action::Back, cx);
                        }))
                        .child(crate::widgets::moving_icon(
                            "back",
                            PAGE_BACK,
                            Some(px(16.)),
                            cx,
                        ))
                        // The pointer anywhere on the button sets the glyph moving.
                        .child(crate::widgets::icon_probe("back", PAGE_BACK, cx)),
                )
                // Keep the gap inside the animated slot so it follows the button.
                .child(div().flex_shrink_0().w(px(8.)).h(px(1.)))
                .into_any_element(),
        )
    }

    /// Folded choices stay in More even at the narrowest level.
    fn page_bar_controls(
        &mut self,
        level: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if level >= nav_layout::FOLD {
            return None;
        }
        let row = div().flex().items_center().gap(px(8.)).flex_shrink_0();
        use crate::actions::SelectKind;
        let kind = match self.app.page {
            Page::Progress => SelectKind::ProgressFilter,
            Page::Collection => SelectKind::SubjectType,
            Page::Search => SelectKind::SearchCategory,
            Page::Calendar => {
                let button = crate::widgets::calendar_order_button(&self.app, &self.palette(), cx);
                return Some(row.child(button).into_any_element());
            }
            _ => return None,
        };
        let selector = crate::widgets::open_select(kind, &self.app, &self.palette(), window, cx);
        Some(row.child(selector).into_any_element())
    }

    /// Share one slot for refresh and loading to keep the toolbar width stable.
    fn refresh_slot(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let busy = self.app.page_busy();
        if !busy && !self.app.page.refreshable() {
            return None;
        }
        let title: SharedString = theme::label(if busy {
            "common.loading"
        } else {
            "shell.pageBar.refresh"
        })
        .into();
        let face = self
            .tool_face_base(REFRESH_BUTTON)
            .aria_label(title.clone())
            .tooltip(move |window, cx| crate::widgets::tooltip(title.clone(), window, cx));
        Some(if busy {
            // Suppress repeat presses while loading.
            face.child(crate::widgets::busy_spinner())
        } else {
            face.child(crate::widgets::moving_icon(
                REFRESH_BUTTON,
                REFRESH,
                None,
                cx,
            ))
            .child(crate::widgets::icon_probe(REFRESH_BUTTON, REFRESH, cx))
            .on_click(cx.listener(|this, _, _, cx| this.dispatch(Action::Refresh, cx)))
        })
    }

    /// Show the offline indicator only while the platform probe reports disconnection.
    fn network_slot(&self) -> Option<Stateful<Div>> {
        if !self.app.offline {
            return None;
        }
        let title: SharedString = theme::label("shell.pageBar.networkError").into();
        Some(
            self.tool_face_base("page-network")
                .aria_label(title.clone())
                .tooltip(move |window, cx| crate::widgets::tooltip(title.clone(), window, cx))
                .child(gpui_kit::component::Icon::new(NETWORK_ERROR).size(px(16.))),
        )
    }

    /// Argus `more_button` anchors the menu to the whole face so the icon's
    /// hover animation cannot move the popup.
    fn more_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let title: SharedString = theme::label("shell.pageBar.more").into();
        let folded = self.controls_folded();
        let bounds_probe = self.more_bounds.clone();
        self.tool_face_base(MORE)
            .child(crate::widgets::moving_icon(MORE, PAGE_MORE, None, cx))
            .child(crate::widgets::icon_probe(MORE, PAGE_MORE, cx))
            .aria_label(title.clone())
            .tooltip(move |window, cx| crate::widgets::tooltip(title.clone(), window, cx))
            .child(
                // Records the button's bounds every frame (Argus
                // `layout.rs:2474-2482` `anchor_probe`).
                canvas(
                    move |bounds, _, _| *bounds_probe.borrow_mut() = bounds,
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                // `Side::Below`: the anchor is the button's bottom-right
                // corner, 4 px under it (Argus `layout.rs:1437-1441`). Until
                // the first measuring frame lands, the press position stands
                // in so the menu still opens somewhere sane.
                let at = {
                    let bounds = this.more_bounds.borrow();
                    if bounds.size.width > px(0.) {
                        (bounds.right().as_f32(), (bounds.bottom() + px(4.)).as_f32())
                    } else {
                        let pos = event.position();
                        (pos.x.as_f32(), pos.y.as_f32())
                    }
                };
                this.dispatch(Action::OpenMoreMenu(at.0, at.1, folded), cx);
            }))
    }

    fn controls_folded(&self) -> bool {
        self.has_choices() && self.bar_level() >= nav_layout::FOLD
    }

    /// The face alone, for a tool whose glyph is not a plain icon (the
    /// refresh slot swaps in a spinner while busy).
    fn tool_face_base(&self, id: &'static str) -> Stateful<Div> {
        let p = self.palette();
        div()
            .id(id)
            .relative()
            .flex_shrink_0()
            .w(px(32.))
            .h(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .border_1()
            .border_color(p.stroke)
            .bg(p.control_face)
            .text_color(p.ink)
            .hover(move |s| s.bg(p.control_hover))
            .active(move |s| s.bg(p.press).text_color(p.muted))
            .child(crate::widgets::control_edge(&p))
    }
}

/// How far the page bar's end controls reach past its end inset (Argus
/// `layout.rs:2422-2428` `trailing_overflow`).
fn trailing_overflow(trailing: Bounds<Pixels>, bar: Bounds<Pixels>) -> f32 {
    (trailing.right() - (bar.right() - px(BAR_INSET))).as_f32()
}
