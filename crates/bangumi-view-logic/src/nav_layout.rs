//! Window geometry for side navigation, tabs, selection marks and the page bar.
//! Use Argus frontend/layout.rs metrics and keep the formulas independent of UI types.

use crate::page::Page;

/// Argus `side_nav.rs`, mirrored by the layout tokens in `resources/theme.json`.
pub const NAV_WIDTH: f32 = 184.;
/// The smallest settled width with labels. A drag can cross the gap to the rail.
pub const NAV_MIN_WIDTH: f32 = 80.;
pub const NAV_MAX_WIDTH: f32 = 320.;
pub const NAV_RAIL: f32 = 48.;
/// The narrowest page beside the side navigation: a narrower window moves
/// the navigation to the top (Argus `layout.rs:18`).
pub const MIN_PAGE_CONTENT_WIDTH: f32 = 160.;
/// Below this page width the sidebar collapses without changing its saved
/// width (Argus `layout.rs:21`).
pub const MIN_INTERACTIVE_PAGE_WIDTH: f32 = 256.;
/// Navigation width change per arrow key on its edge (Argus `layout.rs:24`).
/// Mirrors the `navKeyStep` token.
pub const NAV_KEY_STEP: f32 = 16.;

/// The page bar's compact levels (`fit_toolbar`), after the full bar (0):
/// the labelled choices fold into drop-downs, the top navigation's tabs show
/// only their icons, and last the page's controls take a row of their own
/// (Argus `layout.rs:25-31`).
pub const FOLD: u8 = 1;
pub const ICONS: u8 = 2;
pub const OWN_ROW: u8 = 3;

/// A side entry's slot step includes the gap before the next row.
pub const SIDE_ENTRY_HEIGHT: f32 = 36.;
pub const SIDE_GAP: f32 = 4.;
pub const SIDE_ENTRY_STEP: f32 = SIDE_ENTRY_HEIGHT + SIDE_GAP;
/// Half a side entry's row: slot top to centre.
pub const SIDE_ENTRY_CENTER: f32 = SIDE_ENTRY_HEIGHT / 2.;
/// The shift the temporary entry's divider slot adds to everything below it:
/// the slot itself (the 1 px bar with 6 px of air above and below = 13 px)
/// plus the one extra row gap opening it inserts — the row step below already
/// carries the gap the slot replaces (17 px at the standard 4 px gap).
pub const TEMP_DIVIDER: f32 = TEMP_DIVIDER_SLOT + SIDE_GAP;
/// The temporary entry's divider slot height itself (1 px bar + 6 px either
/// side), as the entry column draws it in one gap-separated box.
pub const TEMP_DIVIDER_SLOT: f32 = 13.;
/// The side pane's bottom inset (Argus `layout.rs:685` `pb(8)`).
pub const SIDE_BOTTOM_INSET: f32 = 8.;

/// The expanded width is rounded only when saved or restored.
pub fn clamp_nav_width(width: f32) -> f32 {
    if width.is_finite() {
        width.round().clamp(NAV_MIN_WIDTH, NAV_MAX_WIDTH)
    } else {
        NAV_WIDTH
    }
}

/// Argus `SideNav` tracks the pointer continuously. Hysteresis only affects
/// the destination on release, so reversing a drag never moves the divider.
pub struct NavResize {
    start: f32,
    pub width: f32,
    pub expanded: bool,
}

impl NavResize {
    pub fn new(start: f32, expanded: bool) -> Self {
        Self {
            start,
            width: start,
            expanded,
        }
    }

    pub fn drag(&mut self, dx: f32, viewport: f32) {
        const MIDPOINT: f32 = (NAV_MIN_WIDTH + NAV_RAIL) / 2.;
        let threshold = MIDPOINT + if self.expanded { -4. } else { 4. };
        self.width = visible_nav_width((self.start + dx).min(NAV_MAX_WIDTH), viewport);
        self.expanded = self.width >= threshold;
    }

