//! Keyed lists use stable item IDs for animated position changes and removal
//! animations. Paint transforms leave hit testing at the new position.
//! Incremental inserts stagger up to ENTER_BATCH_MAX. Larger batches appear
//! immediately. Reduced motion settles every transition without extra frames.

use super::*;
use bangumi_view_logic::flip;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

// ---------------------------------------------------------------------------
// GLIDE: an item drawn back where it was, gliding to where it now is
// ---------------------------------------------------------------------------

/// One item's glide: it is drawn `from` px away from its layout and eases to
/// 0 over `GLIDE_MS` (Argus `flip.rs:13-31`, one axis per value).
#[derive(Clone, Copy)]
struct Glide {
    from: (f32, f32),
    started: Instant,
}

impl Glide {
    /// How far from its layout the item is drawn at `now`.
    fn offset(&self, now: Instant) -> (f32, f32) {
        let t = now.saturating_duration_since(self.started).as_secs_f32() * 1000.
            / flip::GLIDE_MS as f32;
        (
            flip::glide(self.from.0, 0., t),
            flip::glide(self.from.1, 0., t),
        )
    }
}

/// Items gliding to new places, by key (Argus `flip.rs:33-70` `Flips`, over
/// both axes so a wrap grid keeps its diagonals): `place` notes where an item
/// is laid out and glides it from its last place when that differs,
/// `quiet` notes it without gliding (reduced motion, or an item under the
/// pointer), `offset` is how far from its layout it is drawn now.
#[derive(Default)]
pub struct Flips {
    glides: RefCell<HashMap<String, Glide>>,
    /// Where each item was last laid out, for `place`.
    places: RefCell<HashMap<String, (f32, f32)>>,
    /// The per-frame memo of [`Self::active`] (frame token, answer).
    active_memo: Cell<(u64, bool)>,
}

impl Flips {
    pub fn new() -> Self {
        Self::default()
    }

    /// `key` was laid out `by` further along: it is drawn back where it was
    /// (where an earlier glide had taken it so far) and glides from there.
    pub fn moved(&self, key: &str, by: (f32, f32), now: Instant) {
        let mut glides = self.glides.borrow_mut();
        let left = glides.get(key).map_or((0., 0.), |glide| glide.offset(now));
        glides.insert(
            key.to_owned(),
            Glide {
                from: (left.0 - by.0, left.1 - by.1),
                started: now,
            },
        );
        drop(glides);
        self.invalidate();
    }

    /// Notes where `key` is laid out, gliding it from its last place if that
    /// differs (a move interrupted mid-glide continues from where it got to).
    pub fn place(&self, key: &str, place: (f32, f32), now: Instant) {
        // The steady state (the key already known) must not allocate: the
        // paint path calls this for every item of every frame.
        let previous = {
            let mut places = self.places.borrow_mut();
            match places.get_mut(key) {
                Some(slot) => {
                    let previous = *slot;
                    *slot = place;
                    Some(previous)
                }
                None => {
                    places.insert(key.to_owned(), place);
                    None
                }
            }
        };
        if let Some(previous) = previous
            && previous != place
        {
            self.moved(key, (place.0 - previous.0, place.1 - previous.1), now);
        }
    }

    /// Drops the per-frame `active` memo: the glide set just changed.
    fn invalidate(&self) {
        self.active_memo.set((0, false));
    }

    /// Notes where `key` is laid out without gliding it there (it is under
    /// the pointer, or motion is reduced).
    pub fn quiet(&self, key: &str, place: (f32, f32)) {
        self.places.borrow_mut().insert(key.to_owned(), place);
        self.glides.borrow_mut().remove(key);
    }

    /// How far from its layout `key` is drawn now.
    pub fn offset(&self, key: &str, now: Instant) -> (f32, f32) {
        self.glides
            .borrow()
            .get(key)
            .map_or((0., 0.), |glide| glide.offset(now))
    }

    /// Notes where `key` is laid out this frame and returns how far from
    /// there it is drawn: the paint-time half of a FLIP item (`FlipItem`),
    /// which knows its place only once it has bounds.
    pub fn at(&self, key: &str, place: (f32, f32), now: Instant) -> (f32, f32) {
        self.place(key, place, now);
        self.offset(key, now)
    }

