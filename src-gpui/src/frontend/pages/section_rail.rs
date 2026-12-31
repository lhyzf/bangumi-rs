//! The list of a page's sections on its left (Settings): it marks the
//! section in view as the page scrolls, a click scrolls smoothly to a
//! section, and a search box at its top filters the page's cards. It shows
//! where the page leaves room for it beside the column of cards (Argus
//! `src-gpui/src/frontend/pages/section_rail.rs` 1:1; the pure math — the
//! cut-off line, jumps, anchor holding and the measured width — is
//! `bangumi_view_logic::section_rail`, and the fold motion is
//! `widgets::flip::folding`).
//!
//! Geometry constants: the entry/width constants live beside their pure math
//! (`bangumi_view_logic::section_rail`), the card-column ones here (Argus
//! `section_rail.rs:10-34`), values unchanged.

use super::*;
use crate::frontend::bounce;
use crate::widgets::{SIZE as SCROLLBAR_SIZE, glide_scroll, scrollbar};
use bangumi_view_logic::section_rail as rail_math;
use bangumi_view_logic::section_search;
use gpui_kit::base::ElementExt;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The room between the rail and the column of cards (`:15`).
pub(super) const GAP: f32 = 32.;
/// The column of cards beside the list: this wide while the page has the
/// room, then wider by half of the room beyond, up to `WIDEST` (`:16-19`).
const CONTENT: f32 = 780.;
const WIDEST: f32 = 960.;
/// The room the cards of a section keep between them (`:25`).
const CARD_GAP: f32 = 4.;
/// One rail entry's height and the gap below it (the sliding mark rides
/// their step).
const ENTRY_HEIGHT: f32 = 36.;
const ENTRY_GAP: f32 = 2.;
const ENTRY_STEP: f32 = ENTRY_HEIGHT + ENTRY_GAP;

/// Whether a card of a feature's settings shows (`SectionCard::folded`).
pub struct Fold {
    /// Names the card among the page's: what its unfolding is kept under.
    /// Unique per card (the fold motion is keyed by it).
    pub key: SharedString,
    pub open: bool,
}

/// One card inside a section, paired with the text searched by the section
/// rail's search box (Argus `:38-91`).
pub struct SectionCard {
    pub terms: Vec<String>,
    pub element: AnyElement,
    /// A setting of a feature that may be off: shown only while it is on.
    pub fold: Option<Fold>,
}

impl SectionCard {
    pub(super) fn new(element: AnyElement, terms: impl IntoIterator<Item = String>) -> Self {
        Self {
            terms: terms.into_iter().filter(|t| !t.is_empty()).collect(),
            element,
            fold: None,
        }
    }

    /// A setting that matters only while its feature is on: the card folds
    /// away while `open` is false and unfolds when it turns true, its height
    /// easing as its content fades and slides. A search shows it either
    /// way. A card folded already stays under its first key, shown only
    /// while both say so.
    pub(super) fn folded(mut self, key: impl Into<SharedString>, open: bool) -> Self {
        self.fold = Some(match self.fold.take() {
            Some(fold) => Fold {
                key: fold.key,
                open: fold.open && open,
            },
            None => Fold {
                key: key.into(),
                open,
            },
        });
        self
    }

    pub(super) fn with_terms(mut self, extra: impl IntoIterator<Item = String>) -> Self {
        self.terms
            .extend(extra.into_iter().filter(|t| !t.is_empty()));
        self
    }
}

/// An entry of the list.
pub struct RailEntry {
    /// The section's key: the entry's id and the fold/search namespace.
    pub key: &'static str,
    pub name: String,
    /// The glyph before the name: none for a plain text row (a row may name
    /// its section without one).
    pub icon: Option<IconName>,
    /// An accent dot after the name: none for an entry that never shows one,
    /// or whether it shows (room is kept for it either way).
    pub dot: Option<bool>,
}

/// A section with its rail entry and its searchable cards.
pub struct RailSection {
    pub entry: RailEntry,
    pub cards: Vec<SectionCard>,
}