    /// A click or an outward drag against the window limit must not replace
    /// the user's stored width with the temporarily narrowed one.
    pub fn finish(self) -> Option<f32> {
        (self.width != self.start).then(|| {
            if self.expanded {
                clamp_nav_width(self.width)
            } else {
                NAV_RAIL
            }
        })
    }
}

/// The arrows stop at the smallest labelled width before crossing to icons.
pub fn nav_key_width(width: f32, key: &str) -> Option<f32> {
    Some(match key {
        "left" if width <= NAV_MIN_WIDTH => NAV_RAIL,
        "left" => clamp_nav_width(width - NAV_KEY_STEP),
        "right" => clamp_nav_width(width + NAV_KEY_STEP),
        "home" => NAV_MIN_WIDTH,
        "end" => NAV_MAX_WIDTH,
        _ => return None,
    })
}

#[derive(Clone, Copy)]
pub struct SideLabels {
    pub gap: f32,
    pub available: f32,
    pub opacity: f32,
}

/// Match Argus `side_labels` and `label_progress`. Keep the icon fixed and
/// fade the same minimum-width spelling throughout the gap to the rail.
pub fn side_labels(width: f32, widest: f32) -> SideLabels {
    side_labels_with_gutter(width, widest, 0.)
}

/// A scrollbar narrows the text box without changing the collapse animation.
pub fn side_labels_with_gutter(width: f32, widest: f32, gutter: f32) -> SideLabels {
    let t = ((width - NAV_RAIL) / (NAV_MIN_WIDTH - NAV_RAIL)).clamp(0., 1.);
    let opacity = t * t * (3. - 2. * t);
    // Two 4 px insets, 12 px leading padding and a 16 px icon.
    let room = width.max(NAV_MIN_WIDTH) - 2. * 4. - 12. - 16. - gutter;
    let spare = room - widest.ceil() - 1.;
    let gap = (spare / 2.).clamp(6., 12.);
    let end = (spare - gap).clamp(1., 12.);
    SideLabels {
        gap: gap * opacity * opacity,
        available: room - gap - end,
        opacity,
    }
}

/// The side navigation's width as drawn: its current width, narrowed while
/// the window would leave the page less than 256 px, down to the rail (Argus
/// `layout.rs:155-159`).
pub fn visible_nav_width(width: f32, viewport_w: f32) -> f32 {
    width
        .min(viewport_w - MIN_INTERACTIVE_PAGE_WIDTH)
        .max(NAV_RAIL)
}

/// The pane needs at least one icon's rail even when the page reserves less.
/// Slide the last part off the left edge without squeezing its controls.
pub fn side_pane_bounds(reserved: f32) -> (f32, f32) {
    let width = reserved.max(NAV_RAIL);
    (reserved - width, width)
}

/// Whether the navigation renders at the top: chosen there, or moved there
/// while the window is too narrow for it beside the page (Argus
/// `layout.rs:162-167`). Callers pass the width the side pane actually
/// draws — below its own floor (`NAV_RAIL + MIN_PAGE_CONTENT_WIDTH`) the
/// top is all that is left; a wider window keeps the side mode because
/// [`nav_auto_collapses`] has already taken the rail.
pub fn navigation_at_top(nav_top: bool, viewport_w: f32, side_w: f32) -> bool {
    nav_top || viewport_w < side_w + MIN_PAGE_CONTENT_WIDTH
}

/// Whether the side navigation collapses to its icon rail on its own: the
/// window leaves the expanded pane no room beside a `MIN_PAGE_CONTENT_WIDTH`
/// page — exactly where Argus `layout.rs:162-167` would move the navigation
/// to the top. The rail keeps the side mode instead (at the narrowest width
/// it collapses to the icon strip rather than flipping to the top mode). This is draw-time narrowing like
/// [`statusbar_narrow`] and [`fit_level`]: it lifts by itself once the window
/// has room again, and `nav_collapsed` keeps only the user's own choice —
/// nothing is written to the saved preference.
pub fn nav_auto_collapses(nav_on_side: bool, viewport_w: f32, saved_w: f32) -> bool {
    nav_on_side && viewport_w < saved_w + MIN_PAGE_CONTENT_WIDTH
}

