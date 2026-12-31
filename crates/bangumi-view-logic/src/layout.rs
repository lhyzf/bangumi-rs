//! Pure layout math of the page grids (no UI types): how wide the cards of
//! an adaptive row are, given the window and the navigation rail.

use crate::nav_layout;

/// Layout chooses a role. The host applies its type scale and user preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSize {
    Micro,
    Caption,
    Body,
    Content,
    Subtitle,
    Title,
    Headline,
    Display,
}

/// Width of the side navigation column, 0 with the top navigation. `saved`
/// is the expanded width the user dragged (`Prefs::nav_width`), clamped to
/// its limits; collapsed, the column is the 48 px rail (Argus
/// `layout.rs:12-15`).
pub fn nav_width(side: bool, collapsed: bool, saved: f32) -> f32 {
    if !side {
        0.
    } else if collapsed {
        nav_layout::NAV_RAIL
    } else {
        nav_layout::clamp_nav_width(saved)
    }
}

/// Target column width for the card grid. The narrow layout always fits one column.
pub const CARD_DESIRED_WIDTH: f32 = 360.;

/// The narrow layout uses the content width after subtracting the navigation rail.
pub const CARD_NARROW_MIN_WIDTH: f32 = 420.;

/// Select the compact template by the window width left after navigation. A single
/// stretched card can use the wide template and multiple columns do not determine the
/// breakpoint.
pub fn card_narrow(window_w: f32, nav_w: f32) -> bool {
    window_w - nav_w < CARD_NARROW_MIN_WIDTH
}

/// Fit the 1020 × 1292 illustration while reserving vertical room for the localized hint.
pub fn empty_image_slot(window_w: f32, nav_w: f32) -> (f32, f32) {
    let available = window_w - nav_w - 2. * PAGE_GUTTER;
    crate::startup::figure_size(1020., 1292., available, crate::startup::WELCOME_MAX_H)
}

/// Portrait covers keep a 17:12 height-to-width ratio. Rounding the height
/// to whole pixels aligns the edge with the adjacent text rows.
pub const COVER_PORTRAIT_RATIO: f32 = 17. / 12.;

/// Portrait covers use a 17:12 height-to-width ratio rounded to whole pixels.
pub fn cover_height(cover_w: f32, portrait: bool) -> f32 {
    if portrait {
        (cover_w * COVER_PORTRAIT_RATIO).round()
    } else {
        cover_w
    }
}

/// Supporting text and the status pill share a type size in both templates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardMetrics {
    /// The cover frame's width: `Stretch=UniformToFill`, `CornerRadius=2`
    /// (100 / 75).
    pub cover: f32,
    /// Square covers use their width. Portrait covers use [`cover_height`].
    pub cover_h: f32,
    /// The gap between cover and text column — the image's right `Margin`
    /// (`0,0,10,0` / `0,0,6,0`).
    pub cover_gap: f32,
    pub title: TextSize,
    pub sub: TextSize,
    pub pill: TextSize,
    /// Half the pill height produces a capsule.
    pub pill_radius: f32,
    /// Status pill horizontal padding (the label's `Margin` 6 / 5).
    pub pill_pad: f32,
    /// Both bottom-row actions share a height so the glyph and text buttons align.
    pub btn_h: f32,
}

/// The card template's metrics for the adaptive row of a `window_w`-wide
/// window beside `nav_w` of side navigation: the Narrow numbers exactly
/// when the effective width (window minus the side navigation's
/// occupancy) falls below [`CARD_NARROW_MIN_WIDTH`] ([`card_narrow`], the
/// one criterion — neither the column count nor the drawn card width
/// participates), and a `portrait` cover growing the frame's height at
/// its unchanged width ([`cover_height`]).
pub fn card_metrics(window_w: f32, nav_w: f32, portrait: bool) -> CardMetrics {
    let (cover, cover_gap, title, sub, pill_radius, pill_pad, btn_h) =
        if card_narrow(window_w, nav_w) {
            (75., 6., TextSize::Subtitle, TextSize::Caption, 7.5, 5., 22.)
        } else {
            (100., 10., TextSize::Title, TextSize::Content, 10., 6., 28.)
        };
    CardMetrics {
        cover,
        cover_h: cover_height(cover, portrait),
        cover_gap,
        title,
        sub,
        pill: sub,
        pill_radius,
        pill_pad,
        btn_h,
    }
}

/// Responsive metrics shared by the episode header variants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EpisodeMetrics {
    /// Cover width (150 / 75).
    pub cover_w: f32,
    /// Cover height (214 / 107).
    pub cover_h: f32,
    /// Minimum room beside the cover before the text column wraps below it.
    pub min_col_w: f32,
    pub title: TextSize,
    pub air: TextSize,
    pub collection: TextSize,
    pub score: TextSize,
    pub score_desc: TextSize,
    pub count: TextSize,
    /// Space below the score label, before the sites and collection row.
    pub score_bottom_gap: f32,
    /// Show the vote distribution only in the widest tier.
    pub histogram: bool,
}

/// An expanded navigation rail reduces the space available to the episode header.
pub fn episode_metrics(window_w: f32, nav_w: f32) -> EpisodeMetrics {
    let effective_w = window_w - nav_w;
    if effective_w < 400. {
        EpisodeMetrics {
            cover_w: 75.,
            cover_h: 107.,
            min_col_w: 104.,
            title: TextSize::Subtitle,
            air: TextSize::Caption,
            collection: TextSize::Caption,
            score: TextSize::Headline,
            score_desc: TextSize::Caption,
            count: TextSize::Caption,
            // The site button already lifts the compact score above the statistics.
            score_bottom_gap: 4.,
            histogram: false,
        }
    } else {
        EpisodeMetrics {
            cover_w: 150.,
            cover_h: 214.,
            min_col_w: 168.,
            title: TextSize::Headline,
            air: TextSize::Content,
            collection: TextSize::Content,
            score: TextSize::Display,
            score_desc: TextSize::Subtitle,
            count: TextSize::Content,
            // Account for GPUI line boxes when aligning the score with the histogram.
            score_bottom_gap: 15.,
            histogram: effective_w >= 600.,
        }
    }
}

/// Space between the cover and its adjacent column.
pub const EPISODE_HEADER_GAP: f32 = 5.;

/// The text and hover hint use the same width. Reserve the site button's space even when
/// the right column wraps below the cover.
pub fn episode_collection_room(row_w: f32, cover_w: f32, min_col_w: f32, site_w: f32) -> f32 {
    let beside = row_w - cover_w - EPISODE_HEADER_GAP;
    let column = if beside >= min_col_w { beside } else { row_w };
    (column - site_w).max(0.)
}

/// Minimum content width when the window has enough room.
pub const EP_PANEL_MIN_WIDTH: f32 = 160.;

/// Long titles and metadata wrap at the panel's maximum width.
pub const EP_PANEL_MAX_WIDTH: f32 = 280.;

/// Size the panel to its contents within the preferred bounds. A smaller window takes
/// precedence over the minimum.
pub fn episode_panel_width(natural: f32, avail: f32) -> f32 {
    let avail = avail.max(0.);
    natural
        .clamp(EP_PANEL_MIN_WIDTH, EP_PANEL_MAX_WIDTH)
        .min(avail)
}

/// Shared horizontal inset for pages containing card grids.
pub const PAGE_GUTTER: f32 = 12.;

/// Use the grid width after page insets. All rows share the same column width, including a
/// partial final row.
pub fn card_column_width(window_w: f32, nav_w: f32) -> f32 {
    card_column_width_in(window_w - nav_w - 2. * PAGE_GUTTER)
}

/// Round the available width divided by the target width to the nearest even integer at
/// midpoints. The target determines the count. [`card_fill_width`] then stretches or
/// shrinks each column to fill the row.
pub fn card_columns(avail: f32) -> f32 {
    (round_half_to_even(avail / CARD_DESIRED_WIDTH)).max(1.0)
}

/// Correct half-away-from-zero rounding only at odd midpoints to choose the even neighbor.
fn round_half_to_even(x: f32) -> f32 {
    let r = x.round();
    if (x - r).abs() == 0.5 && r % 2. != 0. {
        r - r.signum()
    } else {
        r
    }
}

/// Leave a two-pixel gap between adjacent cards.
pub const CARD_ITEM_MARGIN: f32 = 2.;

/// Divide the available width equally and subtract the per-item margin. Clamp degenerate
/// results to zero.
pub fn card_fill_width(avail: f32, columns: f32) -> f32 {
    ((avail / columns).floor() - CARD_ITEM_MARGIN).max(0.)
}

/// The column width of an adaptive row in a given content width — the
/// window side of the formula already took out the page padding (one
/// `Padding="12,0,12,8"` frame for every 条目卡 page — the schedule page's
/// margins match the progress/collection pages).
pub fn card_column_width_in(avail: f32) -> f32 {
    card_fill_width(avail, card_columns(avail))
}

/// Use the same clipped width for drawing and tooltip detection after subtracting padding,
/// cover and gap.
pub fn card_text_width(card_w: f32, m: CardMetrics) -> f32 {
    (card_w - 10. - m.cover - m.cover_gap).max(0.)
}

// During the sidebar transition (`shell/nav.rs::sidebar`), choose the column
// count from the target width but size the cards for the current frame.
// Using target card widths too early can briefly collapse two columns to one.

/// The card column width while the side navigation's width morphs between
/// `nav_target` (the layout the toggle chose) and `nav_drawn` (the width the
/// rail draws this frame).
pub fn card_column_width_morph(window_w: f32, nav_target: f32, nav_drawn: f32) -> f32 {
    card_fill_width(
        window_w - nav_drawn - 2. * PAGE_GUTTER,
        card_columns(window_w - nav_target - 2. * PAGE_GUTTER),
    )
}

/// [`wrap_item_width`] under the same frozen-columns rule (the detail page's
/// 角色/演职 rows).
pub fn wrap_item_width_morph(
    window_w: f32,
    nav_target: f32,
    nav_drawn: f32,
    gap: f32,
    target: f32,
) -> f32 {
    wrap_fill_width(
        window_w - nav_drawn - 2. * PAGE_GUTTER,
        wrap_columns(window_w - nav_target - 2. * PAGE_GUTTER, target),
        gap,
    )
}

/// Clamp the pinned heading against its successor. Sample both viewport positions during
/// prepaint after scrolling advances, or the heading lags a glide frame. See
/// `widgets/group_sticky.rs`.
pub fn sticky_head_shift(slot_top: f32, next_top: Option<f32>, head_h: f32) -> f32 {
    let pinned = slot_top.min(0.);
    let pushed = next_top.map_or(0., |next| (next - head_h).min(0.));
    (pinned.max(pushed) - slot_top).max(0.)
}