/// A page's sections, the scroll they follow and the one marked in the list.
pub struct SectionRail {
    pub scroll: ScrollHandle,
    /// The section marked in the list (index into the visible sections).
    pub current: usize,
    /// Key of the currently marked section, as last rendered.
    current_key: Option<&'static str>,
    /// Whether a non-empty search query was applied on the last render.
    filtering: bool,
    /// Last applied search query, used to reset the scroll when it changes.
    last_query: String,
    /// The sections' tops in px from the scroll container's top, as the page
    /// last measured them (a frame behind the layout, like the container's
    /// own bounds). The settings page's sections are the container's children
    /// ([`SectionRail::measure_items`]).
    pub(super) tops: Rc<RefCell<Vec<f32>>>,
    /// A section to show once the page is laid out (opening it there).
    target: Option<usize>,
    /// The page's width, as last laid out.
    width: Rc<Cell<Pixels>>,
    /// A section was picked in the list: it stays marked until the page is
    /// scrolled by hand.
    picked: bool,
    /// The target was set before the last layout and waits for the next.
    jump_wait: bool,
    /// The section at the top of the view and its top as last laid out,
    /// from the first section's: kept in place while what is above it
    /// changes height (`hold_anchor`).
    anchor: Option<(usize, Pixels)>,
    /// The sections shown differ from those last laid out (a search began,
    /// changed or ended): their bounds are not yet those of this frame's.
    relaid: bool,
    /// The keys of the sections shown, to spot the frame a search changed
    /// the set in (Argus `section_rail.rs:173,770-772`).
    visible_sections: Vec<&'static str>,
    /// The marked section the rail list was last brought into view for
    /// (the content scroll drives `current`; the rail follows it once per
    /// change, never undoing a manual rail scroll).
    nav_shown: Option<usize>,
    /// The search box at the top of the list (kept across renders).
    search: Option<Entity<InputState>>,
}

impl Default for SectionRail {
    fn default() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            current: 0,
            current_key: None,
            filtering: false,
            last_query: String::new(),
            tops: Rc::new(RefCell::new(Vec::new())),
            target: None,
            width: Rc::new(Cell::new(px(0.))),
            picked: false,
            jump_wait: false,
            anchor: None,
            relaid: false,
            visible_sections: Vec::new(),
            nav_shown: None,
            search: None,
        }
    }
}

impl SectionRail {
    /// Shows `index` when the page is next laid out, marking it.
    pub fn open_at(&mut self, index: usize) {
        self.current = index;
        self.current_key = None;
        self.filtering = false;
        self.target = Some(index);
    }

    fn reset_scroll(&mut self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.current = 0;
        self.current_key = None;
        self.target = None;
        self.picked = false;
        self.jump_wait = false;
        self.anchor = None;
        self.nav_shown = None;
    }

    /// Measures the sections' tops from the scroll container's children —
    /// their laid-out bounds, a frame behind like the container's own. For
    /// a page whose sections are those children (the settings rail page).
    pub(super) fn measure_items(&mut self, count: usize) {
        let handle = self.scroll.clone();
        let container = handle.bounds();
        let tops = (0..count)
            .map_while(|index| {
                handle
                    .bounds_for_item(index)
                    .map(|bounds| f32::from(bounds.top() - container.top()))
            })
            .collect();
        *self.tops.borrow_mut() = tops;
    }

    /// Keeps the section at the top of the view where it is while what is
    /// above it changes height, as a browser anchors its scrolling: a card
    /// unfolding in an earlier section moves the offset with it instead of
    /// the page under the pointer. It reads the last layout, so it follows a
    /// frame late: a step of an unfolding, not a sudden jump. Not while a
    /// picked section is scrolled to, nor in the frame the sections shown
    /// change (Argus `:261-296`; the corrections are
    /// `bangumi_view_logic::section_rail::{hold_anchor_adjust, anchor_pick}`).
    fn hold_anchor(&mut self, count: usize) {
        let handle = self.scroll.clone();
        let busy = self.target.is_some() || self.scroll.gliding() || self.relaid;
        let measured: Vec<f32> = self.tops.borrow().clone();
        let Some(&first) = measured.first().filter(|_| !busy && count > 0) else {
            self.anchor = None;
            return;
        };
        // From the first section's top: what the offset does not move.
        let tops: Vec<f32> = measured.iter().take(count).map(|top| top - first).collect();
        let mut offset = handle.offset();
        if let Some((index, was)) = self.anchor
            && index < count
            && let Some(&now) = tops.get(index)
            && (now - f32::from(was)).abs() > 0.01
        {
            offset.y = px(rail_math::hold_anchor_adjust(
                f32::from(offset.y),
                now - f32::from(was),
            ));
            handle.set_offset(offset);
        }
        // The last section that starts at or above the top of the view.
        self.anchor = rail_math::anchor_pick(&tops, -f32::from(offset.y))
            .map(|(index, top)| (index, px(top)));
    }

