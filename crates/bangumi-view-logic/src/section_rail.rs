//! Pure math for the shared section rail (scroll following, smooth jumps,
//! anchor holding and the rail's measured width), translated from the
//! UI-side loops of Argus `src-gpui/src/frontend/pages/section_rail.rs`
//! (`follow` :326-394, `jump` :412-428, `hold_anchor` :268-296, the width
//! judgment :700-778) into plain functions on floats. The renderer keeps the
//! GPUI types; everything testable lives here.

use crate::flip;

/// Geometry of the rail entries (Argus `section_rail.rs:10-14`): the values
/// the width math needs. The card-column constants stay with the renderer.
pub const MIN_RAIL: f32 = 180.;
pub const NAV_LEFT: f32 = 14.;
pub const NAV_RIGHT: f32 = 12.;
pub const NAV_GAP: f32 = 10.;
pub const DOT: f32 = 6.;
/// The page's width at most that leaves no room for a list of the shortest
/// names (`:22`).
pub const NARROW: f32 = 900.;

/// The width of the rail: `MIN_RAIL`, or the widest measured entry name plus
/// its controls (icon box + gaps) and, for an entry that draws one, the
/// update dot (`:700-711`). `entries` carries `(measured name width, draws
/// dot)` per section; `rem_size` is the icon box width (the root font size,
/// `window.rem_size()` in Argus).
pub fn rail_width(entries: &[(f32, bool)], rem_size: f32) -> f32 {
    let controls = NAV_LEFT + rem_size + NAV_GAP + NAV_RIGHT;
    entries.iter().fold(MIN_RAIL, |width, (text, dot)| {
        let dot = if *dot { NAV_GAP + DOT } else { 0. };
        width.max(text.ceil() + controls + dot)
    })
}

/// The page width at which the rail collapses beside the cards: `NARROW`
/// plus the room the widest name takes beyond `MIN_RAIL` (`:775-776`).
pub fn narrow_threshold(rail_w: f32) -> f32 {
    NARROW + (rail_w - MIN_RAIL)
}

/// The section marked while the page scrolls: the last one whose top has
/// crossed the moving cut-off line `view_h * (0.1 + 0.25*start + 0.6*end)`,
/// where `start`/`end` describe how close the view is to either end
/// (`:376-389`); a view scrolled to the very bottom marks the last section
/// (`:390-392`). `tops` are the sections' layout tops and `scrolled` the
/// scroll distance, both in px from the content top (`tops[0] = 0`);
/// `max_scroll` is the container's maximum scroll distance.
pub fn follow_pick(tops: &[f32], scrolled: f32, view_h: f32, max_scroll: f32) -> usize {
    let Some(_) = tops.first() else {
        return 0;
    };
    let y = scrolled.max(0.);
    let half = (view_h / 2.).max(1.);
    let start = (y / half).min(1.);
    let end = (1. - (max_scroll - y) / half).max(0.);
    let line = view_h * (0.1 + 0.25 * start + 0.6 * end);
    let mut current = 0;
    for (index, top) in tops.iter().enumerate() {
        if top - y <= line {
            current = index;
        }
    }
    if y >= max_scroll - 4. && max_scroll > 0. {
        current = tops.len() - 1;
    }
    current
}

/// The scroll offset that brings a section's `item_top` to the top of the
/// view when it is picked in the list, clamped to the scroll range
/// (`:341-346`): negative, as GPUI's offset is.
pub fn jump_target(item_top: f32, max_scroll: f32) -> f32 {
    (-item_top).max(-max_scroll).min(0.)
}

/// The least scroll that brings a rail entry (`item_top`, `item_h`) fully
/// into a viewport of `view` px at the current `offset_y`: no movement while
/// it is already visible, otherwise only the shortfall above or below it
/// (align the overflowing edge). Clamped to the scroll range; GPUI's offset
/// is negative. Used when the marked section changes from the content
/// scroll: align the rail list once, without a page-like jump.
pub fn reveal_target(offset_y: f32, view: f32, item_top: f32, item_h: f32, max_scroll: f32) -> f32 {
    let scrolled = -offset_y;
    let bottom = item_top + item_h;
    let target = if item_top < scrolled {
        item_top
    } else if bottom > scrolled + view {
        bottom - view
    } else {
        scrolled
    };
    -target.clamp(0., max_scroll.max(0.))
}

/// The offset corrected while the anchored section moves under a height
/// change above it: its top moved by `moved` px, so the offset moves with it
/// to keep the section where it is (`:281-289`).
pub fn hold_anchor_adjust(offset_y: f32, moved: f32) -> f32 {
    (offset_y - moved).min(0.)
}