/// Tab widths of a strip: each measured label width plus two `spacing`
/// insets (Argus `layout.rs:544-566` reserves the selected weight inside the
/// measured width; the strip's own width is text + 2 × spacing).
pub fn tab_widths(labels_w: &[f32], spacing: f32) -> Vec<f32> {
    labels_w.iter().map(|w| w + 2. * spacing).collect()
}

/// The temporary tab's divider slot width in the top strip (the 1 px bar
/// with 8 px either side), as the strip draws it in one gap-separated row.
pub const TEMP_TAB_SLOT: f32 = 17.;

/// Tab centres along a strip of `widths` laid `gap` px apart. `split` marks
/// the temporary tab: its divider slot (the 1 px bar with 8 px margins) opens
/// before it — the slot plus the one extra row gap it inserts, since the step
/// below already carries the gap the slot replaces.
pub fn tab_centers(widths: &[f32], gap: f32, split: Option<usize>) -> Vec<f32> {
    let mut centers = Vec::with_capacity(widths.len());
    let mut x = 0.;
    for (index, width) in widths.iter().enumerate() {
        if split == Some(index) {
            x += TEMP_TAB_SLOT + gap;
        }
        centers.push(x + width / 2.);
        x += width + gap;
    }
    centers
}

/// Left edge of the underline centred on the selected tab.
pub fn underline_x(center: f32, marker_w: f32) -> f32 {
    center - marker_w / 2.
}

/// Offset from the row centre to the top of the 16 px navigation mark.
pub fn side_mark_y(center: f32) -> f32 {
    center - 8.
}

pub struct SideMenu {
    /// Extra space above the bottom group. A short pane replaces it with
    /// a divider and scrolls the entire menu below the fixed toggle.
    pub bottom_margin: Option<f32>,
    /// GPUI counts divider boxes when revealing a child.
    pub selected_child: usize,
    /// Top of the indicator relative to the scrolling menu, before scrolling.
    pub marker_y: f32,
}

/// GPUI snaps each fixed length to device pixels before stacking the rows.
/// Snapping only the final position would accumulate errors at fractional DPI.
pub fn side_menu(
    index: usize,
    selected_key: &str,
    content_h: f32,
    has_temp: bool,
    snap: impl Fn(f32) -> f32,
) -> SideMenu {
    let height = snap(SIDE_ENTRY_HEIGHT);
    let gap = snap(SIDE_GAP);
    let step = height + gap;
    let divider = snap(TEMP_DIVIDER_SLOT) + gap;
    let first_bottom = Page::NAV.len() + usize::from(has_temp);
    let count = first_bottom + Page::BOTTOM.len();
    let required = step + count as f32 * step - gap
        + if has_temp { divider } else { 0. }
        + snap(SIDE_BOTTOM_INSET);
    let spare = snap(content_h - required);
    let bottom_margin = (spare >= 0.).then_some(spare);
    let bottom = Page::BOTTOM
        .iter()
        .position(|page| page.key() == selected_key);
    let row = bottom.map_or(index, |offset| first_bottom + offset);
    let dividers = usize::from(has_temp && row >= Page::NAV.len())
        + usize::from(bottom.is_some() && bottom_margin.is_none());
    let margin = if bottom.is_some() { spare.max(0.) } else { 0. };
    SideMenu {
        bottom_margin,
        selected_child: row + dividers,
        marker_y: row as f32 * step
            + dividers as f32 * divider
            + margin
            + (height - snap(16.)) / 2.,
    }
}

/// The side entry's centre in the pane at unit scale, before scrolling.
pub fn side_entry_y(index: usize, selected_key: &str, content_h: f32, has_temp: bool) -> f32 {
    let menu = side_menu(index, selected_key, content_h, has_temp, |value| value);
    top_of_entries() + menu.marker_y + 8.
}

/// Where the first entry slot starts: the collapse toggle's 36 px row and
/// its gap below.
pub fn top_of_entries() -> f32 {
    SIDE_ENTRY_STEP
}