/// The bottom of the heading-covered band on one frame — the band's own
/// last edge, i.e. the rule's bottom edge. Stuck, the band is the pinned
/// heading's own box and the line is `head_h`; pushed out, the band touches
/// the next group's in-flow heading and the covered run is the pair of boxes
/// `[y_c, y_c + 2·head_h]`, the line its bottom. An in-flow heading's band
/// is its own slot, below where its cards start, so the line clips nothing.
///
/// The **card layer's clip line** sits [`HeadMetrics::content_gap`] below
/// this edge ([`HeadMetrics::clip_below_band`], applied in [`sticky_frame`]):
/// the gap strip between the rule and the cards stays clear at rest and
/// under scroll alike (a small gap stays between the rule and the scrolling
/// content, and the clip never crosses the gap or the rule).
///
/// The frame contract is [`sticky_head_shift`]'s: the inputs must be
/// sampled where the content paints **this frame**. The pinned heading
/// (`widgets/group_sticky.rs::PinnedHead`) and the card layer's clip line
/// both resolve from this pair in the frame's prepaint, so the clip line is
/// the drawn band's bottom plus the gap on the same frame by construction —
/// never a frame or a glide step apart (卡片在标题带下消失与吸顶带底严格同帧).
pub fn sticky_band_line(slot_top: f32, next_top: Option<f32>, head_h: f32) -> f32 {
    let bottom = slot_top + sticky_head_shift(slot_top, next_top, head_h) + head_h;
    match next_top {
        // The band's bottom reaching the next group's box top means the
        // push-out has the two heading boxes touching: extend the covered
        // run through the arriving heading's box.
        Some(next) if bottom >= next => next + head_h,
        _ => bottom,
    }
}

/// Which of a group's two heading mounts draws on one frame — the sticky
/// hand-over's visibility table (one entry per group per frame):
///
/// | this frame's slot | in-flow twin | sticky twin |
/// | --- | --- | --- |
/// | `slot_top >= 0` (in flow) | draws at its slot | hidden |
/// | `slot_top < 0` (stuck / being pushed out) | hidden | draws at the pinned line |
///
/// Exactly one mount draws for a group on every frame — two title elements
/// on screen only while the push-out hand-over has two groups engaged, one
/// per group — and the swap happens at `slot_top == 0`, where both draw the
/// same line, so the hand-over is seamless. The decision is pure geometry
/// of **one frame**: `shift > 0` exactly when `slot_top < 0`, so the gate
/// needs no look-ahead. What overlapped the titles in the report was
/// deciding from a probe's last-frame estimate while the drawn position
/// came from this frame (and a push line read a frame behind the arriving
/// group's layout): two copies of a heading — or a pushed one over the
/// arriving one — then share the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeadMount {
    /// The laid-out heading draws at its slot.
    InFlow,
    /// The sticky twin draws at `y` (its box top in view space).
    Pinned { y: f32 },
}

/// One frame's sticky resolution for one group: which mount draws, and the
/// card layer's clip line when the heading-covered run reaches the top of
/// the view. Both come from the same frame's geometry, so the drawn band and
/// the clip line can only agree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickyFrame {
    pub mount: HeadMount,
    /// The line the card layer clips to (`widgets/clip.rs::visual_clip_below`)
    /// in view space: the covered run's bottom plus the heading's content
    /// gap ([`HeadMetrics::clip_below_band`]) — the strip between the rule
    /// and the cards stays clear however the cards scroll. `None` when the
    /// run leaves the view top alone (an in-flow heading's band lies below
    /// it and clips nothing).
    pub clip_line: Option<f32>,
}

/// Whether the laid-out twin draws this frame — the visibility table's
/// in-flow row. The mount choice needs no look-ahead:
/// [`sticky_head_shift`] is positive exactly when `slot_top` is negative
/// (for real group geometry), so a gate may decide from its own painted
/// box alone.
pub fn in_flow_mount(slot_top: f32) -> bool {
    slot_top >= 0.
}

/// Resolve one group's heading mounts for one frame (the visibility table
/// of [`HeadMount`]). `slot_top` and `next_top` are the group's and the
/// next group's box tops in view space **this frame**; `head_h` the heading
/// box's height and `content_gap` its [`HeadMetrics::content_gap`] (the
/// strip below the rule, kept clear of cards).
pub fn sticky_frame(
    slot_top: f32,
    next_top: Option<f32>,
    head_h: f32,
    content_gap: f32,
) -> StickyFrame {
    let shift = sticky_head_shift(slot_top, next_top, head_h);
    let y = slot_top + shift;
    let bottom = sticky_band_line(slot_top, next_top, head_h);
    StickyFrame {
        mount: if in_flow_mount(slot_top) {
            HeadMount::InFlow
        } else {
            HeadMount::Pinned { y }
        },
        // The run covers the view top when its box top sits at or above it
        // while its bottom is below: exactly the frames where something
        // scrolls under a heading and must not paint there. The clip line
        // sits the content gap below the run's bottom, so the cut edge of
        // the cards never enters the gap strip and never touches the rule.
        clip_line: if y <= 0. && bottom > 0. {
            Some(bottom + content_gap)
        } else {
            None
        },
    }
}

/// Resolve both heading mounts from the same view-space slot per group.
/// At deep offsets `(x - s) + s` in f32 can round a slightly negative `x`
/// to zero. Comparing different readings can hide both mounts at once.
/// See `a_probe_round_trip_is_not_sign_stable_near_zero`.
///
/// A missing slot hides the group heading until the first measurement.
/// The next slot supplies the push-off boundary, absent for the last group.
pub fn mount_table(
    slots: &[Option<f32>],
    head_h: f32,
    content_gap: f32,
) -> Vec<Option<StickyFrame>> {
    slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let slot = (*slot)?;
            let next = slots.get(index + 1).copied().flatten();
            Some(sticky_frame(slot, next, head_h, content_gap))
        })
        .collect()
}

/// People grids fit whole columns at the target width, with at least one column even in a
/// degenerate viewport.
pub fn wrap_columns(avail: f32, target: f32) -> f32 {
    if avail <= 0. {
        1.
    } else {
        (avail / target.min(avail)).floor().max(1.)
    }
}

/// Subtract spacing before dividing the width and round down to avoid wrapping the final
/// item onto another line.
pub fn wrap_fill_width(avail: f32, columns: f32, gap: f32) -> f32 {
    (((avail - (columns - 1.) * gap) / columns).floor() - 1.).max(180.)
}

/// Recompute the column count and stretched item width as the detail viewport changes.
pub fn wrap_item_width(window_w: f32, nav_w: f32, gap: f32, target: f32) -> f32 {
    let avail = window_w - nav_w - 2. * PAGE_GUTTER;
    wrap_fill_width(avail, wrap_columns(avail, target), gap)
}

// ---------------------------------------------------------------------------
// Status segmented track geometry
// ---------------------------------------------------------------------------

/// The track's 1 px stroke on each side: its border box less this on both
/// sides is the padding box the segments and the selection pill sit in.
pub const TRACK_BORDER: f32 = 1.;

/// The track's padding: the space between the stroke and the first (or
/// last) segment, equal on both ends.
pub const TRACK_PAD: f32 = 2.;

/// The gap between neighbouring segments.
pub const TRACK_GAP: f32 = 2.;

/// Split the track into whole pixels so the pill and the rounded layout agree.
/// Distribute the remainder symmetrically from the ends inward, leaving
/// both outer paddings at [`TRACK_PAD`].
pub struct SegmentTrack {
    /// Left edge of each segment.
    pub xs: Vec<f32>,
    /// Width of each segment (whole px, at most 1 px apart).
    pub ws: Vec<f32>,
}

impl SegmentTrack {
    /// Which segment's box covers `centre` px along the track. Clamped to
    /// the ends so the riding pill always reports a real segment.
    pub fn at(&self, centre: f32) -> usize {
        let mut found = 0;
        for (index, (x, w)) in self.xs.iter().zip(&self.ws).enumerate() {
            if centre < *x + *w {
                return index;
            }
            found = index;
        }
        found
    }
}

/// The geometry of a status segmented track of border-box `width` (the
/// whole control, its 1 px stroke included) and `count` equal segments.
/// `count` 0 still yields clamped one-segment math (no division by zero).
pub fn segment_track(width: f32, count: usize) -> SegmentTrack {
    let n = count.max(1);
    // Room for the segments and their gaps: the border box less both
    // strokes and both end paddings.
    let inner = (width - 2. * TRACK_BORDER - 2. * TRACK_PAD).max(0.);
    let seg_total = (inner - TRACK_GAP * (n as f32 - 1.)).max(0.);
    // The even split in whole px; the rounded remainder is spread below.
    let base = (seg_total / n as f32).floor().max(0.);
    let extra = ((seg_total - base * n as f32).round() as usize).min(n);
    let mut ws = vec![base; n];
    for index in spread_indices(n, extra) {
        ws[index] += 1.;
    }
    let mut xs = Vec::with_capacity(n);
    let mut x = TRACK_PAD;
    for w in &ws {
        xs.push(x);
        x += *w + TRACK_GAP;
    }
    // The last segment absorbs any fraction so its far edge lands exactly
    // one pad from the padding box's end (a no-op for whole-px widths).
    let end = width - 2. * TRACK_BORDER - TRACK_PAD;
    if let Some(last) = ws.last_mut() {
        *last = (end - xs[n - 1]).max(0.);
    }
    SegmentTrack { xs, ws }
}

/// The `extra` segment indices taking one more pixel of an even split:
/// pairs from the ends inward, the odd one on the middle segment (or the
/// right of centre on an even count, which has no middle). Symmetric for
/// every even draw and every odd draw on an odd count.
fn spread_indices(n: usize, extra: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(extra);
    if extra % 2 == 1 {
        out.push(n / 2);
    }
    for i in 0..extra / 2 {
        out.push(i);
        out.push(n - 1 - i);
    }
    out.sort_unstable();
    out.dedup();
    out.truncate(extra);
    out
}

/// The geometry of a text-fit segmented track: every segment keeps its own
/// width (whole px, from the label metrics) instead of splitting the track
/// evenly — the collection dialog's status bar sizes to its text and sits
/// left rather than filling the panel (the status bar sizes to its shown
/// text and sits left). The end paddings and the gaps are the even track's
/// ([`TRACK_PAD`] / [`TRACK_GAP`]).
pub fn segment_track_fit(widths: &[f32]) -> SegmentTrack {
    let mut xs = Vec::with_capacity(widths.len());
    let mut ws = Vec::with_capacity(widths.len());
    let mut x = TRACK_PAD;
    for width in widths {
        let w = width.floor().max(0.);
        ws.push(w);
        xs.push(x);
        x += w + TRACK_GAP;
    }
    SegmentTrack { xs, ws }
}