    /// Forgets every key but `keep` (the items no longer built, ghosts
    /// included, leave nothing behind).
    pub fn retain(&self, keep: &[String]) {
        let keep: std::collections::HashSet<&str> = keep.iter().map(String::as_str).collect();
        self.places
            .borrow_mut()
            .retain(|key, _| keep.contains(key.as_str()));
        self.glides
            .borrow_mut()
            .retain(|key, _| keep.contains(key.as_str()));
        self.invalidate();
    }

    /// Whether anything still glides; finished glides are dropped. The
    /// answer is computed once per frame (the memo) — `note_frame` asks it
    /// for every item built.
    pub fn active(&self, now: Instant) -> bool {
        let token = frame_token();
        let (memo_token, memo_answer) = self.active_memo.get();
        if memo_token == token {
            return memo_answer;
        }
        let mut glides = self.glides.borrow_mut();
        glides.retain(|_, glide| {
            now < glide.started + std::time::Duration::from_millis(flip::GLIDE_MS)
        });
        let answer = !glides.is_empty();
        self.active_memo.set((token, answer));
        answer
    }

    /// Forgets every place and glide (the items were laid out anew).
    pub fn clear(&self) {
        self.glides.borrow_mut().clear();
        self.places.borrow_mut().clear();
        self.invalidate();
    }
}

/// A FLIP item: laid out at `place` (its top-left in the container) and
/// painted gliding from where it was. Layout and hit testing stay at the new
/// place; only the drawing moves.
pub fn flip_item(
    flips: &Flips,
    key: &str,
    place: (f32, f32),
    child: impl IntoElement,
    cx: &gpui_kit::App,
) -> Div {
    let now = Instant::now();
    if cx.reduce_motion() {
        flips.quiet(key, place);
    } else {
        flips.place(key, place, now);
    }
    let (dx, dy) = flips.offset(key, now);
    let body = div().relative().child(child);
    if dx == 0. && dy == 0. {
        body
    } else {
        body.paint_transform(gpui_kit::LiveTransformValue {
            offset: point(px(dx), px(dy)),
            ..gpui_kit::LiveTransformValue::default()
        })
    }
}

// ---------------------------------------------------------------------------
// ENTER / LEAVE: one keyed list's entrances and ghost exits
// ---------------------------------------------------------------------------

/// The paint pose of one list item (its opacity and scale).
#[derive(Clone, Copy)]
pub struct ItemPose {
    pub opacity: f32,
    pub scale: f32,
}

impl ItemPose {
    /// A settled item.
    pub fn rest() -> Self {
        Self {
            opacity: 1.,
            scale: 1.,
        }
    }
}

#[derive(Clone, Copy)]
struct ItemState {
    /// When the key first showed (its entrance clock); `None` when it was
    /// primed on screen ([`EnterLeave::prime`]) and never animated.
    born: Option<Instant>,
    /// When the key left the data (its exit clock).
    left: Option<Instant>,
    /// The key's place in the batch that let it enter, not in the list: a
    /// load-more's appended cards stagger over their own batch (230 ms +
    /// 30 ms between them), not from the whole list's ranks — which put the
    /// cards of a late page up to a second behind their layout.
    enter_rank: usize,
}

/// Stagger incremental additions only. Large batches appear together.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EnterPolicy {
    /// A batch of at most `flip::ENTER_BATCH_MAX` entering keys plays its
    /// stagger; a larger batch — a whole column loading at once — shows at
    /// once.
    Incremental,
    /// Prime every key immediately for bulk loads such as episode tiles.
    Never,
}

/// Track a keyed list's entrances and exits (Argus `cpu_motion.rs:45-48`).
/// Build every key returned by [`Self::sync`], including fading items, and
/// wrap each with [`enter_leave`]. A returning key can interrupt its exit.
pub struct EnterLeave {
    name: String,
    states: RefCell<HashMap<String, ItemState>>,
    policy: EnterPolicy,
    /// The per-frame memo of [`Self::active`] (frame token, answer).
    active_memo: Cell<(u64, bool)>,
}

impl EnterLeave {
    /// `name` keys this list's clocks (two lists on one page never share).
    pub fn new(name: &str) -> Self {
        Self::with_policy(name, EnterPolicy::Incremental)
    }

    /// Like [`Self::new`], with the list's entrance policy.
    pub fn with_policy(name: &str, policy: EnterPolicy) -> Self {
        Self {
            name: name.to_owned(),
            states: RefCell::new(HashMap::new()),
            policy,
            active_memo: Cell::new((0, false)),
        }
    }

