//! The collection rating row uses equal star lanes. A press begins a drag, movement selects
//! a score and release keeps the selected value. The host supplies the painted bounds.

/// Map a window coordinate to a one-based star lane. Dragging to the left edge clears the
/// rating. Clamp at the right edge and return None until the width and lane count are
/// usable.
pub fn score_at(x: f32, left: f32, width: f32, max: usize) -> Option<usize> {
    if max == 0 || !width.is_finite() || width <= 0. || !x.is_finite() || !left.is_finite() {
        return None;
    }
    let lane = (x - left) * max as f32 / width;
    if lane <= 0. {
        return Some(0);
    }
    if lane >= max as f32 {
        return Some(max);
    }
    Some(((lane.floor() as usize) + 1).clamp(1, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: f32 = 40.;
    const WIDTH: f32 = 200.;
    const MAX: usize = 10;

    /// A press anywhere inside a star's lane picks that star.
    #[test]
    fn each_star_lane_picks_its_own_score() {
        for star in 1..=MAX {
            let lane = WIDTH / MAX as f32;
            let start = LEFT + (star - 1) as f32 * lane;
            let middle = start + lane / 2.;
            let almost_end = start + lane - 0.01;
            assert_eq!(score_at(middle, LEFT, WIDTH, MAX), Some(star));
            assert_eq!(score_at(almost_end, LEFT, WIDTH, MAX), Some(star));
        }
    }

    /// The lane's right edge already belongs to the next star: dragging
    /// right raises the score at every boundary, never keeping the lower one.
    #[test]
    fn lane_boundaries_belong_to_the_next_star() {
        let lane = WIDTH / MAX as f32;
        for star in 2..=MAX {
            let boundary = LEFT + (star - 1) as f32 * lane;
            assert_eq!(score_at(boundary, LEFT, WIDTH, MAX), Some(star));
            assert_eq!(score_at(boundary - 0.01, LEFT, WIDTH, MAX), Some(star - 1));
        }
    }

    /// The row edges are the slider's ends: the start reads 0 (unrated), and
    /// the right edge clamps to `max`; leaving the row on either side clamps.
    #[test]
    fn the_ends_read_zero_and_max() {
        assert_eq!(score_at(LEFT, LEFT, WIDTH, MAX), Some(0));
        assert_eq!(score_at(LEFT - 15., LEFT, WIDTH, MAX), Some(0));
        assert_eq!(score_at(LEFT + WIDTH, LEFT, WIDTH, MAX), Some(MAX));
        assert_eq!(score_at(LEFT + WIDTH + 80., LEFT, WIDTH, MAX), Some(MAX));
    }

    /// Dragging left across the first lane lands on the 0 end; one step in
    /// reads 1, so the whole row is covered.
    #[test]
    fn drag_left_of_the_row_clears_the_score() {
        let lane = WIDTH / MAX as f32;
        assert_eq!(score_at(LEFT + lane - 0.01, LEFT, WIDTH, MAX), Some(1));
        assert_eq!(score_at(LEFT - 0.01, LEFT, WIDTH, MAX), Some(0));
    }

    /// Without a painted width there is nothing to map (the view calls the
    /// mapping on the first frame and must not pick a score blindly).
    #[test]
    fn an_unmeasured_row_yields_none() {
        assert_eq!(score_at(100., 0., 0., MAX), None);
        assert_eq!(score_at(100., 0., -10., MAX), None);
        assert_eq!(score_at(100., 0., f32::NAN, MAX), None);
        assert_eq!(score_at(f32::INFINITY, 0., WIDTH, MAX), None);
        assert_eq!(score_at(100., f32::NAN, WIDTH, MAX), None);
        assert_eq!(score_at(100., 0., WIDTH, 0), None);
    }

    /// A single star behaves like the whole row: 0 at its start, 1 anywhere
    /// inside, and still 1 past its right edge.
    #[test]
    fn a_single_star_is_coverage_one() {
        assert_eq!(score_at(10., 10., 20., 1), Some(0));
        assert_eq!(score_at(10.01, 10., 20., 1), Some(1));
        assert_eq!(score_at(29.99, 10., 20., 1), Some(1));
        assert_eq!(score_at(30., 10., 20., 1), Some(1));
    }
}