/// The border-box width a text-fit track of `widths` draws at
/// ([`segment_track_fit`]'s own arithmetic, kept in step with it).
pub fn segment_track_fit_width(widths: &[f32]) -> f32 {
    let sum: f32 = widths.iter().map(|w| w.floor().max(0.)).sum();
    let n = widths.len().max(1) as f32;
    2. * TRACK_BORDER + 2. * TRACK_PAD + sum + TRACK_GAP * (n - 1.)
}

/// Fit the segments to their labels when possible. Otherwise divide the available width
/// evenly so the entire control stays on one row.
pub fn segment_track_fit_capped(widths: &[f32], avail: f32) -> (SegmentTrack, f32) {
    let fit = segment_track_fit_width(widths);
    if fit <= avail {
        (segment_track_fit(widths), fit)
    } else {
        let width = avail.max(0.);
        (segment_track(width, widths.len()), width)
    }
}

// ---------------------------------------------------------------------------
// Scroll container / scrollbar math
// ---------------------------------------------------------------------------

/// The GPUI scroll offset convention is pinned here: the offset is 0 at the
/// top and **goes more negative as you scroll down** (`ScrollHandle::
/// set_offset`, `elements/div.rs` clamps it to `[-max_scroll, 0]`). The
/// scrollbar works in the non-negative distance from the top instead, and
/// every signed↔distance conversion goes through these two functions so the
/// convention cannot drift back apart in one caller.
pub fn scroll_distance(offset_y: f32) -> f32 {
    (-offset_y).max(0.)
}

/// The scroll offset for a non-negative scroll `distance`, clamped to the
/// scroll range `0 ..= max_scroll` (offsets stay 0 or negative).
pub fn offset_y_of(distance: f32, max_scroll: f32) -> f32 {
    -(distance.clamp(0., max_scroll.max(0.)))
}

/// Thumb length of a vertical bar: the visible share of the content (Blink),
/// rounded and truncated like the platform's at `min_thumb` and `track`
/// (0 while the container cannot scroll).
pub fn thumb_len(viewport: f32, max_scroll: f32, min_thumb: f32, track: f32) -> f32 {
    if max_scroll <= 0. {
        0.
    } else {
        (viewport / (viewport + max_scroll) * track)
            .round()
            .max(min_thumb)
            .min(track)
    }
}

/// Thumb top along the track for the scroll `distance` (0 ..= max_scroll).
pub fn thumb_pos(distance: f32, max_scroll: f32, track: f32, thumb: f32) -> f32 {
    if max_scroll > 0. {
        (distance * (track - thumb) / max_scroll).max(0.)
    } else {
        0.
    }
}

/// The scroll distance that puts the thumb's start at `thumb_top` along the
/// track — the inverse of [`thumb_pos`] (Argus `scrollbar.rs:84-88`
/// `offset_for_thumb`). `thumb_top` beyond the thumb's travel clamps to the
/// scroll range, so a drag past either end lands on that end and comes back.
pub fn distance_for_thumb(thumb_top: f32, max_scroll: f32, track: f32, thumb: f32) -> f32 {
    let travel = track - thumb;
    if travel <= 0. {
        0.
    } else {
        (thumb_top / travel * max_scroll).clamp(0., max_scroll.max(0.))
    }
}

/// Whether a press at `pointer` along the track is on the thumb starting at
/// `thumb_top`. Both are track-local, one frame's geometry (Argus
/// `scrollbar.rs:493` `geometry.thumb.contains`): the thumb's own span, no
/// shifted band around it.
pub fn thumb_contains(thumb_top: f32, thumb: f32, pointer: f32) -> bool {
    (thumb_top..thumb_top + thumb).contains(&pointer)
}

/// The scroll distance one page step away in `direction` (±1) by `page` of
/// the viewport (Chromium's fraction), clamped to the scroll range.
pub fn page_step(distance: f32, direction: f32, page: f32, viewport: f32, max_scroll: f32) -> f32 {
    (distance + direction * page * viewport).clamp(0., max_scroll.max(0.))
}

/// The scroll distance a track press pages to (Argus `scrollbar.rs:581-605`
/// `page_toward`): `at` is the press along the track and `distance` where the
/// offset is *heading* — a running page step's target — so the thumb's span
/// is the one that target will show, not the one mid-glide. A press already
/// under that thumb does nothing (`None`); otherwise one `page` step of the
/// viewport goes toward the press, clamped to the scroll range.
pub fn page_toward(
    distance: f32,
    max_scroll: f32,
    track: f32,
    thumb: f32,
    at: f32,
    page: f32,
    viewport: f32,
) -> Option<f32> {
    let start = thumb_pos(distance, max_scroll, track, thumb);
    if thumb_contains(start, thumb, at) {
        return None;
    }
    let direction = if at < start { -1. } else { 1. };
    Some(page_step(distance, direction, page, viewport, max_scroll))
}

/// The thumb face's inset from the gutter's edge: 3 px at rest, 2 px while
/// the pointer is on the thumb or it is held — hover and dragging widen it
/// (Argus `scrollbar.rs` `paint`: `let inset = px(if active { 2. } else
/// { 3. });`, "Hover and dragging widen the thumb").
pub fn thumb_inset(active: bool) -> f32 {
    if active { 2. } else { 3. }
}

/// The drawn thumb face inside a `gutter` wide track: its width and the
/// corner radius, a pill capped at half the gutter's width (Argus
/// `scrollbar.rs:381-403`: `outer - inset`, where `outer` is half the
/// narrower side of the 10 px thumb bounds).
pub fn thumb_face(gutter: f32, active: bool) -> (f32, f32) {
    let inset = thumb_inset(active);
    let width = (gutter - 2. * inset).max(0.);
    (width, (gutter / 2. - inset).max(0.))
}

// -- group heading geometry (the head ran tall with more blank above the
//    text than below; the rule sits at the head's bottom with a small gap
//    to the text and the scrolling content) ----------

/// Group-header padding and the divider belong to the pinned box. The gap below scrolls
/// with the cards. Keep the local leading adjustment until the shared header provides
/// equivalent spacing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadMetrics {
    /// Space between the box's top and the title's line box.
    pub pad_top: f32,
    /// The title's line-box height; the accent bar is this tall.
    pub line_box: f32,
    /// Space between the title's line box and the rule (the rule sits at
    /// the box's bottom edge).
    pub pad_bottom: f32,
    /// The underline rule's thickness (the box's last row).
    pub rule: f32,
    /// Space below the rule up to the first card — kept clear at rest and
    /// under scroll alike (the card layer clips at the rule's bottom edge
    /// plus this gap, `sticky_frame`'s clip line).
    pub content_gap: f32,
}

impl HeadMetrics {
    /// The heading box's height: the rule closes the box at its bottom.
    pub fn height(self) -> f32 {
        self.pad_top + self.line_box + self.pad_bottom + self.rule
    }

    /// Where the card layer must clip relative to a covered band's bottom:
    /// the rule's bottom edge plus [`Self::content_gap`], so the gap strip
    /// stays clear however the cards scroll (the clip never crosses the gap or
    /// the rule — the content's cut edge never enters the gap and never
    /// touches the rule).
    pub fn clip_below_band(self, band_bottom: f32) -> f32 {
        band_bottom + self.content_gap
    }
}

/// The marker matches the rounded subtitle line at the default scale.
/// The sticky band uses the rendered heading's bounds when text grows.
pub fn group_head_metrics() -> HeadMetrics {
    HeadMetrics {
        pad_top: 12.,
        line_box: 22.,
        pad_bottom: 9.,
        rule: 1.,
        content_gap: 4.,
    }
}

// -- segmented pill appearance (an appearing pill must not glide in from the left) ----

/// What a segmented bar's selection pill does across one change — the
/// first-appearance decision `widgets/segmented.rs::status_segmented`
/// draws by (Argus `widgets.rs:785` "before the first layout there is no
/// pill yet: paint the choice itself"): a pill that appears where none was
/// never glides in from a stale x, it takes its place and fades in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillMotion {
    /// No pill draws (the bar has no selection).
    Hidden,
    /// The pill appears where none was: placed at once, faded in.
    Appear,
    /// The pill was there and stays — gliding when the segment changed.
    Glide,
}

/// The pill's motion when the drawn selection goes from `before` to `after`
/// (both `None` = no selection).
pub fn pill_motion(before: Option<usize>, after: Option<usize>) -> PillMotion {
    match (before, after) {
        (None, None) | (Some(_), None) => PillMotion::Hidden,
        (None, Some(_)) => PillMotion::Appear,
        (Some(_), Some(_)) => PillMotion::Glide,
    }
}

// -- dialog surface width (the collection status control was cut off in narrow windows) --------------