/// The compact level the page bar's `room` allows, from the level last drawn
/// (`cur`): walk up past levels whose learned minimum room (`need[level]`,
/// 0 when unknown) the bar no longer has, then back down toward the full bar
/// while the room meets the finer level's need — `fit_toolbar`'s two walks
/// (Argus `layout.rs:1537-1564`).
pub fn fit_level(need: &[f32; 4], room: f32, cur: u8) -> u8 {
    let mut level = cur.clamp(0, OWN_ROW);
    while level < OWN_ROW && need[level as usize] > 0. && room + 0.5 < need[level as usize] {
        level += 1;
    }
    while level > 0 && room + 0.5 >= need[(level - 1) as usize] {
        level -= 1;
    }
    level
}

/// Whether the status bar narrows: its full width need exceeds the room the
/// page column leaves (Argus `layout.rs:1858-1886`).
pub fn statusbar_narrow(need: f32, available: f32) -> bool {
    need > available
}

/// Whether the top tabs' scroll must bring a tab into view: its position
/// falls outside the strip's viewport (Argus `layout.rs:78-100`
/// `TopTabScroll::reveal_selected`, arithmetic kept as-is: the item bounds
/// carry the scroll translation and the offset corrects it back, mirrored
/// strips reflecting across the viewport). `viewport`/`tab` are
/// (left, width) pairs; `scroll_x` is the handle's x offset.
pub fn tab_reveal_needed(
    viewport: (f32, f32),
    tab: (f32, f32),
    scroll_x: f32,
    mirrored: bool,
) -> bool {
    let (viewport_left, viewport_w) = viewport;
    let (tab_left, tab_w) = tab;
    let left = if mirrored {
        tab_left - scroll_x
    } else {
        tab_left + scroll_x
    };
    let last_left = viewport_left + viewport_w - tab_w.min(viewport_w);
    left < viewport_left || left > last_left
}

/// AppKit keeps its 14 pt buttons at native size. Reserve Kit's 80 pt slot
/// in content coordinates and center the buttons in the scaled title row.
pub fn mac_caption(row_height: f32, zoom: f32) -> MacCaption {
    MacCaption {
        left_padding: 80. / zoom,
        traffic_light_origin: (20., (row_height * zoom - 14.) / 2.),
    }
}

pub struct MacCaption {
    pub left_padding: f32,
    pub traffic_light_origin: (f32, f32),
}