/// The anchor to hold: the last section that starts at or above the top of
/// the view (`:290-295`), as `(index, top)`; `tops[0]` is 0, so the first
/// section always qualifies while any section is shown.
pub fn anchor_pick(tops: &[f32], scrolled: f32) -> Option<(usize, f32)> {
    let view = scrolled + 0.5;
    tops.iter()
        .enumerate()
        .take_while(|&(_, top)| *top <= view)
        .map(|(index, top)| (index, *top))
        .last()
}

/// A height move the anchor holding acts on: below this the tops are the
/// same measurement twice (the probe reads the layout exactly — it subtracts
/// the very offset the layout snapped in), so there is nothing to follow.
const ANCHOR_EPS: f32 = 0.01;

/// One anchor-holding step over a page's probe results (the loop Argus
/// `section_rail.rs:268-296` runs once per layout): `measured[i]` is
/// section `i`'s top in content space as the page last measured it, or
/// `None` while its probe has not run (probes read one frame behind the
/// layout, `bounds_for_item`'s timing). Returns the offset to scroll to and
/// the anchor to hold next.
///
/// Wait for every section to report its position before choosing an anchor.
/// Using zero for unmeasured sections selects the last section and makes the
/// first real measurement scroll the page by its entire offset. Keep the
/// restored scroll position until the first complete measurement.
pub fn hold_anchor_step(
    measured: &[Option<f32>],
    anchor: Option<(usize, f32)>,
    offset_y: f32,
) -> (f32, Option<(usize, f32)>) {
    let Some(tops) = measured.iter().copied().collect::<Option<Vec<f32>>>() else {
        return (offset_y, None);
    };
    let mut offset_y = offset_y;
    if let Some((index, was)) = anchor
        && index < tops.len()
    {
        let moved = tops[index] - was;
        if moved.abs() > ANCHOR_EPS {
            offset_y = hold_anchor_adjust(offset_y, moved);
        }
    }
    let anchor = anchor_pick(&tops, -offset_y);
    (offset_y, anchor)
}