    /// Marks `present` as already on screen (the first layout): no entrance
    /// plays for them until they leave and come back.
    pub fn prime(&self, present: &[String]) {
        let mut states = self.states.borrow_mut();
        for key in present {
            states.insert(
                key.clone(),
                ItemState {
                    born: None,
                    left: None,
                    enter_rank: 0,
                },
            );
        }
    }

    /// Registers the keys present in the data this frame and returns what to
    /// build: the present keys (in order) followed by the leaving ghosts
    /// still fading out. Finished exits are dropped here.
    pub fn sync(&self, present: &[String], reduce_motion: bool) -> Vec<String> {
        let now = Instant::now();
        let mut states = self.states.borrow_mut();
        let here: std::collections::HashSet<&str> = present.iter().map(String::as_str).collect();
        // Keys entering this call: new ones, and ones coming back mid-exit.
        let entering = present
            .iter()
            .filter(|key| {
                states
                    .get(key.as_str())
                    .is_none_or(|state| state.left.is_some())
            })
            .count();
        // The batch rule: a bulk batch shows at
        // once — no entrance clock, so `pose` reads it as primed.
        let animate = self.policy == EnterPolicy::Incremental
            && flip::enter_batch_animates(entering)
            && !reduce_motion;
        // Entrances stagger across this call's entering keys only (their
        // place in the batch — see `ItemState::enter_rank`).
        let mut enter_rank = 0;
        for key in present {
            match states.get_mut(key) {
                None => {
                    states.insert(
                        key.clone(),
                        ItemState {
                            born: animate.then_some(now),
                            left: None,
                            enter_rank,
                        },
                    );
                    enter_rank += 1;
                }
                Some(state) => {
                    // A key that returns mid-exit enters again.
                    if state.left.is_some() {
                        state.born = animate.then_some(now);
                        state.enter_rank = enter_rank;
                        enter_rank += 1;
                    }
                    state.left = None;
                }
            }
        }
        // Keys that left the data start their exit clock.
        let leaving: Vec<String> = states
            .keys()
            .filter(|key| !here.contains(key.as_str()))
            .cloned()
            .collect();
        for key in &leaving {
            if let Some(state) = states.get_mut(key)
                && state.left.is_none()
            {
                state.left = Some(now);
            }
        }
        if reduce_motion {
            // Reduced motion has no exit either: the leaving keys are gone
            // this frame, not kept as an 83 ms ghost that `pose` would draw
            // at rest (full opacity) while `active` reports nothing left.
            states.retain(|key, _| here.contains(key.as_str()));
        } else {
            states.retain(|_, state| {
                state
                    .left
                    .is_none_or(|at| at.elapsed().as_secs_f32() * 1000. < flip::LEAVE_MS as f32)
            });
        }
        // Only the exits still fading are ghosts this frame: the drop above
        // is what keeps a finished exit from being built one frame too many
        // (a ghost that pops back to full opacity at its end).
        let mut ghosts: Vec<String> = states
            .keys()
            .filter(|key| !here.contains(key.as_str()))
            .cloned()
            .collect();
        ghosts.sort();
        let mut out = present.to_vec();
        out.extend(ghosts);
        out
    }

    /// The paint pose of `key` (wrapped by [`enter_leave`]): an entering item
    /// fades in over `ENTER_MS` from `VIEW_IN_SCALE`, starting
    /// `stagger(enter_rank, 30 ms)` late — `enter_rank` its place in the
    /// batch that let it in (`ItemState::enter_rank`), so a page appended
    /// at the list's tail staggers over its own cards; a leaving ghost fades
    /// out linearly over `LEAVE_MS`.
    pub fn pose(&self, key: &str, _rank: usize, cx: &gpui_kit::App) -> ItemPose {
        if cx.reduce_motion() {
            return ItemPose::rest();
        }
        let Some(state) = self.states.borrow().get(key).copied() else {
            return ItemPose::rest();
        };
        if let Some(at) = state.left {
            let alpha = flip::leave_alpha(at.elapsed().as_secs_f32() * 1000.);
            return ItemPose {
                opacity: alpha,
                scale: 1.,
            };
        }
        match state.born {
            None => ItemPose::rest(),
            Some(at) => {
                let elapsed = at.elapsed().as_secs_f32() * 1000.;
                let delay =
                    flip::stagger(state.enter_rank, flip::ENTER_STAGGER_MS, u64::MAX) as f32;
                let alpha = flip::enter_alpha(elapsed, delay);
                ItemPose {
                    opacity: alpha,
                    scale: flip::view_in_scale(alpha),
                }
            }
        }
    }