/// Apply the same viewport margins as the Kit dialog before sizing the status segments.
/// This keeps all five segments inside the visible surface.
pub fn clamp_dialog_width(width: f32, view_width: f32, margin: f32) -> f32 {
    width.min((view_width - 2. * margin).max(0.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_columns_adapt_to_the_width() {
        // 1180 px window with the 208 px rail: 948 px of content rounds
        // (Math.Round 2.63) to three squeezed columns…
        let w = card_column_width(1180., 208.);
        let avail: f32 = 1180. - 208. - 24.;
        let columns = card_columns(avail);
        assert_eq!(columns, 3.);
        // …and the row always fills: columns * w plus the item margins
        // stays inside.
        assert!(columns * w + columns * CARD_ITEM_MARGIN <= avail + CARD_ITEM_MARGIN);
        assert!(w > 300.);
        // At 1098 px, each of the three columns leaves two pixels for its margin.
        assert_eq!(card_columns(1098.), 3.);
        assert_eq!(card_fill_width(1098., 3.), 364.);
    }

    #[test]
    fn card_tiers_follow_the_effective_window_width_not_the_column() {
        let wide = card_metrics(1180., 208., false);
        assert_eq!(wide.cover, 100.);
        assert_eq!(wide.cover_gap, 10.);
        assert_eq!((wide.title, wide.sub), (TextSize::Title, TextSize::Content));
        assert_eq!(wide.pill, wide.sub);
        assert_eq!((wide.pill_radius, wide.pill_pad), (10., 6.));
        // The collection and episode buttons stay aligned in both tiers.
        assert_eq!(wide.btn_h, 28.);
        // 单列但有效宽 ≥ 420 仍是大版本: a 500 px top-navigation window
        // is one 476 px column of Wide cards — the column count is not the
        // criterion (the one-column口径 misjudged such windows as Narrow).
        assert_eq!(card_columns(500. - 24.), 1.);
        assert_eq!(card_metrics(500., 0., false).cover, 100.);
        // 多列时即使列被挤窄也用大版本: the 745 px top-navigation window
        // squeezes its two columns to 358 px (the stretch drops the item
        // margin out of each) and still draws the Wide template — the
        // drawn column width is not the criterion.
        assert_eq!(card_metrics(745., 0., false).cover, 100.);
        // The narrow breakpoint depends on effective width even when a single card
        // stretches across the page.
        let narrow = card_metrics(380., 0., false);
        assert_eq!(narrow.cover, 75.);
        assert_eq!(narrow.cover_gap, 6.);
        assert_eq!(
            (narrow.title, narrow.sub),
            (TextSize::Subtitle, TextSize::Caption)
        );
        assert_eq!(narrow.pill, narrow.sub);
        assert_eq!((narrow.pill_radius, narrow.pill_pad), (7.5, 5.));
        assert_eq!(narrow.btn_h, 22.);
        // The side rail's occupancy is part of the window's own width
        // accounting — the same 500 px window is Wide at the top
        // navigation (effective 500) and Narrow beside the 208 px
        // expanded rail (effective 292), and no card's width is ever
        // consulted.
        assert_eq!(card_metrics(500., 0., false).cover, 100.);
        assert_eq!(card_metrics(500., 208., false).cover, 75.);
    }

    #[test]
    fn empty_image_fits_the_page_independently_of_the_card_breakpoint() {
        let (w, h) = empty_image_slot(500., 184.);
        assert!((w - (316. - 2. * PAGE_GUTTER)).abs() < 0.001);
        assert!((h / w - 1292. / 1020.).abs() < 0.001);
        assert_eq!(empty_image_slot(316., 0.), (w, h));
        assert_eq!(empty_image_slot(419., 0.), empty_image_slot(420., 0.));
        assert_eq!(empty_image_slot(800., 48.).1, crate::startup::WELCOME_MAX_H);
        assert_eq!(empty_image_slot(60., 48.), (0., 0.));
    }

    #[test]
    fn empty_image_scales_continuously_as_the_sidebar_moves() {
        let first = empty_image_slot(470., 138.);
        let middle = empty_image_slot(470., 138.5);
        let last = empty_image_slot(470., 139.);
        assert!(first.0 > middle.0 && middle.0 > last.0);
        assert!((middle.1 - (first.1 + last.1) / 2.).abs() < 0.001);
    }

    #[test]
    fn narrow_flips_at_420_pixels_of_effective_width() {
        // Top navigation occupies no horizontal space.
        assert_eq!(CARD_NARROW_MIN_WIDTH, 420.);
        assert!(card_narrow(419., 0.));
        assert!(!card_narrow(420., 0.));
        assert!(!card_narrow(1180., 0.));
        // 侧栏占位计入（顶部导航 vs 侧栏收起 vs 侧栏展开）: the same 500 px
        // window takes the Wide tier with the top navigation (occupancy 0)
        // and with the 48 px collapsed rail (effective 452)…
        assert_eq!(nav_width(false, false, 208.), 0.);
        assert_eq!(nav_width(true, true, 208.), 48.);
        assert_eq!(nav_width(true, false, 208.), 208.);
        assert!(!card_narrow(500., nav_width(false, false, 208.)));
        assert!(!card_narrow(500., nav_width(true, true, 208.)));
        // …and the Narrow tier beside the 208 px expanded rail
        // (effective 292).
        assert!(card_narrow(500., nav_width(true, false, 208.)));
        // With the 208 px rail the threshold rides the occupancy: effective
        // 419 / 420 at 627 / 628 px of window.
        assert!(card_narrow(627., 208.));
        assert!(!card_narrow(628., 208.));
        // The metric tier flips on the same point.
        assert_eq!(card_metrics(627., 208., false).cover, 75.);
        assert_eq!(card_metrics(628., 208., false).cover, 100.);
    }

    #[test]
    fn cover_shape_keeps_the_width_and_grows_the_height() {
        assert_eq!(cover_height(100., false), 100.);
        assert_eq!(cover_height(75., false), 75.);
        assert_eq!(cover_height(100., true), 142.);
        assert_eq!(cover_height(75., true), 106.);
        assert!((COVER_PORTRAIT_RATIO - 17. / 12.).abs() < 1e-6);
        // The metrics carry the pair: the same width in both shapes …
        let square = card_metrics(1180., 208., false);
        let portrait = card_metrics(1180., 208., true);
        assert_eq!((square.cover, square.cover_h), (100., 100.));
        assert_eq!((portrait.cover, portrait.cover_h), (100., 142.));
        // … in the Narrow tier too.
        let narrow = card_metrics(380., 0., true);
        assert_eq!((narrow.cover, narrow.cover_h), (75., 106.));
    }

    #[test]
    fn episode_header_tiers_follow_the_effective_width() {
        let narrow = episode_metrics(399., 0.);
        assert_eq!((narrow.cover_w, narrow.cover_h), (75., 107.));
        assert_eq!(narrow.title, TextSize::Subtitle);
        assert_eq!(narrow.score, TextSize::Headline);
        assert_eq!(narrow.score_bottom_gap, 4.);
        assert_eq!(
            [
                narrow.air,
                narrow.collection,
                narrow.score_desc,
                narrow.count
            ],
            [TextSize::Caption; 4]
        );
        assert!(!narrow.histogram);
        let wide = episode_metrics(400., 0.);
        assert_eq!((wide.cover_w, wide.cover_h), (150., 214.));
        assert_eq!(wide.title, TextSize::Headline);
        assert_eq!(wide.score_bottom_gap, 15.);
        assert_eq!(
            [wide.air, wide.collection, wide.count],
            [TextSize::Content; 3]
        );
        assert_eq!(
            (wide.score, wide.score_desc),
            (TextSize::Display, TextSize::Subtitle)
        );
        assert!(!wide.histogram);
        // Only the widest tier shows the histogram.
        assert!(!episode_metrics(599., 0.).histogram);
        assert_eq!(
            episode_metrics(600., 0.),
            EpisodeMetrics {
                histogram: true,
                ..wide
            }
        );
        // 侧栏占位三态（顶部导航 0 / 收起 48 / 展开 208）影响分档: the same
        // 650 px window is ExWide at the top navigation (effective 650) and
        // beside the 48 px collapsed rail (effective 602)…
        assert_eq!(nav_width(false, false, 208.), 0.);
        assert_eq!(nav_width(true, true, 208.), 48.);
        assert_eq!(nav_width(true, false, 208.), 208.);
        assert!(episode_metrics(650., nav_width(false, false, 208.)).histogram);
        assert!(episode_metrics(650., nav_width(true, true, 208.)).histogram);
        // …and Wide (no histogram) beside the 208 px expanded rail
        // (effective 442) — the rail pulls the header down a tier at an
        // unchanged window width.
        let expanded = episode_metrics(650., nav_width(true, false, 208.));
        assert!(!expanded.histogram);
        assert_eq!((expanded.cover_w, expanded.cover_h), (150., 214.));
        // With the 208 px rail the 400 line rides the occupancy: effective
        // 399 / 400 at 607 / 608 px of window.
        assert_eq!(episode_metrics(607., 208.).cover_w, 75.);
        assert_eq!(episode_metrics(608., 208.).cover_w, 150.);
    }

    #[test]
    fn the_collection_line_room_subtracts_the_cover_and_the_site_button() {
        // Beside the cover (the column's min width fits): the row less the
        // cover, the cover's 5 px margin and the split button.
        assert_eq!(
            episode_collection_room(1180. - 24., 150., 168., 80.),
            1180. - 24. - 150. - 5. - 80.
        );
        // No site button: the line's room is the whole column.
        assert_eq!(
            episode_collection_room(1180. - 24., 150., 168., 0.),
            1180. - 24. - 155.
        );
        // Where the column's min width no longer fits beside the cover it
        // wraps below (flex-wrap) and takes the full row.
        assert_eq!(episode_collection_room(180., 150., 168., 80.), 100.);
        // The room never goes negative — a wide button in a narrow column
        // leaves the text nothing, not a hole.
        assert_eq!(episode_collection_room(200., 150., 104., 500.), 0.);
    }

    #[test]
    fn wrap_items_fill_the_row_by_columns() {
        let (gap, target) = (12., 260.);
        let w = wrap_item_width(1180., 208., gap, target);
        let avail: f32 = 1180. - 208. - 24.;
        assert_eq!(3. * w + 2. * gap, avail.floor() - 3.);
    }

    #[test]
    fn wrap_items_keep_a_usable_floor() {
        // Degenerate widths clamp to the 180 px floor rather than collapsing.
        assert_eq!(wrap_item_width(400., 208., 12., 260.), 180.);
    }

    /// At intermediate widths spacing must not force the last calculated column onto a new
    /// row.
    #[test]
    fn people_rows_fit_the_calculated_columns() {
        let (gap, target) = (12., 260.);
        // The reported window (top navigation, 859.5 px wide): 835.5 px of
        // content earns three columns that fit — not two plus a half-row blank.
        let avail = 859.5 - 24.;
        let w = wrap_item_width(859.5, 0., gap, target);
        assert_eq!(wrap_columns(avail, target), 3.);
        assert_eq!(row_fit_gap(avail, w, gap), 3., "counted columns must fit");
        // The stretch fills the row (a pixel of slack per column at most).
        assert!(3. * w + 2. * gap <= avail);
        assert!(avail - (3. * w + 2. * gap) < 6.);
        // Check both sides of the rounding threshold with the actual row gap.
        for avail in (181..=1600).step_by(7) {
            let avail = avail as f32;
            let columns = wrap_columns(avail, target);
            let w = wrap_fill_width(avail, columns, gap);
            assert_eq!(
                row_fit_gap(avail, w, gap),
                columns,
                "row wrapped differently from the count at {avail}"
            );
            assert!(avail - (columns * w + (columns - 1.) * gap) < 2. * columns);
        }
    }

    #[test]
    fn wrap_columns_use_whole_target_widths() {
        assert_eq!(wrap_columns(835.5, 260.), 3.);
        assert_eq!(wrap_columns(780., 260.), 3.);
        assert_eq!(wrap_columns(779., 260.), 2.);
        assert_eq!(wrap_columns(520., 260.), 2.);
        assert_eq!(wrap_columns(519., 260.), 1.);
        assert_eq!(wrap_columns(260., 260.), 1.);
        // Below the desired width the `min` guard keeps one column.
        assert_eq!(wrap_columns(259., 260.), 1.);
        assert_eq!(wrap_columns(40., 260.), 1.);
        // Retain a single column even at zero width.
        assert_eq!(wrap_columns(0., 260.), 1.);
        assert_eq!(wrap_columns(-10., 260.), 1.);
    }

    #[test]
    fn the_three_card_pages_share_one_card_width() {
        // One page padding (`Padding="12,0,12,8"`) and one stretch formula
        // for 进度 / 收藏 / 时间表 (one card width and item gap formula for
        // all three, the schedule's page margins matching the
        // progress/collection pages): 1180 px of top-navigation
        // window leaves 1156 px of content — three columns of 385 px, each
        // item 383 px beside the 2 px of `Margin="0,0,2,2"`. The schedule
        // no longer subtracts a second 12 px frame and a scrollbar
        // gutter; its bar rides the 12 px margin like the collection page's.
        assert_eq!(card_column_width(1180., 0.), 383.);
        // Side navigation: the rail narrows the row like a narrower window
        // (948 px of content rounds to three columns of 314).
        assert_eq!(card_column_width(1180., 208.), 314.);
        assert_eq!(card_column_width_in(50.), 48.);
        assert_eq!(card_fill_width(720., 2.), 358.);
        // A card's one-line text column: the 5 px padding a side, the cover
        // and the cover-to-text gap out of the card width (the tooltip's
        // truncation check reads the same number).
        let wide = card_metrics(1180., 0., false);
        assert_eq!(card_text_width(384., wide), 264.);
        let narrow = card_metrics(380., 0., false);
        assert_eq!(card_text_width(356., narrow), 265.);
    }

    #[test]
    fn desired_width_is_a_desired_width_not_a_minimum() {
        // A single card may shrink below the target width.
        assert_eq!(card_fill_width(250., 1.), 248.);
        // …and a squeezed multi-column row draws below `DesiredWidth`
        // instead of refusing to shrink: three columns frozen from a wide
        // target over the still-narrow drawn width of a morphing rail
        // (208→52 px in a 1180 px window) land at 314 — under the 358 the
        // Wide desired width asks for — and still fit the drawn row.
        assert_eq!(card_columns(1180. - 52. - 24.), 3.);
        assert_eq!(card_column_width_morph(1180., 52., 208.), 314.);
        const { assert!(3. * 314. + 2. * CARD_ITEM_MARGIN <= 1180. - 208. - 24.) };
    }

    #[test]
    fn column_count_rounds_half_to_even() {
        // Check exact midpoints before testing the surrounding widths.
        assert_eq!(round_half_to_even(1.5), 2.);
        assert_eq!(round_half_to_even(2.5), 2.);
        assert_eq!(round_half_to_even(3.5), 4.);
        assert_eq!(round_half_to_even(-2.5), -2.);
        // Non-midpoints round to the nearest count (and stay there).
        assert_eq!(round_half_to_even(2.49), 2.);
        assert_eq!(round_half_to_even(2.51), 3.);
        assert_eq!(round_half_to_even(2.7), 3.);
        // Two 270 px columns leave 268 px per card.
        assert_eq!(card_columns(540.), 2.);
        assert_eq!(card_fill_width(540., card_columns(540.)), 268.);
        // 900 px is the 2.5 midpoint — two columns until it is passed.
        assert_eq!(card_columns(900.), 2.);
        assert_eq!(card_columns(901.), 3.);
        // The regression probe: 1098 px → 3 columns × 364.
        assert_eq!(card_columns(1098.), 3.);
        assert_eq!(card_fill_width(1098., card_columns(1098.)), 364.);
    }

    #[test]
    fn the_narrow_tiers_own_desired_width_never_changes_the_count() {
        // Both target widths round to one column throughout the compact tier.
        for avail in (0..396).step_by(13) {
            let avail = avail as f32;
            assert_eq!(
                card_columns(avail),
                (round_half_to_even(avail / 300.)).max(1.),
                "Narrow DesiredWidth=300 changed the count at {avail}"
            );
            assert_eq!(card_columns(avail), 1.);
        }
        assert!(card_narrow(419., 0.));
        assert!(!card_narrow(420., 0.));
    }

    /// Cards per row of a wrap grid with `gap` px between columns.
    fn row_fit_gap(avail: f32, w: f32, gap: f32) -> f32 {
        ((avail + gap) / (w + gap)).floor()
    }

    #[test]
    fn settled_the_morph_rule_is_the_plain_one() {
        for (window_w, nav) in [(800., 208.), (1180., 52.), (1180., 208.), (1600., 240.)] {
            let w_plain = card_column_width(window_w, nav);
            let w_morph = card_column_width_morph(window_w, nav, nav);
            assert_eq!(
                w_plain, w_morph,
                "settled widths diverge at {window_w}/{nav}"
            );
        }
    }

    #[test]
    fn the_columns_never_flip_while_the_rail_morphs() {
        // Collapsing a 208 px pane to 52 px in an 1180 px window must keep two
        // columns even while the container is narrower than its target.
        let (from, to) = (208., 52.);
        let target_w = card_column_width_morph(1180., to, to);
        let columns = card_columns(1180. - to - 24.);
        assert_eq!(columns, 3.);
        for step in 0..=25 {
            let nav = from + (to - from) * (step as f32 / 25.);
            let drawn = 1180. - nav - 24.;
            let w = card_column_width_morph(1180., to, nav);
            assert_eq!(
                row_fit_gap(drawn, w, CARD_ITEM_MARGIN),
                columns,
                "column count flipped at nav width {nav}"
            );
        }
        assert_eq!(card_column_width_morph(1180., to, to), target_w);
        // Expanding back keeps the count just as quiet, and the cards glide
        // with the morph instead of re-wrapping it.
        for step in 0..=25 {
            let nav = to + (from - to) * (step as f32 / 25.);
            let drawn = 1180. - nav - 24.;
            let w = card_column_width_morph(1180., from, nav);
            assert_eq!(
                row_fit_gap(drawn, w, CARD_ITEM_MARGIN),
                card_columns(1180. - from - 24.),
                "column count flipped on expand at nav width {nav}"
            );
        }
    }

    #[test]
    fn a_morph_across_a_column_threshold_changes_once_not_mid_flight() {
        // A 1000 px window earns three columns at the rail and two at the
        // expanded pane (the count crosses the 2.5 midpoint at 900 px of
        // content). The count the morph freezes is the target's from the
        // first frame — one change at the toggle, never a mid-flight flip.
        let (from, to) = (208., 52.);
        assert_eq!(card_columns(1000. - to - 24.), 3.);
        assert_eq!(card_columns(1000. - from - 24.), 2.);
        let columns = card_columns(1000. - to - 24.);
        for step in 0..=25 {
            let nav = from + (to - from) * (step as f32 / 25.);
            let w = card_column_width_morph(1000., to, nav);
            assert_eq!(row_fit_gap(1000. - nav - 24., w, CARD_ITEM_MARGIN), columns);
        }
    }

    #[test]
    fn wrap_rows_freeze_their_columns_too() {
        let (from, to) = (208., 52.);
        let (gap, target) = (12., 260.);
        let columns_of = |avail: f32| wrap_columns(avail, target);
        let columns = columns_of(1180. - from - 24.);
        for step in 0..=25 {
            let nav = to + (from - to) * (step as f32 / 25.);
            let drawn = 1180. - nav - 24.;
            let w = wrap_item_width_morph(1180., from, nav, gap, target);
            assert_eq!(
                row_fit_gap(drawn, w, gap),
                columns,
                "wrap row flipped at nav width {nav}"
            );
        }
        assert_eq!(
            wrap_item_width_morph(1180., from, from, gap, target),
            wrap_item_width(1180., from, gap, target)
        );
    }

    #[test]
    fn sticky_headings_stay_put_until_the_next_one_pushes_them_out() {
        // In flow (the slot's top still in view): no shift at all.
        assert_eq!(sticky_head_shift(50., Some(600.), 50.), 0.);
        assert_eq!(sticky_head_shift(0., Some(600.), 50.), 0.);
        // Scrolled past: the heading sticks at the top of the view.
        assert_eq!(sticky_head_shift(-10., Some(600.), 50.), 10.);
        assert_eq!(sticky_head_shift(-400., Some(600.), 50.), 400.);
        // The next heading's box top arriving at the heading's height
        // below the view top starts the push-out; at the handover the old
        // heading is one height above the top, exactly gone.
        assert_eq!(sticky_head_shift(-400., Some(50.), 50.), 400.);
        assert_eq!(sticky_head_shift(-400., Some(20.), 50.), 370.);
        assert_eq!(sticky_head_shift(-400., Some(0.), 50.), 350.);
        // The last group has nothing to push it out: it stays stuck.
        assert_eq!(sticky_head_shift(-400., None, 50.), 400.);
        // Never a negative shift, whatever the inputs.
        assert_eq!(sticky_head_shift(50., Some(20.), 50.), 0.);
    }

    #[test]
    fn the_pinned_heading_follows_every_frame_of_a_scroll_glide() {
        // A wheel notch glides the offset over frames
        // (`vendor/gpui/src/elements/div/smooth_scroll.rs`, Argus's Apple-style
        // damped spring): one frame's render reads the offset before the
        // scroller's prepaint steps it again. With the tops sampled where
        // the group paints that frame, the pinned y follows the stepped
        // offset on every frame of the sequence — strictly f(scroll offset),
        // no lag, no easing.
        let group_top = 524.;
        let next_group = 2024.;
        let head_h = 50.;
        let gap = group_head_metrics().content_gap;
        for offset in [-600., -612.5, -625., -637.5, -650.] {
            let slot = group_top + offset;
            let shift = sticky_head_shift(slot, Some(next_group + offset), head_h);
            assert_eq!(slot + shift, 0., "pinned y left the top at offset {offset}");
            // The card layer's clip line rides the same frame's geometry:
            // the drawn band's bottom plus the content gap (`head_h + gap`
            // under the stuck heading), never a frame or a glide step beside
            // it.
            let line = sticky_band_line(slot, Some(next_group + offset), head_h);
            assert_eq!(line, head_h, "clip line left the band at offset {offset}");
            assert_eq!(line, slot + shift + head_h);
            let frame = sticky_frame(slot, Some(next_group + offset), head_h, gap);
            assert_eq!(
                frame.clip_line,
                Some(head_h + gap),
                "clip line left the gap strip at offset {offset}"
            );
        }
        // And the same for the in-flow and pushed-out lines: the drawn y is
        // the pure function of the same frame's geometry in every state.
        let slot = -400.;
        let shift = sticky_head_shift(slot, Some(30.), head_h);
        assert_eq!(slot + shift, 30. - head_h);
        assert_eq!(50. + sticky_head_shift(50., None, head_h), 50.);
    }

    #[test]
    fn cards_clip_below_the_whole_heading_band() {
        // The clip line is the bottom of the heading-covered run plus the
        // content gap on every frame, so whatever it takes away is behind a
        // heading and whatever it keeps is not — and the strip between the
        // rule and the cards stays clear (the clip never crosses the gap or the rule).
        // `head_h` = 50, `gap` = the real metrics' content gap throughout.
        let gap = group_head_metrics().content_gap;
        // At rest in flow the band is the heading's own box and the cards
        // start exactly `gap` below it, so the line clips nothing.
        assert_eq!(sticky_band_line(50., Some(600.), 50.), 100.);
        let in_flow = sticky_frame(50., Some(600.), 50., gap);
        assert_eq!(in_flow.clip_line, None);
        let at_top = sticky_frame(0., Some(600.), 50., gap);
        assert_eq!(at_top.clip_line, Some(50. + gap), "clips at the cards' top");
        // Stuck: the covered run is the pinned band [0, 50] — cards vanish
        // `gap` below its bottom, never in the gap strip and never on the
        // rule.
        assert_eq!(sticky_band_line(-400., Some(600.), 50.), 50.);
        assert_eq!(sticky_band_line(-400., None, 50.), 50.); // last group too
        for next in [Some(600.), None] {
            let frame = sticky_frame(-400., next, 50., gap);
            assert_eq!(frame.clip_line, Some(50. + gap));
        }
        // Push-out (the next group's top `next` below `head_h`): the
        // covered run is the two touching bands [next-50, next+50] — the
        // pinned one being pushed and the arriving in-flow twin — and the
        // line is the lower band's bottom plus the gap.
        for next in [50., 40., 20., 5., 0.] {
            let slot = -800.;
            let shift = sticky_head_shift(slot, Some(next), 50.);
            let line = sticky_band_line(slot, Some(next), 50.);
            assert_eq!(slot + shift, next - 50., "band top at next {next}");
            assert_eq!(line, next + 50., "line at next {next}");
            // The run is exactly the two heading boxes, contiguous, and it
            // starts at or above the view top: [0, line) is all heading.
            assert_eq!(line - 100., next - 50.);
            assert!(slot + shift <= 0., "run covers the view top at next {next}");
            // The old group's cards end at the upper band's bottom: every
            // card pixel the line takes away sits behind that band. The new
            // group's cards start `gap` below the clip line and stay whole.
            assert_eq!(next, slot + shift + 50., "old cards end at the band bottom");
            let frame = sticky_frame(slot, Some(next), 50., gap);
            let clip = frame.clip_line.unwrap_or(0.);
            assert_eq!(clip, next + 50. + gap, "clip at the run's bottom + gap");
            assert!(next + 50. + gap >= clip, "new cards start below the line");
        }
    }

    /// The episode page's tile groups range from a short OP/ED block to a
    /// long main-episode grid. Its sticky heading hands over by **each
    /// group's own top** (the shared slot table), never by any group's
    /// height: a tall group keeps its title pinned while its tiles scroll,
    /// and the next group's title pushes it out exactly when that next top
    /// reaches the heading box's height — whatever the group above measured.
    #[test]
    fn episode_groups_hand_over_by_top_whatever_their_height() {
        // main / special / op / ed / other (heights in px; the main and the
        // special group are the long grids, the others short).
        let heights = [400., 2400., 300., 1800., 600.];
        let head_h = group_head_metrics().height();
        // The tile rows' gap below the heading's ruler (the row block's `mt`
        // in `pages/episode/tiles.rs`).
        let gap = 6.;
        let mut tops: Vec<f32> = Vec::new();
        let mut end = 0.;
        for height in heights {
            tops.push(end);
            end += height;
        }
        // One frame's view-space slots for a scroll offset (the shared
        // spelling the flow twins publish): top less scroll.
        let slots = |scroll: f32| -> Vec<Option<f32>> {
            tops.iter().map(|top| Some(top - scroll)).collect()
        };

        // One pixel before the second group's top reaches the pin line,
        // the first title is just pinned at the top and the second is still
        // in flow below it.
        let before = tops[1] - head_h - 1.;
        assert_eq!(
            sticky_frame(-before, Some(tops[1] - before), head_h, gap).mount,
            HeadMount::Pinned { y: 0. }
        );
        assert_eq!(
            sticky_frame(tops[1] - before, None, head_h, gap).mount,
            HeadMount::InFlow
        );
        // Once it reaches the line the first is pushed up a pixel per
        // scroll while the second still draws in flow at its slot; when the
        // second's own top reaches the view top it takes the pin. The same
        // hand-over happens below a 2400 px group as below a 300 px one.
        let into = tops[1] - head_h + 1.;
        for scroll in [into, into + 37., tops[1] - 1.] {
            let s = slots(scroll);
            assert_eq!(
                sticky_frame(s[0].unwrap(), s[1], head_h, gap).mount,
                HeadMount::Pinned {
                    y: -(scroll - (tops[1] - head_h))
                }
            );
            assert_eq!(
                sticky_frame(s[1].unwrap(), s[2], head_h, gap).mount,
                HeadMount::InFlow
            );
        }
        // At exactly its top the arriving title is still the in-flow twin
        // (slot 0); one pixel further it is the pinned twin at y = 0.
        let at_top = slots(tops[1]);
        assert_eq!(
            sticky_frame(at_top[1].unwrap(), at_top[2], head_h, gap).mount,
            HeadMount::InFlow
        );
        for scroll in [tops[1] + 1., tops[1] + 2300.] {
            let s = slots(scroll);
            assert_eq!(
                sticky_frame(s[1].unwrap(), s[2], head_h, gap).mount,
                HeadMount::Pinned { y: 0. }
            );
        }

        // Through the whole scroll range the table keeps exactly one mount
        // per group (the frame's gate reads the same slot), and only the
        // group spanning the view top is pinned there: the arriving one
        // pushes the last out — never two titles at the top, never a gap.
        let mut was_pinned = [false; 5];
        for step in (0..=end.ceil() as i32).step_by(11) {
            let scroll = step as f32;
            let s = slots(scroll);
            let table = mount_table(&s, head_h, gap);
            assert_eq!(table.len(), tops.len());
            let mut at_top = 0;
            for (index, frame) in table.iter().enumerate() {
                let frame = frame.expect("every slot is measured");
                let slot = s[index].unwrap();
                match frame.mount {
                    HeadMount::InFlow => assert!(slot >= 0.),
                    HeadMount::Pinned { y } => {
                        assert!(slot < 0.);
                        assert!(y <= 0.);
                        assert!(y >= slot);
                        if y == 0. {
                            at_top += 1;
                            was_pinned[index] = true;
                        }
                    }
                }
                assert_eq!(
                    matches!(frame.mount, HeadMount::InFlow),
                    in_flow_mount(slot)
                );
            }
            assert!(at_top <= 1, "two headings pinned at the top at {scroll}");
        }
        assert!(was_pinned.iter().all(|seen| *seen), "a group never pinned");
    }

    /// The visibility table, entry by entry: exactly one mount draws for a
    /// group each frame, and the swap at the boundary is seamless (both
    /// would draw the same line there).
    #[test]
    fn the_visibility_table_shows_exactly_one_mount() {
        let h = 50.;
        let gap = group_head_metrics().content_gap;
        // In flow: the laid-out twin draws at its slot, the sticky one
        // stays hidden.
        assert_eq!(
            sticky_frame(50., Some(600.), h, gap).mount,
            HeadMount::InFlow
        );
        assert_eq!(
            sticky_frame(0., Some(600.), h, gap).mount,
            HeadMount::InFlow
        );
        // Stuck: the sticky twin draws at the pinned line (the laid-out
        // one has scrolled out above), pushed out by the arriving heading.
        assert_eq!(
            sticky_frame(-10., Some(600.), h, gap).mount,
            HeadMount::Pinned { y: 0. }
        );
        assert_eq!(
            sticky_frame(-400., Some(20.), h, gap).mount,
            HeadMount::Pinned { y: -30. }
        );
        // The last group has nothing to push it out: it sticks.
        assert_eq!(
            sticky_frame(-400., None, h, gap).mount,
            HeadMount::Pinned { y: 0. }
        );
    }

    /// A full scroll sweep over the hand-over: one mount per group every
    /// frame (two title boxes on screen only while two groups are engaged),
    /// never two boxes overlapping (the 叠陈 report), and the clip line at
    /// or below every band that reaches the view top (the card-bleed
    /// report). The layout also shifts mid-sweep (cards leaving above move
    /// the arriving group up 30 px) — resolution from one frame's tops
    /// cannot desync the pair.
    #[test]
    fn one_title_per_group_through_the_whole_hand_over() {
        let h = 50.;
        let gap = group_head_metrics().content_gap;
        let view_h = 700.;
        for step in 0..=80 {
            let offset = -1200. + 30. * step as f32;
            // Group 2's content top before and after the mid-sweep shift.
            let top2 = if step < 40 { 1_100. } else { 1_070. };
            let slot1 = 0. + offset;
            let slot2 = top2 + offset;
            let f1 = sticky_frame(slot1, Some(slot2), h, gap);
            let f2 = sticky_frame(slot2, Some(top2 + 2_000. + offset), h, gap);
            let y1 = match f1.mount {
                HeadMount::InFlow => slot1,
                HeadMount::Pinned { y } => y,
            };
            let y2 = match f2.mount {
                HeadMount::InFlow => slot2,
                HeadMount::Pinned { y } => y,
            };
            // The pair never overlaps and never separates: the pushed
            // band's bottom is the arriving band's top (or the pushed one
            // has left entirely above).
            assert!(y1 + h <= y2, "title boxes overlapped at offset {offset}");
            // At most two title boxes on screen (one per engaged group).
            let visible = [y1, y2]
                .iter()
                .filter(|y| **y < view_h && **y + h > 0.)
                .count();
            assert!(
                visible <= 2,
                "{visible} titles on screen at offset {offset}"
            );
            // Every band that reaches the view top is covered by the clip
            // line the same frame's geometry publishes — and the gap strip
            // below it stays clear of cards.
            let line = f1.clip_line.unwrap_or(0.).max(f2.clip_line.unwrap_or(0.));
            for y in [y1, y2] {
                if y <= 0. && y + h > 0. {
                    assert!(
                        line >= y + h + gap,
                        "clip line left a band bare at {offset}"
                    );
                }
            }
        }
    }

    /// The report's two artifacts, made executable. Reading the push line
    /// one frame behind the arriving group's layout (the probe's contract)
    /// while the drawing is this frame's:
    /// - the pushed heading superimposes the arriving one (the 叠陈 pair);
    /// - the clip line lands mid-band and shaves what draws there (the
    ///   残影 fragment at a card's side: cards cut at the wrong line, a
    ///   heading half-carved by the boundary).
    ///
    /// Resolving both groups — and the clip line — from one frame's tops
    /// never does either: the pair stays contiguous and the line is the
    /// drawn run's bottom.
    #[test]
    fn a_stale_push_line_is_what_drew_the_report() {
        let h = 50.;
        let gap = group_head_metrics().content_gap;
        let offset = -1_000.;
        let slot1 = 0. + offset;
        for (stale, now) in [(60., 30.), (40., 30.)] {
            // Mixed frames: the push line from last frame's top, the
            // arriving heading's box at this frame's.
            let stale_frame = sticky_frame(slot1, Some(stale), h, gap);
            let y1 = match stale_frame.mount {
                HeadMount::Pinned { y } => y,
                HeadMount::InFlow => slot1,
            };
            // The pushed band overlaps the arriving box — the report's
            // superimposed 星期二/星期三.
            assert!(
                y1 + h > now,
                "stale pair drew at {y1} against an arriving box at {now}"
            );
            // And the clip line misses the drawn run's bottom by the same
            // shift — the report's half-shaved fragment at a card's side:
            // cards cut at `line` while a heading band still extends to
            // `now + h`.
            let line = stale_frame.clip_line.unwrap_or(0.);
            assert_ne!(
                line,
                now + h + gap,
                "the stale line must miss the drawn run"
            );

            // Same-frame resolution: contiguous pair, line on the run's
            // bottom plus the content gap — nothing to shave, nothing to
            // superimpose.
            let fresh = sticky_frame(slot1, Some(now), h, gap);
            let fresh_y = match fresh.mount {
                HeadMount::Pinned { y } => y,
                HeadMount::InFlow => slot1,
            };
            assert_eq!(fresh_y + h, now, "the same-frame pair must touch");
            assert_eq!(
                fresh.clip_line,
                Some(now + h + gap),
                "the line is the run's bottom plus the content gap"
            );
        }
    }

    /// At fractional DPI, a deep snapped offset can round a negative slot to
    /// zero. Independent readings would hide both the inline and sticky mounts.
    /// [`mount_table`] shares one slot to keep the sign test consistent.
    #[test]
    fn a_probe_round_trip_is_not_sign_stable_near_zero() {
        // A snapped deep offset, coarse in f32 (its ULP is ~2e-3 px).
        let s = -16_789.012_f32;
        let round_trip = |x: f32| (x - s) + s;
        // A slot a hair below the view top survives nothing: the round
        // trip lands it on `0.`...
        let hair_negative = -5e-4_f32;
        assert!(hair_negative < 0.);
        assert_eq!(round_trip(hair_negative), 0.);
        // ...and the two spellings of the same slot disagree on the gate.
        assert!(!in_flow_mount(hair_negative));
        assert!(in_flow_mount(round_trip(hair_negative)));
        // The disagreement is not a one-off: the whole fine lattice below
        // zero within half an ULP of `s` collapses onto `0.`.
        let mut flips = 0;
        for k in 1..20_000 {
            let x = -(k as f32) * 1e-7;
            if round_trip(x) >= 0. {
                flips += 1;
            }
        }
        assert!(flips > 0, "the round trip must lose sign somewhere near 0");
    }

    /// Each measured group draws exactly one heading, including at the zero crossing.
    #[test]
    fn mount_table_draws_exactly_one_twin_per_measured_group() {
        let h = 44.;
        let gap = group_head_metrics().content_gap;
        let mut slots: Vec<Option<f32>> = vec![Some(-1_614.), None, Some(2_846.)];
        // Unmeasured groups stay hidden; measured ones draw exactly one
        // twin, on both sides of zero and at it.
        let table = mount_table(&slots, h, gap);
        assert!(table[0].is_some() && table[1].is_none() && table[2].is_some());
        // Sweep small steps around the boundary in both directions.
        for k in -100_000..=100_000 {
            let x = k as f32 * 1e-7;
            slots[0] = Some(x);
            let frame = mount_table(&slots, h, gap)[0].unwrap();
            let flow_draws = in_flow_mount(x);
            let pinned_draws = matches!(frame.mount, HeadMount::Pinned { .. });
            assert!(
                flow_draws != pinned_draws,
                "both mounts hidden (or drawn twice) at slot {x:?}"
            );
            assert_eq!(flow_draws, x >= 0.);
        }
    }

    /// The missing-head frame's visible signature, made executable: with
    /// both twins of the arriving group hidden (the gate split above), the
    /// pushed-out band of the group above still publishes a clip line that
    /// lands exactly on the arriving group's first card top — so the cards
    /// look untouched and run together under a blank heading strip, just
    /// like the report's screenshot.
    #[test]
    fn the_hidden_head_frame_clips_at_the_first_card_top() {
        let h = 56.;
        let gap = group_head_metrics().content_gap;
        // Place the arriving heading just above the viewport.
        let slot = -1e-3_f32;
        let cards_top = slot + h + gap;
        // The group above, pushed out by the arrival: its covered run is
        // the pair of heading boxes and the clip line its bottom + gap.
        let above = sticky_frame(slot - 2_000., Some(slot), h, gap);
        assert!(matches!(above.mount, HeadMount::Pinned { .. }));
        assert_eq!(
            above.clip_line,
            Some(cards_top),
            "the clip must sit on the first card's top: cards untouched, heading strip blank"
        );
    }

    #[test]
    fn status_segments_split_the_track_evenly() {
        // 518 px dialog body / 5 statuses, 412 px panel bar / 4, 320 px
        // panel bar / 3: the even split in whole px with the remainder
        // spread, and both end paddings exactly the track's 2 px.
        let five = segment_track(518., 5);
        assert_eq!(five.ws, [101., 101., 100., 101., 101.]);
        let four = segment_track(412., 4);
        assert_eq!(four.ws, [100., 100., 100., 100.]);
        let three = segment_track(320., 3);
        assert_eq!(three.ws, [103., 104., 103.]);
        // No division by zero: a lone segment of the whole width.
        let none = segment_track(100., 0);
        assert_eq!(none.ws, [94.]);
    }

    #[test]
    fn the_track_ends_stay_symmetric_at_any_split() {
        // Every track keeps equal padding at both ends.
        for count in 1..=7 {
            for width in [300., 320., 388., 412., 512., 518., 777., 1000.5] {
                let track = segment_track(width, count);
                assert_eq!(track.xs[0], TRACK_PAD, "left pad, {width}/{count}");
                let end = track.xs[count - 1] + track.ws[count - 1];
                let right_pad = width - 2. * TRACK_BORDER - end;
                assert!(
                    (right_pad - TRACK_PAD).abs() < 0.001,
                    "right pad {right_pad}, {width}/{count}"
                );
                // Consecutive segments leave exactly one gap; widths stay
                // within 1 px of each other (the spread remainder).
                for i in 0..count - 1 {
                    assert_eq!(track.xs[i + 1] - (track.xs[i] + track.ws[i]), TRACK_GAP);
                }
                let min = track.ws.iter().cloned().fold(f32::MAX, f32::min);
                let max = track.ws.iter().cloned().fold(f32::MIN, f32::max);
                // Whole-px widths stay 1 px apart; a fractional width hands
                // its fraction to the last segment (≤ 1.5 then).
                assert!(max - min <= 1.5, "split stays even, {width}/{count}");
            }
        }
    }

    #[test]
    fn the_status_pill_rides_over_its_own_segment() {
        // The pill's x is the segment's own x — every option included, the
        // rightmost ones especially (an earlier version skipped the gaps).
        let track = segment_track(518., 5);
        for (index, (x, w)) in track.xs.iter().zip(&track.ws).enumerate() {
            // The pill centred on the segment reads back as that segment.
            assert_eq!(track.at(x + w / 2.), index);
            assert_eq!(track.at(*x), index);
        }
        // Outside the ends the reading clamps to the end segments.
        assert_eq!(track.at(-50.), 0);
        assert_eq!(track.at(9999.), 4);
    }

    #[test]
    fn a_text_fit_track_keeps_each_segments_own_width() {
        // The collection dialog's status bar (not full-width — it sizes to
        // its text and sits left): each segment is its label's width, the paddings
        // and gaps the even track's, and the border box wraps exactly that.
        let widths = [40., 52.5, 40., 40., 40.];
        let track = segment_track_fit(&widths);
        assert_eq!(track.ws, [40., 52., 40., 40., 40.]);
        assert_eq!(track.xs[0], TRACK_PAD);
        for i in 0..widths.len() - 1 {
            assert_eq!(track.xs[i + 1] - (track.xs[i] + track.ws[i]), TRACK_GAP);
        }
        assert_eq!(
            segment_track_fit_width(&widths),
            2. * TRACK_BORDER + 2. * TRACK_PAD + 212. + 4. * TRACK_GAP
        );
        // The pill geometry reads its own segment whatever the widths are.
        for (index, (x, w)) in track.xs.iter().zip(&track.ws).enumerate() {
            assert_eq!(track.at(x + w / 2.), index);
        }
    }

    /// The window can constrain the panel below its preferred minimum.
    #[test]
    fn episode_panel_width_respects_bounds_and_viewport() {
        // Content-sized inside the bounds on a wide window…
        assert_eq!(episode_panel_width(240., 1156.), 240.);
        // …a long title wraps at 280 rather than growing the flyout…
        assert_eq!(episode_panel_width(400., 1156.), EP_PANEL_MAX_WIDTH);
        // …a short panel still honours the 160 floor…
        assert_eq!(episode_panel_width(100., 1156.), EP_PANEL_MIN_WIDTH);
        // …and the window clamps the result below the floor too: the 400 px
        // narrow window beside the 48 px rail has 328 px of content (the
        // 280 cap decides there), a 320 px one has 248 and the window pulls
        // the panel in with it (no clipping).
        assert_eq!(episode_panel_width(400., 328.), EP_PANEL_MAX_WIDTH);
        assert_eq!(episode_panel_width(400., 248.), 248.);
        // A degenerate avail never yields a negative surface.
        assert_eq!(episode_panel_width(400., -8.), 0.);
    }

    /// With limited space the segments share the width evenly.
    #[test]
    fn a_capped_fit_track_keeps_every_segment_visible() {
        let widths = [46., 72., 46., 46.];
        let fit = segment_track_fit_width(&widths);
        // Room to spare: the fit geometry, untouched.
        let (track, width) = segment_track_fit_capped(&widths, fit + 10.);
        assert_eq!(width, fit);
        assert_eq!(track.ws, [46., 72., 46., 46.]);
        // Exactly at the ceiling the fit track still wins.
        let (_, width) = segment_track_fit_capped(&widths, fit);
        assert_eq!(width, fit);
        // Below it the track is an even split of the ceiling — every
        // segment keeps a box and none is pushed past the end.
        let (track, width) = segment_track_fit_capped(&widths, 120.);
        assert_eq!(width, 120.);
        assert_eq!(track.ws.len(), 4);
        let last = track.xs[3] + track.ws[3];
        assert_eq!(last, 120. - 2. * TRACK_BORDER - TRACK_PAD);
    }

    #[test]
    fn scroll_offset_goes_more_negative_as_you_scroll_down() {
        // The pinned GPUI convention (ScrollHandle::set_offset): 0 at the
        // top and negative further down; the distance is its magnitude.
        assert_eq!(scroll_distance(0.), 0.);
        assert_eq!(scroll_distance(-340.), 340.);
        assert_eq!(scroll_distance(50.), 0.); // never reads as scrolled
        assert_eq!(offset_y_of(0., 600.), 0.);
        assert_eq!(offset_y_of(340., 600.), -340.);
        assert_eq!(offset_y_of(900., 600.), -600.); // clamped to the range
        assert_eq!(offset_y_of(-50., 600.), 0.);
        // Round trip: a scrolled-down offset maps to a positive distance.
        assert_eq!(scroll_distance(offset_y_of(340., 600.)), 340.);
    }

    #[test]
    fn thumb_follows_the_distance_down_the_track() {
        // A 400 px viewport over 600 px of overflow: a 400 px track.
        let thumb = thumb_len(400., 600., 17., 400.);
        assert!(thumb > 17. && thumb < 400.);
        // At the top the thumb is at the top; scrolled down (offset -340)
        // it sits below, and at the bottom it rests at the track's end.
        assert_eq!(thumb_pos(scroll_distance(0.), 600., 400., thumb), 0.);
        assert!(thumb_pos(scroll_distance(-340.), 600., 400., thumb) > 0.);
        assert_eq!(
            thumb_pos(scroll_distance(-600.), 600., 400., thumb),
            400. - thumb
        );
        // Nothing to scroll: no thumb.
        assert_eq!(thumb_len(400., 0., 17., 400.), 0.);
        assert_eq!(thumb_pos(0., 0., 400., 0.), 0.);
    }

    #[test]
    fn page_steps_are_distances_and_clamp() {
        // 0.875 of a 400 px viewport per step, clamped at both ends.
        assert_eq!(page_step(0., 1., 0.875, 400., 600.), 350.);
        assert_eq!(page_step(350., 1., 0.875, 400., 600.), 600.);
        assert_eq!(page_step(100., -1., 0.875, 400., 600.), 0.);
    }

    #[test]
    fn a_track_press_pages_toward_the_pointer() {
        // 400 px viewport, 600 px overflow: the thumb is some 160 px tall at
        // the top when unscrolled. A press below it pages down one step, a
        // press above the (scrolled) thumb pages up, and a press on the thumb
        // itself does nothing.
        let (max, track) = (600., 400.);
        let thumb = thumb_len(400., max, 17., track);
        assert_eq!(
            page_toward(0., max, track, thumb, 300., 0.875, 400.),
            Some(350.)
        );
        assert_eq!(
            page_toward(350., max, track, thumb, 10., 0.875, 400.),
            Some(0.)
        );
        let top = thumb_pos(350., max, track, thumb);
        assert_eq!(
            page_toward(350., max, track, thumb, top + thumb / 2., 0.875, 400.),
            None
        );
        // The press direction is read off the thumb's span either edge.
        assert_eq!(
            page_toward(350., max, track, thumb, top - 0.5, 0.875, 400.),
            Some(0.)
        );
        assert_eq!(
            page_toward(350., max, track, thumb, top + thumb + 0.5, 0.875, 400.),
            Some(600.)
        );
    }

    #[test]
    fn a_track_press_clamps_at_the_ends() {
        // Near either end the page lands on that end and stops there: the
        // repeated press reports the clamped distance so the caller can see
        // there is nowhere left to go.
        let (max, track) = (600., 400.);
        let thumb = thumb_len(400., max, 17., track);
        // Near an end the page lands on that end: the clamped distance is
        // reported so a repeated press can see there is nowhere left to go.
        assert_eq!(
            page_toward(500., max, track, thumb, 390., 0.875, 400.),
            Some(600.)
        );
        assert_eq!(
            page_toward(50., max, track, thumb, 5., 0.875, 400.),
            Some(0.)
        );
        // At the bottom the thumb already reaches the track's end, so a
        // press over it is a thumb press and does nothing.
        assert_eq!(
            page_toward(600., max, track, thumb, 300., 0.875, 400.),
            None
        );
        // Nothing to scroll: no thumb to dodge and nowhere to page.
        assert_eq!(page_toward(0., 0., 400., 0., 200., 0.875, 400.), Some(0.));
    }

    #[test]
    fn dragging_the_thumb_to_the_bottom_and_back_recovers() {
        // A 400 px viewport over 600 px of overflow: the thumb maps the
        // track to the scroll range in both directions (Argus
        // `offset_for_thumb`), so pulling it to the bottom lands on the full
        // distance and pulling it back up reaches the top again — no clamp
        // dead end at either end.
        let (max, track) = (600., 400.);
        let thumb = thumb_len(400., max, 17., track);
        let travel = track - thumb;
        assert_eq!(distance_for_thumb(travel, max, track, thumb), max); // bottom
        assert_eq!(distance_for_thumb(0., max, track, thumb), 0.); // and back
        // Overshooting either end clamps to that end.
        assert_eq!(distance_for_thumb(travel + 80., max, track, thumb), max);
        assert_eq!(distance_for_thumb(-80., max, track, thumb), 0.);
        // The two conversions round-trip at every stop on the way down and up.
        for distance in [0., 150., 340., 600.] {
            let pos = thumb_pos(distance, max, track, thumb);
            assert!((distance_for_thumb(pos, max, track, thumb) - distance).abs() < 0.01);
        }
    }

    #[test]
    fn the_thumb_press_zone_is_the_thumb_itself() {
        // A press on the thumb anywhere along it starts a drag; the zone is
        // exactly the thumb's own span — no shifted band that would read a
        // thumb press as a track press (the drag-to-bottom regression).
        assert!(thumb_contains(100., 50., 100.)); // its top edge
        assert!(thumb_contains(100., 50., 125.)); // its middle
        assert!(thumb_contains(100., 50., 149.9)); // just inside its end
        assert!(!thumb_contains(100., 50., 150.)); // just past its end
        assert!(!thumb_contains(100., 50., 99.9)); // just above its start
    }

    /// Hover and dragging widen the thumb from 4 px to 6 px in the 10 px
    /// gutter (Argus `scrollbar.rs` `paint`).
    #[test]
    fn the_thumb_face_widens_while_active() {
        assert_eq!(thumb_inset(false), 3.);
        assert_eq!(thumb_inset(true), 2.);
        assert_eq!(thumb_face(10., false), (4., 2.)); // a 4 px pill at rest
        assert_eq!(thumb_face(10., true), (6., 3.)); // 6 px held or hovered
    }
}

#[cfg(test)]
mod head_and_pill_tests {
    use super::*;

    #[test]
    fn group_head_whitespace_stays_balanced_around_the_title() {
        let head = group_head_metrics();
        // Account for roughly 1 px of leading above the ink and 2 px below
        // when checking the visual balance. See [`HeadMetrics`].
        assert_eq!(head.pad_top, 12.);
        let above = head.pad_top + 1.;
        let below = 2. + head.pad_bottom + head.rule;
        assert!((above - below).abs() <= 1., "the whitespace reads alike");
        assert_eq!(head.pad_bottom, 9.);
        assert_eq!(head.content_gap, 4.);
    }

    #[test]
    fn group_head_line_box_matches_the_accent_bar() {
        let head = group_head_metrics();
        // The bar beside the title is `line_box` tall: one line box, no
        // 1.4 half-leading around the glyphs (高度偏高的来源).
        assert_eq!(head.line_box, 22.);
        assert!(head.height() < 57., "shorter than the old 20/28/8/1 box");
    }

    #[test]
    fn group_head_rule_sits_at_the_box_bottom() {
        let head = group_head_metrics();
        // Keep the divider pinned and let the small gap below it scroll with the content.
        assert_eq!(head.rule, 1.);
        assert_eq!(head.content_gap, 4.);
        // 9 px below the line box reads ~10.6 px below the glyphs (this
        // port's tighter line height leaves ~2 px of leading under the ink).
        assert_eq!(head.pad_bottom, 9.);
        // The rule's bottom edge is where the box ends and where the card
        // layer's clip line takes `content_gap` off.
        let box_bottom = head.height();
        assert_eq!(
            head.clip_below_band(box_bottom),
            box_bottom + head.content_gap
        );
    }

    #[test]
    fn pill_motion_fades_in_only_from_no_pill() {
        assert_eq!(pill_motion(None, Some(2)), PillMotion::Appear);
        assert_eq!(pill_motion(Some(1), Some(2)), PillMotion::Glide);
        assert_eq!(pill_motion(Some(1), Some(1)), PillMotion::Glide);
        assert_eq!(pill_motion(None, None), PillMotion::Hidden);
        assert_eq!(pill_motion(Some(1), None), PillMotion::Hidden);
    }

    /// A dialog that fits keeps its requested width; a small window shrinks
    /// the surface to the viewport minus both edge margins — the width the
    /// collection dialog's status bar splits across (the five collection
    /// statuses were cut off in narrow windows), so the five segments stay whole at any window size.
    #[test]
    fn a_dialog_shrinks_with_the_window_and_stays_inside_its_edge_margins() {
        assert_eq!(clamp_dialog_width(560., 1280., 16.), 560.);
        // The 400 px window leaves 368 px after both margins.
        assert_eq!(clamp_dialog_width(560., 400., 16.), 368.);
        // A degenerate window never yields a negative surface.
        assert_eq!(clamp_dialog_width(560., 20., 16.), 0.);
    }
}