/// The caption title's one-line width (the brand text of the title row,
/// `frontend/shell/caption.rs`): the content width less the row's fixed
/// chrome — the traffic-lights slot at the left, the caption buttons
/// column at the right, and the brand's own padding, logo and gap. The
/// title ellipsizes to this width; it never goes negative (a window
/// narrower than its chrome leaves the title nothing).
pub fn caption_title_width(
    content_w: f32,
    left_pad: f32,
    buttons_w: f32,
    brand_chrome: f32,
) -> f32 {
    (content_w - left_pad - buttons_w - brand_chrome).max(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_rounds_and_limits_the_width() {
        assert_eq!(clamp_nav_width(184.4), 184.);
        assert_eq!(clamp_nav_width(100.), 100.);
        assert_eq!(clamp_nav_width(48.), NAV_MIN_WIDTH);
        assert_eq!(clamp_nav_width(900.), NAV_MAX_WIDTH);
        // Anything not finite falls back to the default width.
        assert_eq!(clamp_nav_width(f32::NAN), NAV_WIDTH);
        assert_eq!(clamp_nav_width(f32::INFINITY), NAV_WIDTH);
    }

    #[test]
    fn drag_follows_fractional_positions_and_only_snaps_on_release() {
        for (start, end, target) in [
            (80., 59.5, NAV_RAIL),
            (80., 60., NAV_MIN_WIDTH),
            (48., 67.5, NAV_RAIL),
            (48., 68., NAV_MIN_WIDTH),
            (48., 109.6, 110.),
        ] {
            let mut drag = NavResize::new(start, start > NAV_RAIL);
            drag.drag(end - start, 1200.);
            assert_eq!(drag.width, end);
            assert_eq!(drag.finish(), Some(target));
        }
        let mut drag = NavResize::new(NAV_RAIL, false);
        for (dx, expanded) in [(16., false), (20., true), (16., true), (11., false)] {
            drag.drag(dx, 1200.);
            assert_eq!(drag.expanded, expanded);
        }
    }

    #[test]
    fn drag_preserves_a_constrained_width_until_the_divider_moves() {
        let mut drag = NavResize::new(244., true);
        drag.drag(70., 500.);
        assert_eq!(drag.finish(), None);
        let mut drag = NavResize::new(244., true);
        drag.drag(-40., 500.);
        assert_eq!(drag.finish(), Some(204.));
        let mut drag = NavResize::new(NAV_RAIL, false);
        drag.drag(700., 1200.);
        assert_eq!(drag.finish(), Some(NAV_MAX_WIDTH));
    }

    #[test]
    fn splitter_keys_move_between_the_rail_and_labelled_widths() {
        assert_eq!(nav_key_width(84., "left"), Some(80.));
        assert_eq!(nav_key_width(80., "left"), Some(48.));
        assert_eq!(nav_key_width(48., "right"), Some(80.));
        assert_eq!(nav_key_width(80., "right"), Some(96.));
        assert_eq!(nav_key_width(48., "home"), Some(80.));
        assert_eq!(nav_key_width(48., "end"), Some(320.));
        assert_eq!(nav_key_width(320., "right"), Some(320.));
        assert_eq!(nav_key_width(80., "tab"), None);
    }

    #[test]
    fn labels_fade_without_retruncating_between_rail_and_minimum() {
        let rail = side_labels(NAV_RAIL, 70.);
        let half = side_labels(64., 70.);
        let min = side_labels(NAV_MIN_WIDTH, 70.);
        assert_eq!((rail.opacity, half.opacity, min.opacity), (0., 0.5, 1.));
        assert_eq!((rail.gap, half.gap, min.gap), (0., 1.5, 6.));
        assert_eq!(half.available, min.available);
        assert!(min.available < 70.);
        assert!(side_labels(NAV_WIDTH, 70.).available >= 70.);
    }

    #[test]
    fn switching_navigation_reserves_the_sampled_width_in_either_direction() {
        for reserved in [184., 62., 48., 47., 13.25, 0., 1., 42., 48., 90., 184.] {
            let (left, width) = side_pane_bounds(reserved);
            assert_eq!(left + width, reserved);
            assert!(width >= NAV_RAIL);
            assert_eq!(left < 0., reserved < NAV_RAIL);
        }
    }

    #[test]
    fn the_visible_width_gives_way_to_the_page() {
        // Ample window: the width passes through.
        assert_eq!(visible_nav_width(208., 1200.), 208.);
        // The page keeps 256 px: the navigation narrows…
        assert_eq!(visible_nav_width(300., 500.), 244.);
        // …but only down to the rail.
        assert_eq!(visible_nav_width(300., 300.), NAV_RAIL);
    }

    #[test]
    fn a_narrow_window_moves_the_navigation_to_the_top() {
        assert!(!navigation_at_top(false, 1200., NAV_WIDTH));
        // Below the drawn side width + 160 px of page.
        assert!(navigation_at_top(
            false,
            NAV_WIDTH + MIN_PAGE_CONTENT_WIDTH - 1.,
            NAV_WIDTH
        ));
        assert!(!navigation_at_top(
            false,
            NAV_WIDTH + MIN_PAGE_CONTENT_WIDTH,
            NAV_WIDTH
        ));
        // The user's choice moves it up regardless of the width.
        assert!(navigation_at_top(true, 2000., NAV_WIDTH));
    }

    #[test]
    fn a_narrow_window_collapses_the_side_navigation_instead_of_moving_it_up() {
        // Ample room for the expanded pane: nothing changes.
        assert!(!nav_auto_collapses(true, 1200., NAV_WIDTH));
        // Collapse to the rail when the expanded pane leaves too little room.
        assert!(nav_auto_collapses(
            true,
            NAV_WIDTH + MIN_PAGE_CONTENT_WIDTH - 1.,
            NAV_WIDTH
        ));
        assert!(!nav_auto_collapses(
            true,
            NAV_WIDTH + MIN_PAGE_CONTENT_WIDTH,
            NAV_WIDTH
        ));
        // A user-narrowed pane gives way at its own threshold.
        assert!(nav_auto_collapses(
            true,
            NAV_MIN_WIDTH + MIN_PAGE_CONTENT_WIDTH - 1.,
            NAV_MIN_WIDTH
        ));
        // The user's own top choice is untouched.
        assert!(!nav_auto_collapses(false, 320., NAV_WIDTH));
        // Composed with the mode judgment: collapsed to the rail, the side
        // mode survives every window the rail fits beside the page — only
        // narrower than rail + 160 is there nothing left but the top.
        assert!(!navigation_at_top(false, 320., NAV_RAIL));
        assert!(!navigation_at_top(
            false,
            NAV_RAIL + MIN_PAGE_CONTENT_WIDTH,
            NAV_RAIL
        ));
        assert!(navigation_at_top(
            false,
            NAV_RAIL + MIN_PAGE_CONTENT_WIDTH - 1.,
            NAV_RAIL
        ));
    }

    #[test]
    fn tab_widths_add_two_insets() {
        assert_eq!(tab_widths(&[50., 33.], 12.), vec![74., 57.]);
    }

    #[test]
    fn tab_centers_walk_the_strip() {
        // Two 74 px tabs 2 px apart: centres at 37 and 113.
        assert_eq!(tab_centers(&[74., 74.], 2., None), vec![37., 113.]);
        // The temporary tab's divider slot (17 + gap) opens before it:
        // tab, gap, tab, gap, divider bar with margins, gap, tab.
        let centers = tab_centers(&[74., 74., 74.], 2., Some(2));
        assert_eq!(centers[2], 74. + 2. + 74. + 2. + 17. + 2. + 37.);
    }

    #[test]
    fn markers_anchor_to_their_centres() {
        assert_eq!(underline_x(50., 16.), 42.);
        assert_eq!(side_mark_y(100.), 92.);
    }

    #[test]
    fn side_entries_stack_with_the_temp_divider() {
        let top = top_of_entries(); // 40
        // Main entries: 40 px steps from the toggle.
        assert_eq!(side_entry_y(0, "progress", 700., false), top + 18.);
        assert_eq!(side_entry_y(3, "search", 700., false), top + 3. * 40. + 18.);
        // The temporary entry carries its divider slot: 13 px of bar plus
        // the one extra row gap it opens (the step above already carries the
        // gap the slot replaces) — 17 px, not the slot's full 21 px reach.
        assert_eq!(TEMP_DIVIDER_SLOT + 4., TEMP_DIVIDER);
        assert_eq!(
            side_entry_y(4, "episode", 700., true),
            top + 4. * 40. + 17. + 18.
        );
        // Without a temporary entry nothing shifts.
        assert_eq!(
            side_entry_y(4, "episode", 700., false),
            top + 4. * 40. + 18.
        );
        // The bottom group sits above the pane's bottom inset.
        let group_h = 3. * 40. - 4.;
        assert_eq!(
            side_entry_y(0, "user", 700., true),
            700. - 8. - group_h + 18.
        );
        assert_eq!(
            side_entry_y(2, "about", 700., true),
            700. - 8. - group_h + 2. * 40. + 18.
        );
    }

    #[test]
    fn short_side_menus_scroll_one_stack_below_the_toggle() {
        let at = |height, temp| side_menu(0, "settings", height, temp, |px| px);
        // The exact fit has no extra divider or scroll range.
        let fit = at(324., false);
        assert_eq!(fit.bottom_margin, Some(0.));
        assert_eq!((fit.selected_child, fit.marker_y), (5, 210.));
        let short = at(323., false);
        assert_eq!(short.bottom_margin, None);
        assert_eq!((short.selected_child, short.marker_y), (6, 227.));
        // Together the temporary entry and its divider need another 57 px.
        assert_eq!(at(381., true).bottom_margin, Some(0.));
        let short = at(200., true);
        assert_eq!((short.selected_child, short.marker_y), (8, 284.));
        let episode = side_menu(4, "episode", 200., true, |px| px);
        assert_eq!((episode.selected_child, episode.marker_y), (5, 187.));
        let first = side_menu(0, "progress", 200., true, |px| px);
        assert_eq!((first.selected_child, first.marker_y), (0, 10.));
    }

    #[test]
    fn side_menu_snaps_each_slot_at_fractional_scale() {
        let snap = |v: f32| (1.25 * v).round() / 1.25;
        let menu = side_menu(0, "about", 180., true, snap);
        let center = 7. * 40. + 2. * (snap(13.) + 4.) + 18.;
        assert_eq!(menu.selected_child, 9);
        assert!((menu.marker_y + 8. - center).abs() < 0.01);
        let regular = side_labels(184., 50.);
        let narrow = side_labels_with_gutter(184., 50., 10.);
        assert_eq!(narrow.opacity, regular.opacity);
        assert_eq!(regular.available - narrow.available, 10.);
    }

    #[test]
    fn fit_level_walks_both_ways() {
        // Unknown need fits: the full bar.
        assert_eq!(fit_level(&[0.; 4], 400., 0), 0);
        // Room rules out the full bar and the fold level.
        assert_eq!(fit_level(&[600., 500., 0., 0.], 400., 0), 2);
        // Coming back, the finer level's need pulls the level down.
        assert_eq!(fit_level(&[600., 500., 0., 0.], 520., 2), 1);
        assert_eq!(fit_level(&[600., 500., 0., 0.], 610., 2), 0);
        // The last level never steps past `OWN_ROW`.
        assert_eq!(fit_level(&[900., 900., 900., 900.], 100., 0), OWN_ROW);
        // A stale finer level walks up again.
        assert_eq!(fit_level(&[500., 0., 0., 0.], 300., 0), 1);
    }

    #[test]
    fn the_status_bar_narrows_on_short_room() {
        assert!(!statusbar_narrow(300., 300.));
        assert!(statusbar_narrow(301., 300.));
    }

    #[test]
    fn a_tab_outside_the_strip_is_revealed() {
        // Fully inside the 200 px viewport: nothing to scroll.
        assert!(!tab_reveal_needed((0., 200.), (50., 44.), 0., false));
        // Cut off at the right edge, and past the left.
        assert!(tab_reveal_needed((0., 200.), (180., 44.), 0., false));
        assert!(tab_reveal_needed((0., 200.), (-44., 44.), 0., false));
        // A tab wider than the viewport counts revealed once its left edge
        // is in sight (`last_left` floors at the viewport's left).
        assert!(!tab_reveal_needed((0., 200.), (0., 300.), 0., false));
        // The offset corrects the carried translation back; a mirrored
        // strip reflects it across the viewport.
        assert!(!tab_reveal_needed((0., 200.), (140., 44.), -40., false));
        assert!(tab_reveal_needed((0., 200.), (140., 44.), -40., true));
    }

    #[test]
    fn mac_buttons_keep_their_native_slot_as_the_title_row_scales() {
        assert_eq!(mac_caption(48., 1.).traffic_light_origin, (20., 17.));
        for zoom in [0.8, 1., 1.01, 1.25, 1.5] {
            let caption = mac_caption(48., zoom);
            assert!((caption.left_padding * zoom - 80.).abs() < 0.001);
            assert_eq!(caption.traffic_light_origin.1 + 7., 24. * zoom);
        }
    }

    #[test]
    fn the_caption_title_keeps_the_row_chrome_clear() {
        // 1180 content − 80 traffic-lights slot − 32 pin − 38 brand chrome.
        assert_eq!(caption_title_width(1180., 80., 32., 38.), 1030.);
        // Never negative: a window narrower than its chrome leaves the
        // title nothing (it ellipsizes to nothing).
        assert_eq!(caption_title_width(100., 80., 32., 38.), 0.);
    }
}