    /// Moves the mark with the scroll, unless a section was just picked;
    /// shows a section opened, and plays a picked section's smooth scroll
    /// (Argus `:326-394`; the cut-off line is
    /// `bangumi_view_logic::section_rail::follow_pick`).
    pub(super) fn follow(&mut self, count: usize, window: &mut Window, cx: &App) {
        if count == 0 {
            self.current = 0;
            self.target = None;
            return;
        }
        let handle = self.scroll.clone();
        let container = handle.bounds();
        if let Some(index) = self.target.take() {
            // Wait for one layout after the request: the page may be arriving,
            // or its text may have reflowed since the last.
            let fresh = std::mem::replace(&mut self.jump_wait, false);
            self.current = index;
            self.picked = true;
            let top = self.tops.borrow().get(index).copied();
            match top {
                Some(top) if fresh && container.size.height > px(0.) => {
                    let target = rail_math::jump_target(top, f32::from(handle.max_offset().y));
                    glide_scroll(&handle, point(px(0.), px(target)), cx.reduce_motion());
                }
                _ => {
                    self.target = Some(index);
                    self.jump_wait = true;
                    window.request_animation_frame();
                }
            }
        }
        self.hold_anchor(count);
        if self.picked || container.size.height <= px(0.) {
            return;
        }
        // The sections shown changed in this frame (a search began, changed
        // or ended): their bounds and the scroll range are still the last
        // layout's, so the mark is placed in the next frame. Folding cards
        // draw more frames anyway; under reduced motion nothing else would.
        // Argus `section_rail.rs`.
        if self.relaid {
            window.request_animation_frame();
            return;
        }
        let tops = self.tops.borrow();
        let tops = &tops[..count.min(tops.len())];
        self.current = rail_math::follow_pick(
            tops,
            -f32::from(handle.offset().y),
            f32::from(container.size.height),
            f32::from(handle.max_offset().y),
        );
    }

    /// Scrolls smoothly to a section picked in the list; it stays marked
    /// until the page is scrolled by hand (Argus `:412-428`).
    pub(super) fn jump(&mut self, index: usize, cx: &App) {
        self.current = index;
        self.picked = true;
        let handle = &self.scroll;
        let Some(&top) = self.tops.borrow().get(index) else {
            return;
        };
        let target = px(rail_math::jump_target(
            top,
            f32::from(handle.max_offset().y),
        ));
        glide_scroll(handle, point(px(0.), target), cx.reduce_motion());
    }

    /// The page scrolled by hand: the mark belongs to the scroll again
    /// (Argus `:1056-1059` pairs the press and scroll listeners).
    pub(super) fn hand_back(&mut self) {
        self.picked = false;
    }
}

impl View {
    /// A section's card as drawn: as it is, or, for a feature's setting
    /// (`SectionCard::folded`), unfolding while the feature is on and folding
    /// away while it is off (`widgets::flip::folding`), a little after the
    /// other folding cards its switch moves (`rank` within the same fold
    /// key's batch, `fold_rank_stagger`); none once folded away. The gap
    /// above it goes with it, so that the cards around close up. A search
    /// shows it at once (Argus `:659-680`, whose rank is the section's
    /// absolute order; batching per switch keeps a lone row immediate).
    fn fold_card(
        &self,
        page: &'static str,
        card: SectionCard,
        rank: usize,
        filtering: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some(fold) = card.fold.filter(|_| !filtering) else {
            return Some(card.element);
        };
        let id = SharedString::from(format!("{page}-fold-{}", fold.key));
        folding(
            id,
            fold.open,
            rail_math::fold_rank_stagger(rank),
            CARD_GAP,
            card.element,
            window,
            cx,
        )
    }