    /// Whether an entrance or exit is still playing: the frame needs another
    /// paint (`window.request_animation_frame()`). Computed once per frame
    /// (the memo) — `note_frame` asks it for every item built.
    pub fn active(&self, cx: &gpui_kit::App) -> bool {
        if cx.reduce_motion() {
            return false;
        }
        let token = frame_token();
        let (memo_token, memo_answer) = self.active_memo.get();
        if memo_token == token {
            return memo_answer;
        }
        // A staggered entrance ends at most one full stagger span after the
        // first card's (the enter ranks run over each batch, so the span is
        // bounded by the number of keys).
        let enter_span = flip::ENTER_MS as f32
            + flip::ENTER_STAGGER_MS as f32 * self.states.borrow().len().max(1) as f32;
        let answer = self.states.borrow().values().any(|state| match state {
            ItemState {
                born: Some(at),
                left: None,
                ..
            } => at.elapsed().as_secs_f32() * 1000. < enter_span,
            ItemState { left: Some(at), .. } => {
                at.elapsed().as_secs_f32() * 1000. < flip::LEAVE_MS as f32
            }
            _ => false,
        });
        self.active_memo.set((token, answer));
        answer
    }

    /// Forgets every clock (the list was rebuilt from scratch).
    pub fn clear(&self) {
        self.states.borrow_mut().clear();
        self.active_memo.set((0, false));
    }

    /// The list's name: two lists on one page never share clocks.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// One list item in its [`EnterLeave`] pose: faded in with its staggered
/// entrance, or out linearly while its key leaves. Paint only — the list
/// keeps the ghost in its layout until `sync` drops it.
pub fn enter_leave(
    list: &EnterLeave,
    key: &str,
    rank: usize,
    child: impl IntoElement,
    cx: &gpui_kit::App,
) -> Div {
    let pose = list.pose(key, rank, cx);
    let body = div().relative().child(child);
    if pose.opacity >= 1. && pose.scale == 1. {
        body
    } else {
        body.paint_transform(gpui_kit::LiveTransformValue::zoom(pose.scale, pose.opacity))
    }
}

// ---------------------------------------------------------------------------
// View crossfade: one whole view replaced by another
// ---------------------------------------------------------------------------

/// The pose pair of a crossfade between data generations (Argus
/// `cpu_motion.rs:154-166`): `incoming` is the new view's presence, `outgoing`
/// the old view's remaining opacity.
#[derive(Clone, Copy, Default)]
pub struct Crossfade {
    pub incoming: f32,
    pub outgoing: f32,
}

impl Crossfade {
    /// The incoming view's paint transform: faded in from a slight zoom.
    pub fn in_transform(self) -> gpui_kit::LiveTransformValue {
        gpui_kit::LiveTransformValue::zoom(flip::view_in_scale(self.incoming), self.incoming)
    }

    /// The outgoing view's opacity (linear `VIEW_OUT_MS`).
    pub fn out_opacity(self) -> f32 {
        self.outgoing
    }

    /// The old view can go once its fade has played out.
    pub fn done(self) -> bool {
        self.incoming >= 1. && self.outgoing <= 0.
    }
}

/// One view's crossfade between data generations: the page registers the
/// generation of data it draws (`0`, `1`, … — whatever changes when the set
/// is replaced) and paints the new view with [`Crossfade::in_transform`] and
/// the retained old one with [`Crossfade::out_opacity`].
pub struct ViewCrossfade {
    generation: Cell<Option<u64>>,
    /// When the current generation came in (its two clocks); `None` before
    /// the first generation, which arrives without animating.
    started: Cell<Option<Instant>>,
}

impl ViewCrossfade {
    pub fn new() -> Self {
        Self {
            generation: Cell::new(None),
            started: Cell::new(None),
        }
    }