/// The delay before a section's `rank`-th folded card unfolds: 24 ms apart,
/// capped at 120 ms (`:33`, `flip::stagger`).
pub fn fold_rank_stagger(rank: usize) -> u64 {
    flip::stagger(rank, flip::FOLD_STAGGER_MS, flip::FOLD_STAGGER_CAP_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_width_measures_names_and_keeps_the_floor() {
        // Controls: 14 + 13 (rem) + 10 + 12 = 49.
        // A narrow entry keeps the MIN_RAIL floor.
        assert_eq!(rail_width(&[], 13.), MIN_RAIL);
        assert_eq!(rail_width(&[(100., false)], 13.), MIN_RAIL);
        assert_eq!(rail_width(&[(150., false)], 13.), 199.);
        // The widest entry decides; its dot adds NAV_GAP + DOT.
        assert_eq!(rail_width(&[(150., false), (200., true)], 13.), 265.);
    }

    #[test]
    fn narrow_threshold_grows_with_the_widest_name() {
        assert_eq!(narrow_threshold(MIN_RAIL), NARROW);
        assert_eq!(narrow_threshold(265.), 985.);
    }

    #[test]
    fn follow_marks_the_last_section_across_the_cut_off_line() {
        let tops = [0., 500., 1000.];
        // At the top only the first section has crossed the line (80 px).
        assert_eq!(follow_pick(&tops, 0., 800., 600.), 0);
        // Scrolled down, the line sweeps toward the bottom (640 px).
        assert_eq!(follow_pick(&tops, 500., 800., 600.), 2);
        // At the very bottom the last section is marked.
        assert_eq!(follow_pick(&tops, 600., 800., 600.), 2);
        assert_eq!(follow_pick(&[], 0., 800., 600.), 0);
    }

    #[test]
    fn jump_target_clamps_to_the_scroll_range() {
        assert_eq!(jump_target(300., 1000.), -300.);
        assert_eq!(jump_target(300., 200.), -200.);
        assert_eq!(jump_target(-50., 200.), 0.);
    }

    #[test]
    fn hold_anchor_moves_the_offset_with_the_section() {
        assert_eq!(hold_anchor_adjust(-300., 40.), -340.);
        assert_eq!(hold_anchor_adjust(-300., -40.), -260.);
        // Never past the top.
        assert_eq!(hold_anchor_adjust(-10., -50.), 0.);
    }

    #[test]
    fn anchor_pick_takes_the_last_section_above_the_view_top() {
        let tops = [0., 500., 1000.];
        assert_eq!(anchor_pick(&tops, 0.), Some((0, 0.)));
        assert_eq!(anchor_pick(&tops, 520.), Some((1, 500.)));
        assert_eq!(anchor_pick(&tops, 1200.), Some((2, 1000.)));
    }

    #[test]
    fn unmeasured_frames_leave_the_startup_offset_at_the_top() {
        // Before the page's probe has measured anything the step knows
        // nothing: it must not move the offset and must not pin an anchor on
        // a made-up 0.0 top (that dragged the schedule's startup viewport
        // down to the last group — 启动落点应为顶部).
        assert_eq!(hold_anchor_step(&[None, None, None], None, 0.), (0., None));
        assert_eq!(hold_anchor_step(&[], None, 0.), (0., None));
        // The first complete measurement only establishes the anchor: it
        // cannot say anything moved, so the offset still does not move.
        let measured = [Some(24.), Some(524.), Some(1024.)];
        assert_eq!(hold_anchor_step(&measured, None, 0.), (0., None));
    }

    #[test]
    fn the_schedule_startup_sequence_never_moves_the_offset() {
        // The whole startup: unmeasured frames, the first real measurement,
        // then ordinary frames at the top of the week. The offset stays 0.
        let mut offset = 0.;
        let mut anchor = None;
        for measured in [
            vec![None, None, None],
            vec![Some(24.), Some(524.), Some(1024.)],
            vec![Some(24.), Some(524.), Some(1024.)],
        ] {
            let (next_offset, next_anchor) = hold_anchor_step(&measured, anchor, offset);
            offset = next_offset;
            anchor = next_anchor;
        }
        assert_eq!(offset, 0., "startup scroll left the top");
    }

    #[test]
    fn hold_anchor_follows_the_held_section_and_ignores_unmeasured_frames() {
        let measured = [Some(24.), Some(524.), Some(1024.)];
        // Scrolled past the second section's top: it is the anchor.
        let (offset, anchor) = hold_anchor_step(&measured, None, -600.);
        assert_eq!(offset, -600.);
        assert_eq!(anchor, Some((1, 524.)));
        // 40 px of content enter above it: the offset moves with it so the
        // section stays where it is under the pointer.
        let grown = [Some(24.), Some(564.), Some(1064.)];
        assert_eq!(
            hold_anchor_step(&grown, anchor, -600.),
            (-640., Some((1, 564.)))
        );
        // A frame that lost a measurement holds nothing and corrects
        // nothing — it cannot say anything moved.
        assert_eq!(
            hold_anchor_step(&[Some(24.), None, Some(1064.)], Some((1, 564.)), -640.),
            (-640., None)
        );
    }

    #[test]
    fn hold_anchor_never_corrects_past_the_top() {
        // Content leaves above the held section (it moved up 40 px): the
        // offset follows up to the top of the content and no further.
        let shrunk = [Some(24.), Some(40.), Some(1064.)];
        assert_eq!(hold_anchor_step(&shrunk, Some((1, 80.)), -10.).0, 0.);
    }

    #[test]
    fn folded_cards_unfold_24ms_apart_capped_at_120() {
        assert_eq!(fold_rank_stagger(0), 0);
        assert_eq!(fold_rank_stagger(1), 24);
        assert_eq!(fold_rank_stagger(5), 120);
        assert_eq!(fold_rank_stagger(10), 120);
    }

    #[test]
    fn reveal_target_scrolls_the_least_needed_to_make_a_rail_row_visible() {
        // Already fully in view: no movement at all.
        assert_eq!(reveal_target(-100., 300., 120., 36., 1_000.), -100.);
        // Above the view: bring its top to the top (scroll up by 80).
        assert_eq!(reveal_target(-100., 300., 20., 36., 1_000.), -20.);
        // Below the view: bring its bottom to the bottom — only the 16 px
        // shortfall, not the whole page.
        assert_eq!(reveal_target(-100., 300., 380., 36., 1_000.), -116.);
        // The row touching either viewport edge is already visible.
        assert_eq!(reveal_target(-100., 300., 100., 36., 1_000.), -100.);
        assert_eq!(reveal_target(-100., 300., 364., 36., 1_000.), -100.);
        // Clamped to the list's own scroll range.
        assert_eq!(reveal_target(-100., 300., 380., 36., 50.), -50.);
        assert_eq!(reveal_target(0., 300., 0., 36., 1_000.), 0.);
        // A row taller than the view can only align one edge; the top wins
        // (keeps the start readable) then the range clamp still holds.
        assert_eq!(reveal_target(-100., 20., 50., 36., 1_000.), -50.);
    }
}