    /// The search box at the top of the list (kept across renders).
    fn section_search_box(
        &mut self,
        page: &'static str,
        rail: fn(&mut Self) -> &mut SectionRail,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let search = match rail(self).search.clone() {
            Some(input) => input,
            None => {
                let input = cx.new(|cx| InputState::new(window, cx));
                self.subs.push(cx.subscribe(
                    &input,
                    |_this, _state, event: &gpui_kit::component::input::InputEvent, cx| {
                        if matches!(event, gpui_kit::component::input::InputEvent::Change) {
                            // The rail re-filters from the input's text on
                            // the next frame.
                            cx.notify();
                        }
                    },
                ));
                rail(self).search = Some(input.clone());
                input
            }
        };
        div()
            .id(SharedString::from(format!("{page}-search")))
            .child(crate::widgets::text_field(
                &search,
                crate::widgets::input(&search).cleanable(true),
                theme::label("settings.search.placeholder"),
                true,
                window,
                cx,
            ))
            .into_any_element()
    }

    /// Section links and the sliding selection indicator.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rail_nav(
        &mut self,
        page: &'static str,
        rail: fn(&mut Self) -> &mut SectionRail,
        entries: Vec<(RailEntry, usize)>,
        filtering: bool,
        pick: impl Fn(&mut Self, usize, &mut Context<Self>) + Copy + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if entries.is_empty() {
            return None;
        }
        let p = self.palette();
        let selected = rail(self).current;
        let mark = gpui_kit::base::motion::transition(
            SharedString::from(format!("{page}-nav-mark")),
            selected as f32 * ENTRY_STEP,
            theme::fluent(250, theme::ease_move),
            window,
            cx,
        );
        Some(
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(ENTRY_GAP))
                .child(
                    // The indicator block glides under the entries; its
                    // accent edge comes with it (Argus `:968-995`).
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(mark))
                        .h(px(ENTRY_HEIGHT))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(p.stroke)
                        .bg(p.layer_strong)
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(8.))
                                .w(px(3.))
                                .h(px(18.))
                                .rounded(px(2.))
                                .bg(p.accent),
                        ),
                )
                .children(
                    entries
                        .into_iter()
                        .enumerate()
                        .map(|(index, (entry, match_count))| {
                            let current = index == selected;
                            let control = SharedString::from(format!("{page}-nav-{}", entry.key));
                            gpui_kit::base::Button::new(control.clone())
                                .relative()
                                .h(px(ENTRY_HEIGHT))
                                .pl(px(rail_math::NAV_LEFT))
                                .pr(px(rail_math::NAV_RIGHT))
                                .gap(px(rail_math::NAV_GAP))
                                .line_height(theme::line_height())
                                .justify_start()
                                .rounded(px(6.))
                                .text_color(if current { p.ink } else { p.muted })
                                .when(!current, |b| {
                                    b.hover(move |s| s.bg(p.hover).text_color(p.ink))
                                })
                                .role(Role::Tab)
                                .accessibility_label(entry.name.clone())
                                .children(entry.icon.map(|icon| {
                                    crate::widgets::moving_icon(&control, icon, None, cx)
                                }))
                                .child(
                                    div()
                                        .when(filtering, |d| d.min_w_0().truncate())
                                        .when(!filtering, |d| d.whitespace_nowrap())
                                        .when(current, |d| d.font_weight(theme::LABEL_WEIGHT))
                                        .child(entry.name),
                                )
                                // While filtering the entry shows its hit count
                                // (Argus `:1024-1033`); unfiltered, a dot marks an
                                // entry with news (`:1034-1036`).
                                .when(filtering, |b| {
                                    b.child(
                                        div()
                                            .ml_auto()
                                            .flex_shrink_0()
                                            .text_size(theme::caption())
                                            .text_color(if current { p.muted } else { p.faint })
                                            .child(match_count.to_string()),
                                    )
                                })
                                .when(!filtering && entry.dot == Some(true), |b| {
                                    b.child(
                                        div()
                                            .ml_auto()
                                            .size(px(rail_math::DOT))
                                            .rounded_full()
                                            .bg(p.accent),
                                    )
                                })
                                // The pointer anywhere on the row sets its glyph
                                // moving (Argus `icon_probe`);
                                // a text-only row has no glyph to move.
                                .children(
                                    entry
                                        .icon
                                        .map(|icon| crate::widgets::icon_probe(&control, icon, cx)),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    pick(this, index, cx);
                                }))
                                // The list lies over the cards: a press here is not one
                                // in them, which would hand the mark back to the scroll
                                // before the click (Argus `:1056-1059`).
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        }),
                )
                .into_any_element(),
        )
    }

    /// A page of sections in a scrolled column, the list of them on its left
    /// where the page leaves room for it, with a search box at the top of the
    /// list to filter cards. `page` names the page's elements
    /// (`<page>-content`, `<page>-search`, `<page>-nav-<key>`); `rail` is
    /// where its state lives (Argus `:686-1106`).
    pub(super) fn section_page(
        &mut self,
        page: &'static str,
        rail: fn(&mut Self) -> &mut SectionRail,
        sections: Vec<RailSection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let query = match rail(self).search.clone() {
            Some(input) => input.read(cx).value().to_string(),
            None => String::new(),
        };
        let search_focused = rail(self)
            .search
            .as_ref()
            .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window));
        let tokens = section_search::parse_query(&query);
        let filtering = !tokens.is_empty();

        // Keep the rail width anchored to all sections so filtering never
        // shifts the column of cards horizontally (text measured, not
        // estimated — Argus `:700-711`).
        let measured: Vec<(f32, bool)> = sections
            .iter()
            .map(|sec| {
                let text = theme::label_width(&sec.entry.name, theme::body(), window, cx);
                (f32::from(text), sec.entry.dot.is_some())
            })
            .collect();
        let rail_width = rail_math::rail_width(&measured, f32::from(window.rem_size()));

        let visible: Vec<RailSection> = if filtering {
            sections
                .into_iter()
                .filter_map(|mut sec| {
                    let name = sec.entry.name.clone();
                    sec.cards
                        .retain(|card| section_search::card_matches(&tokens, &name, &card.terms));
                    (!sec.cards.is_empty()).then_some(sec)
                })
                .collect()
        } else {
            sections
        };

        let count = visible.len();
        let visible_sections: Vec<&'static str> =
            visible.iter().map(|section| section.entry.key).collect();
        {
            let state = rail(self);
            if state.last_query != query {
                state.last_query = query;
                state.reset_scroll();
            }
            state.filtering = filtering;
            state.relaid = state.visible_sections != visible_sections;
            state.visible_sections = visible_sections;
            if state.current >= count {
                state.current = 0;
            }
            state.measure_items(count);
            state.follow(count, window, cx);
            state.current_key = visible.get(state.current).map(|s| s.entry.key);
        }
        let p = self.palette();
        let state = rail(self);
        let (scroll, measured_width) = (state.scroll.clone(), state.width.clone());
        let width = f32::from(measured_width.get());
        let width = if width > 0. {
            width
        } else {
            f32::from(window.viewport_size().width) - 2. * bangumi_view_logic::layout::PAGE_GUTTER
        };
        // The gutter is kept (`scrollbar-gutter: stable`): the container query
        // and the centring see the width beside it.
        let width = width - SCROLLBAR_SIZE;
        // Only whether the list fits beside the cards follows the measured
        // width; the column itself is sized by layout (Argus `:767-779`).
        let threshold = rail_math::narrow_threshold(rail_width);
        let narrow = width <= threshold;
        let least = rail_width + GAP + CONTENT;
        let lead = if narrow { 0. } else { rail_width + GAP };
        let most = if narrow { least } else { lead + WIDEST };
        // A row 4 px in from the page's sides holding one column: the page's
        // width up to `least`, then half of the room beyond, up to `most`;
        // the margins either side share the rest, so that it stays centred.
        // The sections, and the list over them (Argus `:780-798`).
        let margin = || div().flex_grow(0.5).flex_basis(px(0.));
        let framed = |column: Div| {
            div()
                .w_full()
                .flex()
                .child(margin())
                .child(
                    column
                        .flex_grow(1.)
                        .flex_basis(px(least))
                        .min_w_0()
                        .max_w(px(most)),
                )
                .child(margin())
        };

        let mut rail_entries: Vec<(RailEntry, usize)> = Vec::with_capacity(visible.len());
        let mut rendered_sections: Vec<AnyElement> = Vec::with_capacity(visible.len());
        for (index, section) in visible.into_iter().enumerate() {
            let match_count = section.cards.len();
            let key = section.entry.key;
            let heading = section.entry.name.clone();
            // The folding cards a single switch moves unfold one after
            // another: the stagger orders that batch, keyed by fold key, so
            // a lone sub-setting opens at once instead of waiting out the
            // section's earlier folding cards.
            let mut ranks: Vec<(SharedString, usize)> = Vec::new();
            let mut cards = Vec::with_capacity(match_count);
            for card in section.cards {
                let rank = match card.fold.as_ref() {
                    Some(fold) => match ranks.iter().position(|(k, _)| *k == fold.key) {
                        Some(i) => {
                            ranks[i].1 += 1;
                            ranks[i].1 - 1
                        }
                        None => {
                            ranks.push((fold.key.clone(), 1));
                            0
                        }
                    },
                    None => 0,
                };
                cards.extend(self.fold_card(page, card, rank, filtering, window, cx));
            }
            let block = div()
                .id(SharedString::from(format!("{page}-{key}")))
                .w_full()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(px(CARD_GAP))
                .child(
                    div()
                        .mt(px(if index == 0 { 6. } else { 28. }))
                        .mb(px(6.))
                        .text_size(theme::subtitle())
                        .font_weight(theme::LABEL_WEIGHT)
                        .text_color(p.ink)
                        .child(heading),
                )
                .children(cards)
                .into_any_element();
            rendered_sections.push(
                framed(div().pl(px(lead)).child(block))
                    .flex_shrink_0()
                    .into_any_element(),
            );
            rail_entries.push((section.entry, match_count));
        }

        if rendered_sections.is_empty() && filtering {
            let empty_card = div()
                .mt(px(6.))
                .w_full()
                .px(px(24.))
                .py(px(36.))
                .border_1()
                .border_color(p.stroke)
                .rounded(px(6.))
                .bg(p.layer)
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .text_color(p.faint)
                        .child(gpui_kit::component::Icon::new(SEARCH_GLYPH).size(px(20.))),
                )
                .child(
                    div()
                        .text_size(theme::body())
                        .text_color(p.muted)
                        .child(theme::label("settings.search.noMatch")),
                );
            rendered_sections.push(
                framed(div().pl(px(lead)).child(empty_card))
                    .flex_shrink_0()
                    .into_any_element(),
            );
        }

        // Narrow pages move the search box to the top of the content, shown
        // while it is used (Argus `:926-934`).
        let narrow_search = (narrow && (filtering || search_focused)).then(|| {
            framed(
                div()
                    .pb(px(10.))
                    .child(self.section_search_box(page, rail, window, cx)),
            )
            .flex_shrink_0()
        });

        let scrollbar_id = format!("{page}-scrollbar");
        let body = bounce::bouncing(
            SharedString::from(format!("{page}-bounce")),
            &scroll,
            div()
                .id(SharedString::from(format!("{page}-content")))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .flex()
                .flex_col()
                .items_center()
                .pl(px(4.))
                .pr(px(4. + SCROLLBAR_SIZE))
                .pt(px(4.))
                .pb(px(32.))
                .children(narrow_search)
                .children(rendered_sections)
                .on_scroll(cx.listener(move |this, _, _, _| rail(this).hand_back()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, _| rail(this).hand_back()),
                ),
        );

        let entry_count = rail_entries.len();
        let nav_items = self.rail_nav(
            page,
            rail,
            rail_entries,
            filtering,
            move |this, index, cx| {
                rail(this).jump(index, cx);
                cx.notify();
            },
            window,
            cx,
        );
        // The search box is pinned at the rail's top; only the section list
        // below it scrolls (its own handle, like the zoom picker's list).
        // Keep rows at 36 px and allow scrolling below the fixed search box.
        let rail_scroll = scroll_handle(&format!("{page}-nav-list"));
        // The content scroll drives the marked section; when it changes,
        // bring the marked rail row into the list's view once, with the
        // least scroll that shows it. A manual rail scroll never changes
        // `current`, so it is not undone; a filter that changes the row set
        // waits for the next layout (its bounds are this frame's stale)
        // and aligns then.
        {
            let state = rail(self);
            if state.relaid {
                state.nav_shown = None;
            } else if state.nav_shown != Some(state.current) && entry_count > 0 {
                let viewport = f32::from(rail_scroll.bounds().size.height);
                if viewport > 0. {
                    let offset = f32::from(rail_scroll.offset().y);
                    let max = f32::from(rail_scroll.max_offset().y).max(0.);
                    let top = state.current as f32 * ENTRY_STEP;
                    let target = rail_math::reveal_target(offset, viewport, top, ENTRY_HEIGHT, max);
                    if (target - offset).abs() > 0.001 {
                        glide_scroll(&rail_scroll, point(px(0.), px(target)), cx.reduce_motion());
                    }
                    state.nav_shown = Some(state.current);
                }
            }
        }
        let rail_column = div()
            .w(px(rail_width))
            .flex()
            .flex_col()
            .flex_none()
            .children(nav_items);
        let rail_list = div()
            .relative()
            .w(px(rail_width))
            .flex_1()
            .min_h(px(0.))
            .child(
                div()
                    .id(SharedString::from(unique_id(format!("{page}-nav-list"))))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&rail_scroll)
                    .flex()
                    .flex_col()
                    .pb(px(bangumi_view_logic::layout::PAGE_GUTTER))
                    .child(rail_column),
            )
            .child(scrollbar(
                &format!("{page}-nav-scrollbar"),
                &rail_scroll,
                &p,
                cx,
            ));
        let rail_pane = div()
            .w(px(rail_width))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(4.))
            .child(
                div()
                    .flex_none()
                    .child(self.section_search_box(page, rail, window, cx)),
            )
            .child(rail_list);
        // Over the scrolled column, in the same place as its sections.
        let list = div()
            .absolute()
            .inset_0()
            .pl(px(4.))
            .pr(px(4. + SCROLLBAR_SIZE))
            .child(framed(div().relative().h_full().child(rail_pane)).h_full());
        let owner = cx.entity().downgrade();
        div()
            .size_full()
            .min_h_0()
            // Keep the scrollbar at the column edge, outside the content gutter.
            .relative()
            .child(
                div()
                    .size_full()
                    .min_h_0()
                    .px(px(bangumi_view_logic::layout::PAGE_GUTTER))
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .on_prepaint(move |bounds, window, cx| {
                                let width = bounds.size.width;
                                if measured_width.replace(width) == width {
                                    return;
                                }
                                // Drawn again only when the list moves in or out.
                                if (f32::from(width) - SCROLLBAR_SIZE <= threshold) != narrow {
                                    window.defer(cx, move |_, cx| {
                                        let _ = owner.update(cx, |_, cx| cx.notify());
                                    });
                                }
                            })
                            .child(body)
                            .when(!narrow, |d| d.child(list)),
                    ),
            )
            // The self-drawn bar is a sibling of the scroller (not its
            // child: inside it would ride the scroll translation and the
            // thumb could not follow the offset — `widgets/select.rs`), and
            // it hangs off the unpadded column so its right edge is the
            // window edge, as on the other pages' page scroll bars.
            .child(scrollbar(&scrollbar_id, &scroll, &p, cx))
            .into_any_element()
    }
}