    /// Registers the data `generation` this frame and samples the crossfade.
    pub fn sample(&self, generation: u64, cx: &gpui_kit::App) -> Crossfade {
        let now = Instant::now();
        if self.generation.get() != Some(generation) {
            self.started.set(if self.generation.get().is_some() {
                Some(now)
            } else {
                // The first generation is the page arriving, not a switch.
                None
            });
            self.generation.set(Some(generation));
        }
        let Some(at) = self.started.get() else {
            return Crossfade {
                incoming: 1.,
                outgoing: 0.,
            };
        };
        if cx.reduce_motion() {
            self.started.set(None);
            return Crossfade {
                incoming: 1.,
                outgoing: 0.,
            };
        }
        let elapsed = at.elapsed().as_secs_f32() * 1000.;
        Crossfade {
            incoming: flip::glide(0., 1., elapsed / flip::VIEW_IN_MS as f32),
            outgoing: flip::leave_alpha(elapsed),
        }
    }
}

impl Default for ViewCrossfade {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// FOLD: a container folding its content and the gap above it away
// ---------------------------------------------------------------------------

/// Folds `content` away while `open` is false and unfolds it, `delay` ms
/// later, when it turns true: its height eases between none and its own,
/// the content fading in as there is room for it and sliding into place
/// (`FOLD_SLIDE` px). `gap` is the room its parent keeps above it, folded
/// away with it. None once folded; `content` is needed while it folds away,
/// too. Under reduced motion it shows and goes at once. (Argus
/// `pages/section_rail.rs:99-161` 1:1.)
pub fn folding(
    id: SharedString,
    open: bool,
    delay: u64,
    gap: f32,
    content: AnyElement,
    window: &mut Window,
    cx: &mut Context<View>,
) -> Option<AnyElement> {
    let policy = if open {
        theme::fluent(flip::FOLD_OPEN_MS, theme::ease_move)
            .delay(std::time::Duration::from_millis(delay))
    } else {
        theme::fluent(flip::FOLD_CLOSE_MS, theme::ease_move)
    };
    let unfolded = gpui_kit::base::motion::transition(
        id.clone(),
        if open { 1f32 } else { 0. },
        policy,
        window,
        cx,
    );
    // The content's height as last laid out, its gap included: what an
    // unfolding eases to. Unknown before it is first laid out, which is in
    // the first frame of its first unfolding, all but closed anyway.
    let height = window
        .use_keyed_state(SharedString::from(format!("{id}-height")), cx, |_, _| {
            Rc::new(Cell::new(0f32))
        })
        .read(cx)
        .clone();
    if !open && unfolded <= 0. {
        return None;
    }
    let measured = height.clone();
    let content = div()
        .relative()
        .flex_shrink_0()
        .pt(px(gap))
        .child(content)
        .child(
            canvas(
                move |bounds, _, _| measured.set(f32::from(bounds.size.height)),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
    // Over the gap above it, which its content keeps instead.
    let frame = div().id(id).mt(px(-gap)).flex().flex_col();
    if open && unfolded >= 1. {
        return Some(frame.child(content).into_any_element());
    }
    // The content shows once there is room for some of it, and leaves
    // before the room does.
    let shown = ((unfolded - 0.2) / 0.8).clamp(0., 1.);
    Some(
        frame
            .h(px(height.get() * unfolded))
            .overflow_hidden()
            .child(
                content
                    .opacity(shown)
                    .top(px((unfolded - 1.) * flip::FOLD_SLIDE)),
            )
            .into_any_element(),
    )
}

// ---------------------------------------------------------------------------
// Keyed list: one page list's GLIDE + ENTER/LEAVE, ghost data kept
// ---------------------------------------------------------------------------

static FLIP_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The render-frame token: the per-frame memos below answer "is anything
/// still animating" once per frame instead of once per built item (a list
/// of a thousand tiles asked the question a thousand times per frame).
static FRAME_TOKEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Starts a new render frame for the per-frame memos (`begin_frame_ids`).
pub(crate) fn tick_frame() {
    FRAME_TOKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

fn frame_token() -> u64 {
    FRAME_TOKEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Consume the next-frame request. Active animations renew it on each frame.
pub(crate) fn flip_busy() -> bool {
    FLIP_BUSY.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Notes that a frame needs another paint (a crossfade mid-play).
pub(crate) fn flip_frame_soon() {
    FLIP_BUSY.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// One item of a keyed list's build order: its stable key (a `subject_id`,
/// a site key — never frame-derived, the element-id rule), its data, and
/// whether it is a leaving ghost drawn over the list.
pub struct ListItem<T> {
    pub key: String,
    pub value: T,
    pub ghost: bool,
}

/// Each item's last laid-out box (x, y, w, h) keyed by item key.
type FlippedBoxes = Rc<RefCell<HashMap<String, (f32, f32, f32, f32)>>>;

/// One keyed list's choreography (Argus `flip.rs:10-70` +
/// `pages/performance/cpu_motion.rs:45-48`): the page hands it the data
/// present this frame ([`sync`](Self::sync)) and wraps what that returns —
/// the present items with [`item`](Self::item), the leaving ghosts with
/// [`ghost`](Self::ghost). A leaving item's data is kept until `sync` drops
/// its key, so the ghost can be drawn to the end of its fade.
pub struct KeyedList<T> {
    flips: Rc<Flips>,
    enter: EnterLeave,
    /// The data of every key built this frame, ghosts included.
    data: RefCell<HashMap<String, T>>,
    /// Where the list's box is drawn: item places count from it, so a
    /// scroll moves the box and the items together and never glides
    /// (Argus keeps scroll frames out of its glides the same way,
    /// `flip::isolate_glides`).
    origin: Rc<Cell<(f32, f32)>>,
    /// Each item's last laid-out box, relative to the box: where a leaving
    /// ghost is drawn over the list.
    boxes: FlippedBoxes,
    /// The data generation the clocks are for ([`Self::reset_on`]).
    generation: Cell<Option<u64>>,
}

impl<T: Clone> KeyedList<T> {
    /// `name` keys this list's clocks (two lists on one page never share).
    pub fn new(name: &str) -> Self {
        Self::with_policy(name, EnterPolicy::Incremental)
    }

    /// Like [`Self::new`], with the list's entrance policy (the episode
    /// tiles show at once: [`EnterPolicy::Never`]).
    pub fn with_policy(name: &str, policy: EnterPolicy) -> Self {
        Self {
            flips: Rc::new(Flips::new()),
            enter: EnterLeave::with_policy(name, policy),
            data: RefCell::new(HashMap::new()),
            origin: Rc::new(Cell::new((0., 0.))),
            boxes: Rc::new(RefCell::new(HashMap::new())),
            generation: Cell::new(None),
        }
    }

    /// Forgets everything when `generation` changes: a list replaced
    /// outright — another subject's tiles, another document's rows — never
    /// choreographs across the two sets.
    pub fn reset_on(&self, generation: u64) {
        if self.generation.get() != Some(generation) {
            self.generation.set(Some(generation));
            self.clear();
        }
    }

    /// The list's container: a relative box that notes where it is drawn,
    /// so the items' places are its own coordinates.
    pub fn container(&self, grid: Div) -> Div {
        let origin = self.origin.clone();
        grid.relative().child(
            canvas(
                move |bounds, _, _| {
                    origin.set((bounds.origin.x.as_f32(), bounds.origin.y.as_f32()));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }

    /// Registers this frame's data and returns what to build: the present
    /// items in the order given, then the leaving ghosts still fading, their
    /// data kept until their fade has played out (then `sync` drops them).
    pub fn sync(&self, items: Vec<(String, T)>, reduce_motion: bool) -> Vec<ListItem<T>> {
        let keys: Vec<String> = items.iter().map(|(key, _)| key.clone()).collect();
        let order = self.enter.sync(&keys, reduce_motion);
        let built: std::collections::HashSet<&str> = order.iter().map(String::as_str).collect();
        let present: std::collections::HashSet<&str> = keys.iter().map(String::as_str).collect();
        {
            let mut data = self.data.borrow_mut();
            data.retain(|key, _| built.contains(key.as_str()));
            for (key, value) in items {
                data.insert(key, value);
            }
        }
        self.flips.retain(&order);
        self.boxes
            .borrow_mut()
            .retain(|key, _| built.contains(key.as_str()));
        let data = self.data.borrow();
        order
            .into_iter()
            .filter_map(|key| {
                // Set lookup, not a scan: a list of a thousand items used
                // to compare this against a thousand keys each.
                let ghost = !present.contains(key.as_str());
                data.get(&key).map(|value| ListItem {
                    key,
                    value: value.clone(),
                    ghost,
                })
            })
            .collect()
    }

    /// One laid-out item: painted gliding from where it was (GLIDE 220 ms
    /// `ease_out`) and entering with its staggered fade (230 ms + 30 ms per
    /// rank) when its batch plays entrances (the policy above). `rank` is
    /// its place in the build order.
    pub fn item(
        &self,
        key: &str,
        rank: usize,
        child: impl IntoElement,
        cx: &gpui_kit::App,
    ) -> AnyElement {
        self.note_frame(cx);
        FlipItem {
            key: key.to_owned(),
            flips: self.flips.clone(),
            origin: self.origin.clone(),
            boxes: self.boxes.clone(),
            child: enter_leave(&self.enter, key, rank, child, cx).into_any_element(),
        }
        .into_any_element()
    }

    /// A leaving ghost: kept over the list where it was, fading out
    /// linearly (83 ms) before its key is dropped. An item that never
    /// painted has nothing to fade and draws nothing.
    pub fn ghost(
        &self,
        key: &str,
        rank: usize,
        child: impl IntoElement,
        cx: &gpui_kit::App,
    ) -> AnyElement {
        self.note_frame(cx);
        let box_ = self.boxes.borrow().get(key).copied();
        let Some((x, y, w, h)) = box_ else {
            return div().into_any_element();
        };
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .child(enter_leave(&self.enter, key, rank, child, cx))
            .into_any_element()
    }

    /// Marks the built items as already on screen — a whole-view swap fades
    /// the set in as one, so the cards of a new set play no entrances of
    /// their own (the ghosts of the old one still fade out).
    pub fn prime(&self, items: &[ListItem<T>]) {
        let keys: Vec<String> = items
            .iter()
            .filter(|item| !item.ghost)
            .map(|item| item.key.clone())
            .collect();
        self.enter.prime(&keys);
    }

    /// Forgets every clock, place and kept item (the list was rebuilt).
    pub fn clear(&self) {
        self.flips.clear();
        self.enter.clear();
        self.data.borrow_mut().clear();
        self.boxes.borrow_mut().clear();
    }

    /// Takes the next frame while one of the two halves is still playing.
    fn note_frame(&self, cx: &gpui_kit::App) {
        if cx.reduce_motion() {
            return;
        }
        if self.enter.active(cx) || self.flips.active(Instant::now()) {
            FLIP_BUSY.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Apply FLIP at paint time, keeping layout and hit testing at the destination.
/// Report a moving region so the renderer can reuse its contents (Argus `flip.rs`).
struct FlipItem {
    key: String,
    flips: Rc<Flips>,
    origin: Rc<Cell<(f32, f32)>>,
    boxes: FlippedBoxes,
    child: AnyElement,
}

impl Element for FlipItem {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) {
        let now = Instant::now();
        let origin = self.origin.get();
        // Places count in whole pixels: a sub-pixel jitter must not read as
        // a move and start a glide.
        let place = (
            (bounds.origin.x.as_f32() - origin.0).round(),
            (bounds.origin.y.as_f32() - origin.1).round(),
        );
        // The steady state must not allocate (a String per item per frame).
        {
            let mut boxes = self.boxes.borrow_mut();
            let value = (
                place.0,
                place.1,
                bounds.size.width.as_f32(),
                bounds.size.height.as_f32(),
            );
            match boxes.get_mut(self.key.as_str()) {
                Some(slot) => *slot = value,
                None => {
                    boxes.insert(self.key.clone(), value);
                }
            }
        }
        let (dx, dy) = if cx.reduce_motion() {
            // The keyed list's FLIP path: reduced motion forgets the place
            // (no glide clock) and draws the item at rest in its new layout.
            self.flips.quiet(&self.key, place);
            (0., 0.)
        } else {
            self.flips.at(&self.key, place, now)
        };
        if dx == 0. && dy == 0. {
            self.child.paint(window, cx);
        } else {
            // The glide started or continues during this paint — the frame
            // loop arms here, where the move is known (a build-time check
            // runs before this frame's places are measured and would let
            // the glide freeze after one frame).
            window.request_animation_frame();
            let offset = point(px(dx), px(dy));
            window.report_moving_region(stable_id(&self.key), bounds, offset);
            window.with_visual_transform(offset, 1., |window| self.child.paint(window, cx));
        }
    }
}

/// The moving-region id of a key: stable across frames (the renderer pairs
/// reports by id), unlike a pointer or an allocation address.
fn stable_id(key: &str) -> usize {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(key, &mut hasher);
    std::hash::Hasher::finish(&hasher) as usize
}
