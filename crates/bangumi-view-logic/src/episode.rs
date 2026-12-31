//! Episode grouping and the "mark everything up to here" selection.

use crate::format;
use crate::watch::{EpisodeForSort, trim_sort};
use bangumi_core::models::{EpStatusType, EpisodeType, SubjectType};

/// Choose the episode page content by subject type. Animation and live action share the
/// episode grid. Books use chapter and volume counters. Music and games show release
/// metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpisodeForm {
    Anime,
    Book,
    Music,
    Game,
}

/// Other subject types use the same form as animation.
pub fn form_of(subject_type: SubjectType) -> EpisodeForm {
    match subject_type {
        SubjectType::Book => EpisodeForm::Book,
        SubjectType::Music => EpisodeForm::Music,
        SubjectType::Game => EpisodeForm::Game,
        _ => EpisodeForm::Anime,
    }
}

/// Group episodes by chapter type, keeping types in declaration order and
/// episodes sorted within each group.
pub fn group_episodes(eps: &[EpisodeForSort]) -> Vec<(EpisodeType, Vec<EpisodeForSort>)> {
    let mut out: Vec<(EpisodeType, Vec<EpisodeForSort>)> = Vec::new();
    for ty in EpisodeType::ALL {
        let mut group: Vec<EpisodeForSort> = eps.iter().filter(|e| e.kind == ty).cloned().collect();
        if !group.is_empty() {
            group.sort_by(|a, b| {
                a.sort
                    .partial_cmp(&b.sort)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            out.push((ty, group));
        }
    }
    out
}

/// The selection of the "看到这里" batch action: every unmarked episode of the
/// same type from the start of the group up to (and including) the clicked one.
pub fn batch_seen_selection(eps: &[EpisodeForSort], clicked_id: i64) -> Vec<i64> {
    let Some(clicked) = eps.iter().find(|e| e.id == clicked_id) else {
        return Vec::new();
    };
    let mut group: Vec<&EpisodeForSort> = eps.iter().filter(|e| e.kind == clicked.kind).collect();
    group.sort_by(|a, b| {
        a.sort
            .partial_cmp(&b.sort)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    // Stop at the clicked position even when several episodes have the same sort number.
    let stop = group.iter().position(|e| e.id == clicked_id).unwrap_or(0);
    group
        .into_iter()
        .take(stop + 1)
        .filter(|e| e.ep_status == EpStatusType::Remove)
        .map(|e| e.id)
        .collect()
}

/// Every unmarked main episode (used when the collection status is changed to
/// "watched" with `EpsBatch` enabled).
pub fn all_unmarked_main(eps: &[EpisodeForSort]) -> Vec<i64> {
    eps.iter()
        .filter(|e| e.is_main() && e.ep_status == EpStatusType::Remove)
        .map(|e| e.id)
        .collect()
}

// ---------------------------------------------------------------------------
// Episode tile model (derived once per data change, drawn every frame)
// ---------------------------------------------------------------------------

/// One episode tile's derived view model: everything the tile grid draws
/// from, computed when the episode data changes instead of per frame. The
/// anchored panel body reads `ep` only while its tile's panel is open.
#[derive(Debug, Clone, PartialEq)]
pub struct EpisodeTile {
    /// Stable element key (the episode id as text).
    pub key: String,
    /// The label on the tile (`trim_sort(ep.sort)`), precomputed so the
    /// frame allocates nothing per tile.
    pub label: String,
    /// Color family used to draw the episode tile.
    pub state: format::EpTileState,
    /// The episode record itself.
    pub ep: EpisodeForSort,
}

/// The grouped tile model of an episode set: one entry per broadcast kind,
/// tiles sorted within each group exactly as [`group_episodes`] orders them.
pub fn tile_groups(eps: &[EpisodeForSort]) -> Vec<(EpisodeType, Vec<EpisodeTile>)> {
    group_episodes(eps)
        .into_iter()
        .map(|(ty, group)| {
            let tiles = group
                .into_iter()
                .map(|ep| EpisodeTile {
                    key: ep.id.to_string(),
                    label: trim_sort(ep.sort),
                    state: format::ep_tile_state(ep.ep_status, &ep.status),
                    ep,
                })
                .collect();
            (ty, tiles)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Wrap-row windowing for the fixed-size tile grid
// ---------------------------------------------------------------------------

/// How many `tile`-wide tiles with `gap` fit across `width` when wrapped
/// (the greedy flex-wrap fill: `n` tiles span `n * tile + (n - 1) * gap`).
/// Always at least one column.
pub fn tile_columns(width: f32, tile: f32, gap: f32) -> usize {
    let cols = ((width + gap) / (tile + gap)).floor();
    (cols as usize).max(1)
}

/// How many wrap rows `count` tiles take at `cols` columns per row.
pub fn tile_row_count(count: usize, cols: usize) -> usize {
    if count == 0 { 0 } else { count.div_ceil(cols) }
}

/// The rows of a wrap block that intersect the window: `rows` rows stacked
/// at `pitch` px, the first row's top sitting at `rows_y0 - scroll` in
/// window coordinates on a `win_h`-tall window, with `over` px of overscan
/// on both sides (a row is kept while any part of it could be on screen).
/// Returns `start..end`; a block whose rows are all off screen yields an
/// empty range at one of its ends.
pub fn visible_row_range(
    rows_y0: f32,
    scroll: f32,
    win_h: f32,
    over: f32,
    pitch: f32,
    rows: usize,
) -> std::ops::Range<usize> {
    if rows == 0 {
        return 0..0;
    }
    let top = rows_y0 - scroll;
    // Row r spans [top + r*pitch, top + r*pitch + pitch) generously.
    let first = (-over - pitch - top) / pitch;
    let last = (win_h + over - top) / pitch;
    let start = (first.ceil() as isize).clamp(0, rows as isize) as usize;
    let end = ((last.floor() as isize) + 1).clamp(0, rows as isize) as usize;
    start..end.max(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subject_types_select_their_episode_forms() {
        assert_eq!(form_of(SubjectType::Anime), EpisodeForm::Anime);
        assert_eq!(form_of(SubjectType::Real), EpisodeForm::Anime);
        assert_eq!(form_of(SubjectType::Book), EpisodeForm::Book);
        assert_eq!(form_of(SubjectType::Music), EpisodeForm::Music);
        assert_eq!(form_of(SubjectType::Game), EpisodeForm::Game);
    }

    fn ep(id: i64, sort: f64, ty: EpisodeType, status: EpStatusType) -> EpisodeForSort {
        EpisodeForSort {
            id,
            sort,
            kind: ty,
            ep_status: status,
            ..Default::default()
        }
    }

    #[test]
    fn groups_by_type() {
        let eps = vec![
            ep(1, 1.0, EpisodeType::Main, EpStatusType::Remove),
            ep(2, 1.0, EpisodeType::Op, EpStatusType::Remove),
            ep(3, 2.0, EpisodeType::Main, EpStatusType::Remove),
        ];
        let groups = group_episodes(&eps);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, EpisodeType::Main);
        assert_eq!(groups[0].1.len(), 2);
    }

    #[test]
    fn batch_takes_unmarked_up_to_click() {
        let eps = vec![
            ep(1, 1.0, EpisodeType::Main, EpStatusType::Remove),
            ep(2, 2.0, EpisodeType::Main, EpStatusType::Watched),
            ep(3, 3.0, EpisodeType::Main, EpStatusType::Remove),
            ep(4, 4.0, EpisodeType::Main, EpStatusType::Remove),
        ];
        assert_eq!(batch_seen_selection(&eps, 3), vec![1, 3]);
        assert_eq!(batch_seen_selection(&eps, 4), vec![1, 3, 4]);
        // ep2 itself is watched; only ep1 remains before it.
        assert_eq!(batch_seen_selection(&eps, 2), vec![1]);
        assert_eq!(batch_seen_selection(&eps, 1), vec![1]);
    }

    #[test]
    fn tile_model_carries_the_prerendered_label_and_state() {
        let eps = vec![ep(7, 13.0, EpisodeType::Main, EpStatusType::Watched)];
        let groups = tile_groups(&eps);
        assert_eq!(groups.len(), 1);
        let tile = &groups[0].1[0];
        assert_eq!(tile.key, "7");
        // Integral episode numbers have no fractional suffix.
        assert_eq!(tile.label, "13");
        assert_eq!(tile.state, format::EpTileState::Watched);
    }

    #[test]
    fn wrap_columns_fit_the_greedy_fill() {
        // 40 px tiles with an 8 px gap: 23 columns span 23*40 + 22*8 = 1096.
        assert_eq!(tile_columns(1096., 40., 8.), 23);
        assert_eq!(tile_columns(1095., 40., 8.), 22);
        assert_eq!(tile_columns(47., 40., 8.), 1);
        assert_eq!(tile_columns(0., 40., 8.), 1);
    }

    #[test]
    fn wrap_rows_cover_every_tile() {
        assert_eq!(tile_row_count(0, 23), 0);
        assert_eq!(tile_row_count(1, 23), 1);
        assert_eq!(tile_row_count(23, 23), 1);
        assert_eq!(tile_row_count(24, 23), 2);
    }

    #[test]
    fn visible_rows_keep_the_rows_on_screen_and_their_neighbours() {
        // Twenty 48 px rows starting at window y = 100, in a 300 px window
        // with 48 px of overscan: rows 0..6 are kept (row 5 starts at 340,
        // inside 300 + 48; row 6 starts at 388, outside).
        assert_eq!(visible_row_range(100., 0., 300., 48., 48., 20), 0..6);
        // Scrolled down 400 px: the kept rows move up with the block.
        assert_eq!(visible_row_range(100., 400., 300., 48., 48., 20), 5..14);
        // Scrolled far past the block: nothing of it is left to draw.
        assert_eq!(visible_row_range(100., 5000., 300., 48., 48., 20), 20..20);
    }

    #[test]
    fn visible_rows_clamp_to_the_block() {
        assert_eq!(visible_row_range(-5000., 0., 300., 48., 48., 20), 20..20);
        assert_eq!(visible_row_range(0., 0., 300., 48., 48., 1), 0..1);
    }
}
