//! Popup-menu geometry, measurement and keyboard movement, pure (Argus
//! `src-gpui/src/frontend/menus.rs`: geometry `:5-29`, entry rules `:163-214`,
//! measurement `:343-368`, placement `:375-470`, keys `:1023-1084`).
//!
//! The renderer (`src-gpui/src/widgets/menus.rs`) turns these numbers into
//! elements; everything testable lives here because UI modules carry no
//! `#[test]` (repo rule).

use std::time::Duration;

/// One menu row's height (Argus `menus.rs:5`).
pub const ROW: f32 = 30.;
/// Gap between icon, label and hint (`menus.rs:6`).
pub const GAP: f32 = 10.;
/// The leading icon's size (`menus.rs:7`).
pub const ICON: f32 = 16.;
/// The submenu arrow, `ChevronRight size 12` (`menus.rs:9`).
pub const CHEVRON: f32 = 12.;
/// Menu padding inside its 1 px border (`menus.rs:11`).
pub const INSET: f32 = 4.;
/// Short menus use a 120 px floor instead of the 220 px in Argus `menus.rs:12`.
/// The measured title and rows can widen the panel.
pub const MIN_WIDTH: f32 = 120.;
/// Separator height: a 1 px line with 4 px above and below (`menus.rs:14`).
pub const SEPARATOR: f32 = 9.;
/// Room kept from the window's edges (`menus.rs:16`).
pub const MARGIN: f32 = 8.;
/// A row's horizontal padding (`menus.rs:1292-1329`, `px(10)`).
pub const ITEM_PAD_X: f32 = 10.;
/// The 1 px stroke of the shared flyout face (`flyout_face`,
/// `widgets/edges.rs`): a row's text sits inside it, so a width derived
/// from row widths must count it.
pub const FACE_BORDER: f32 = 1.;
/// How long after a press on a menu's control closed the menu, the click it
/// makes still leaves the menu closed (`menus.rs:19-21`).
pub const SHUT_CLICK: Duration = Duration::from_secs(1);
/// Hover time before a submenu opens or another item closes it
/// (`menus.rs:22-23`).
pub const SUBMENU_DELAY: Duration = Duration::from_millis(250);
/// `flyout-in`: a menu that closes goes at once (`menus.rs:24`).
pub const ENTER_MS: f32 = 167.;
/// The scale `flyout-in` starts from (`menus.rs:25-28`).
pub const ENTER_SCALE: f32 = 0.96;

/// Where the keyboard focus sits in an open menu. The first item takes it
/// when the menu opens, and the highlight shows once a key moves it (Argus
/// `menus.rs:31-39`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MenuFocus {
    #[default]
    None,
    Top(usize),
    /// The open submenu's own list.
    Tab,
    Sub(usize),
}

/// The keyboard-relevant shape of one entry (a menu row or submenu row).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Entry {
    pub separator: bool,
    pub disabled: bool,
    pub has_children: bool,
}

/// Items that take the keyboard and clicks (Argus `menus.rs:163-169`).
pub fn enabled(entries: &[Entry]) -> Vec<usize> {
    entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.separator && !entry.disabled)
        .map(|(index, _)| index)
        .collect()
}

/// Separators only between items, one at a time (Argus `menus.rs:172-185`);
/// which rows of one level survive. Children are tidied level by level.
pub fn tidy_keep(is_separator: &[bool]) -> Vec<bool> {
    let mut out = Vec::with_capacity(is_separator.len());
    for separator in is_separator {
        // An empty list reads as "last was a separator": a leading one drops.
        let last = out.last().copied().unwrap_or(true);
        out.push(*separator && !last);
    }
    while out.last().is_some_and(|last| *last) {
        out.pop();
    }
    (0..is_separator.len())
        .map(|index| out.get(index).copied().unwrap_or(false) || !is_separator[index])
        .collect()
}

/// The focus moved by ↑/↓ over the enabled entries, wrapping (Argus
/// `menus.rs:1051-1084`). `current` is `None` before anything takes focus.
pub fn move_focus(entries: &[Entry], current: Option<usize>, forward: bool) -> Option<usize> {
    let list = enabled(entries);
    if list.is_empty() {
        return None;
    }
    let len = list.len() as isize;
    let at = current
        .and_then(|current| list.iter().position(|index| *index == current))
        .map_or(-1, |at| at as isize);
    let next = if forward {
        (at + 1).rem_euclid(len)
    } else {
        (at - 1 + len).rem_euclid(len)
    } as usize;
    Some(list[next])
}

/// What a key does in the menu (Argus `menus.rs:1023-1084`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// An unhandled key.
    Ignore,
    /// Move within the current level to this entry.
    Move(usize),
    /// Fire the focused entry (Enter/Space); its submenu opens instead when
    /// it has one (`menu_activate`).
    Activate,
    /// Right on an owner: open its submenu.
    Open,
    /// Back out of the open submenu, focusing its owner.
    Back,
    /// Close the whole menu.
    Close,
}

/// One key press's step. `key` is the gpui key name (`"up"`, `"enter"`, …)
/// already flipped by [`submenu_key`] where that applies; `in_sub` is the
/// keyboard sitting in the open submenu, `has_children` whether the focused
/// entry owns a submenu.
pub fn key_step(key: &str, in_sub: bool, has_children: bool) -> Step {
    match key {
        "escape" if in_sub => Step::Back,
        "escape" => Step::Close,
        "left" if in_sub => Step::Back,
        "right" if has_children => Step::Open,
        "right" => Step::Ignore,
        "enter" | "space" => Step::Activate,
        "down" | "up" | "home" | "end" => Step::Ignore, // needs the level; see `level_step`
        _ => Step::Ignore,
    }
}

/// The ↑/↓/Home/End movement inside one level (Argus `menus.rs:1051-1084`).
pub fn level_step(key: &str, entries: &[Entry], current: Option<usize>) -> Option<usize> {
    match key {
        "down" => move_focus(entries, current, true),
        "up" => move_focus(entries, current, false),
        "home" => enabled(entries).first().copied(),
        "end" => enabled(entries).last().copied(),
        _ => None,
    }
}

/// `key` inside a submenu placed `on_left` of its owner or not, named the way
/// a submenu on the right reads them: "right" goes in, "left" goes back (Argus
/// `menus.rs:431-438`).
pub fn submenu_key(key: &str, on_left: bool) -> &str {
    match key {
        "left" if on_left => "right",
        "right" if on_left => "left",
        other => other,
    }
}

/// One row's measured parts; the text widths come from the UI's text system
/// (Argus `menus.rs:343-368`).
#[derive(Clone, Copy, Default)]
pub struct Row {
    pub separator: bool,
    /// 0.0 stands for "no label" only on separators.
    pub label_w: f32,
    pub hint_w: Option<f32>,
    pub detail_w: Option<f32>,
    pub has_children: bool,
    /// Reserve a leading column if any row has an icon or a check mark.
    pub glyph: bool,
}

/// A menu's border box and where each entry starts in it.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuMetrics {
    pub width: f32,
    pub height: f32,
    /// The y of each row's top, from the panel's top (Argus `menus.rs:245-249`).
    pub tops: Vec<f32>,
    /// Whether the rows keep the 16 px icon column (Argus always does; when
    /// no entry shows a glyph the column collapses).
    pub icon_column: bool,
}

/// The menu's size: as wide as its widest row (no narrower than
/// [`MIN_WIDTH`]), 30 px per item and 9 px per separator (Argus
/// `menus.rs:338-368`, whose floor is the 220 px of the note above).
/// `title_w` is the measured width of the menu's own title line where it
/// has one (Bangumi's addition over Argus's titleless menus): the title
/// sets the width like a row does, at its own small type and padding.
pub fn measure(rows: &[Row], title_w: Option<f32>) -> MenuMetrics {
    // The icon column appears only when some entry shows a glyph; an
    // all-text menu reserves no blank column. A menu that
    // does show glyphs keeps the column on every row so the labels align.
    let icon_column = rows.iter().any(|row| row.glyph);
    let lead = if icon_column { ICON + GAP } else { 0. };
    let mut widest = MIN_WIDTH;
    let mut y = 1. + INSET;
    if let Some(title_w) = title_w {
        widest = widest.max(ITEM_PAD_X + title_w + ITEM_PAD_X + 2. * (INSET + 1.));
    }
    let mut tops = Vec::with_capacity(rows.len());
    for row in rows {
        tops.push(y);
        if row.separator {
            y += SEPARATOR;
            continue;
        }
        let mut line = GAP + lead + row.label_w + GAP;
        if let Some(hint) = row.hint_w {
            line += GAP + hint;
        }
        if let Some(detail) = row.detail_w {
            line += GAP + detail;
        }
        if row.has_children {
            line += GAP + CHEVRON;
        }
        widest = widest.max(line + 2. * (INSET + 1.));
        y += ROW;
    }
    MenuMetrics {
        width: widest,
        height: y + INSET + 1.,
        tops,
        icon_column,
    }
}

/// A flyout's width (the search box's suggestions): the
/// widest row plus the item inset on both sides and the shared face's 1 px
/// border (`flyout_face`) — everything the row's text sits inside, so a
/// name that fits its measurement is never ellipsized by the panel's own
/// chrome — capped at `cap`, and never wider than `available` — the width
/// the anchor (the input) has, so the drop-down cannot overrun the view in
/// a narrow window.
pub fn flyout_width(row_widths: &[f32], cap: f32, available: f32) -> f32 {
    let widest = row_widths.iter().copied().fold(0., f32::max);
    (widest + 2. * ITEM_PAD_X + 2. * FACE_BORDER)
        .min(cap)
        .min(available)
        .max(0.)
}

/// The menu at the pointer, opening toward the free side as Windows menus do
/// (Argus `menus.rs:386-410`); returns its top-left corner.
pub fn menu_origin(
    at: (f32, f32),
    menu: (f32, f32),
    viewport: (f32, f32),
    right_to_left: bool,
) -> (f32, f32) {
    let margin = MARGIN;
    let fits_right = at.0 + menu.0 <= viewport.0 - margin;
    let fits_left = at.0 - menu.0 >= margin;
    let x = if !fits_right || (right_to_left && fits_left) {
        (at.0 - menu.0).max(margin)
    } else {
        at.0
    };
    let y = if at.1 + menu.1 > viewport.1 - margin {
        (at.1 - menu.1).max(margin)
    } else {
        at.1
    };
    (x.max(0.), y.max(0.))
}

/// A submenu beside its owner, toward the free side, its first item level
/// with the owner (Argus `menus.rs:417-470`): the origin and which side it
/// landed on (which way its arrow keys read).
pub fn submenu_origin(
    menu: (f32, f32),
    menu_size: (f32, f32),
    owner_top: f32,
    sub: (f32, f32),
    viewport: (f32, f32),
    right_to_left: bool,
) -> ((f32, f32), bool) {
    let margin = MARGIN;
    let left = menu.0 + 1. + INSET;
    let right = menu.0 + menu_size.0 - (1. + INSET);
    let top = menu.1 + owner_top;
    let fits_right = right + sub.0 <= viewport.0 - margin;
    let fits_left = left - sub.0 + 4. >= margin;
    // When neither side fits, cover as little of the parent as possible.
    let on_left = match (fits_left, fits_right) {
        (false, false) => left > viewport.0 - right,
        (true, true) => right_to_left,
        (left_only, _) => left_only,
    };
    let x = if on_left {
        (left - sub.0 + 4.).max(margin)
    } else {
        right - 4.
    };
    let y = (top - 5.).min(viewport.1 - margin - sub.1).max(margin);
    ((x, y), on_left)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: [Entry; 4] = [
        Entry {
            separator: false,
            disabled: false,
            has_children: false,
        },
        Entry {
            separator: true,
            disabled: false,
            has_children: false,
        },
        Entry {
            separator: false,
            disabled: true,
            has_children: true,
        },
        Entry {
            separator: false,
            disabled: false,
            has_children: true,
        },
    ];

    #[test]
    fn enabled_skips_separators_and_disabled() {
        assert_eq!(enabled(&ROWS), vec![0, 3]);
    }

    #[test]
    fn focus_wraps_over_the_enabled_entries() {
        assert_eq!(move_focus(&ROWS, None, true), Some(0));
        assert_eq!(move_focus(&ROWS, Some(0), true), Some(3));
        assert_eq!(move_focus(&ROWS, Some(3), true), Some(0));
        assert_eq!(move_focus(&ROWS, Some(3), false), Some(0));
        assert_eq!(move_focus(&ROWS, Some(0), false), Some(3));
    }

    #[test]
    fn movement_without_enabled_entries_is_silent() {
        let none = [Entry {
            separator: true,
            disabled: true,
            has_children: false,
        }];
        assert_eq!(move_focus(&none, None, true), None);
    }

    #[test]
    fn home_and_end_land_on_the_edges() {
        assert_eq!(level_step("home", &ROWS, None), Some(0));
        assert_eq!(level_step("end", &ROWS, None), Some(3));
        assert_eq!(level_step("down", &ROWS, Some(0)), Some(3));
    }

    #[test]
    fn submenu_keys_follow_the_side_it_opened_on() {
        // A submenu on the right reads "right" as in, "left" as back.
        assert_eq!(submenu_key("right", false), "right");
        assert_eq!(submenu_key("left", false), "left");
        // On the left the meanings swap.
        assert_eq!(submenu_key("right", true), "left");
        assert_eq!(submenu_key("left", true), "right");
        assert_eq!(submenu_key("up", true), "up");
    }

    #[test]
    fn keys_step_between_the_levels() {
        assert_eq!(key_step("escape", false, false), Step::Close);
        assert_eq!(key_step("escape", true, true), Step::Back);
        assert_eq!(key_step("left", true, true), Step::Back);
        assert_eq!(key_step("left", false, true), Step::Ignore);
        assert_eq!(key_step("right", false, true), Step::Open);
        assert_eq!(key_step("right", false, false), Step::Ignore);
        assert_eq!(key_step("enter", false, false), Step::Activate);
        assert_eq!(key_step("space", true, true), Step::Activate);
        assert_eq!(key_step("a", false, false), Step::Ignore);
    }

    #[test]
    fn tidy_keeps_separators_only_between_items() {
        // leading, doubled and trailing separators collapse.
        let kept = tidy_keep(&[true, false, true, true, false, true]);
        assert_eq!(kept, vec![false, true, true, false, true, false]);
        // A lone item stays; the separator before it does not.
        assert_eq!(tidy_keep(&[true, false]), vec![false, true]);
    }

    #[test]
    fn measure_floors_at_the_minimum_width() {
        let rows = [Row {
            separator: false,
            label_w: 10.,
            hint_w: None,
            detail_w: None,
            has_children: false,
            glyph: false,
        }];
        let metrics = measure(&rows, None);
        assert_eq!(metrics.width, MIN_WIDTH);
        // One row: the 1 px border + inset above, the row, inset + border below.
        assert_eq!(metrics.height, 1. + INSET + ROW + INSET + 1.);
        assert_eq!(metrics.tops, vec![1. + INSET]);
    }

    #[test]
    fn measure_grows_with_content_and_title() {
        // Short rows: the compact floor (widths hug content).
        let short = [Row {
            label_w: 26.,
            ..Default::default()
        }];
        assert_eq!(measure(&short, None).width, MIN_WIDTH);
        // A wide row grows the panel past the floor.
        let wide = [Row {
            label_w: 300.,
            ..Default::default()
        }];
        assert_eq!(
            measure(&wide, None).width,
            GAP + 300. + GAP + 2. * (INSET + 1.)
        );
        // A long title widens it at the title line's own padding.
        assert_eq!(
            measure(&short, Some(300.)).width,
            ITEM_PAD_X + 300. + ITEM_PAD_X + 2. * (INSET + 1.)
        );
        // A short title leaves the rows' width standing.
        assert_eq!(measure(&wide, Some(20.)).width, measure(&wide, None).width);
    }

    #[test]
    fn measure_adds_hint_detail_and_chevron_columns() {
        let plain = Row {
            separator: false,
            label_w: 100.,
            hint_w: None,
            detail_w: None,
            has_children: false,
            glyph: false,
        };
        let full = Row {
            hint_w: Some(20.),
            detail_w: Some(30.),
            has_children: true,
            ..plain
        };
        let width = |rows: &[Row]| measure(rows, None).width;
        // GAP+label+GAP + (GAP+hint) + (GAP+detail) + (GAP+CHEVRON),
        // plus 2 * (INSET + 1).
        assert_eq!(
            width(&[full]),
            GAP + 100. + GAP + GAP + 20. + GAP + 30. + GAP + CHEVRON + 2. * (INSET + 1.)
        );
        assert!(width(&[plain]) < width(&[full]));
    }

    #[test]
    fn the_icon_column_only_appears_with_glyphs() {
        // An all-text menu reserves no icon column: the row
        // loses exactly ICON + GAP against the glyph-bearing layout.
        let text = Row {
            label_w: 100.,
            ..Default::default()
        };
        let glyph = Row {
            glyph: true,
            ..text
        };
        let text_only = measure(&[text], None);
        let with_glyph = measure(&[glyph], None);
        assert!(!text_only.icon_column);
        assert!(with_glyph.icon_column);
        assert_eq!(with_glyph.width - text_only.width, ICON + GAP);
        // One glyph is enough: the column serves every row so the labels
        // line up, and the mixed menu is as wide as the glyph one.
        let mixed = measure(&[text, glyph, text], None);
        assert!(mixed.icon_column);
        assert_eq!(mixed.width, with_glyph.width);
    }

    #[test]
    fn flyout_width_hugs_the_rows_and_clamps() {
        // Widest row plus its two insets and the 1 px face border both
        // sides — a name at its measured width fits the face untruncated.
        assert_eq!(
            flyout_width(&[50., 80.], 320., 500.),
            80. + 2. * ITEM_PAD_X + 2. * FACE_BORDER
        );
        // The cap holds in a wide window; the anchor's width holds in a
        // narrow one (the drop-down overran the view).
        assert_eq!(flyout_width(&[500.], 320., 500.), 320.);
        assert_eq!(flyout_width(&[500.], 320., 200.), 200.);
        assert_eq!(flyout_width(&[500.], 320., -10.), 0.);
        assert_eq!(
            flyout_width(&[], 320., 500.),
            2. * ITEM_PAD_X + 2. * FACE_BORDER
        );
    }

    #[test]
    fn separators_take_their_own_row() {
        let rows = [
            Row {
                separator: true,
                ..Default::default()
            },
            Row {
                label_w: 10.,
                ..Default::default()
            },
        ];
        let metrics = measure(&rows, None);
        assert_eq!(metrics.tops, vec![1. + INSET, 1. + INSET + SEPARATOR]);
    }

    #[test]
    fn menu_opens_toward_the_free_side() {
        // Room on both sides: to the right of the pointer.
        let (x, y) = menu_origin((100., 100.), (220., 100.), (1000., 800.), false);
        assert_eq!((x, y), (100., 100.));
        // No room on the right: it opens left of the pointer.
        let (x, _) = menu_origin((850., 100.), (220., 100.), (1000., 800.), false);
        assert_eq!(x, 850. - 220.);
        // No room below: above the pointer.
        let (_, y) = menu_origin((100., 750.), (220., 100.), (1000., 800.), false);
        assert_eq!(y, 750. - 100.);
    }

    #[test]
    fn submenu_fills_the_free_side_level_with_its_owner() {
        // Parent menu at (100, 100), 220 wide; owner row 30 px down.
        let ((x, y), on_left) = submenu_origin(
            (100., 100.),
            (220., 300.),
            30.,
            (220., 200.),
            (1000., 800.),
            false,
        );
        assert!(!on_left);
        assert_eq!(x, 100. + 220. - (1. + INSET) - 4.);
        assert_eq!(y, 100. + 30. - 5.);
        // Not enough room on the right: the submenu lands on the left.
        let ((x, _), on_left) = submenu_origin(
            (700., 100.),
            (220., 300.),
            30.,
            (220., 200.),
            (1000., 800.),
            false,
        );
        assert!(on_left);
        assert_eq!(x, 700. + 1. + INSET - 220. + 4.);
        // A right-to-left interface prefers the left when both sides fit.
        let ((_, _), on_left) = submenu_origin(
            (400., 100.),
            (220., 300.),
            30.,
            (220., 200.),
            (1000., 800.),
            true,
        );
        assert!(on_left);
    }

    #[test]
    fn submenu_stays_inside_the_window() {
        // Owner near the bottom: the submenu rises to stay on screen.
        let ((_, y), _) = submenu_origin(
            (100., 600.),
            (220., 190.),
            30.,
            (220., 300.),
            (1000., 800.),
            false,
        );
        assert_eq!(y, 800. - MARGIN - 300.);
    }

    #[test]
    fn button_menu_hangs_from_the_trigger_corner() {
        // "More" is anchored at its button's bottom-right corner (Argus
        // `open_anchored` `Side::Below`): the menu spreads right and down
        // from there — never over the button.
        let at = (400., 40. + 4.);
        let (x, y) = menu_origin(at, (220., 160.), (1000., 800.), false);
        assert_eq!((x, y), (400., 44.));
        // A button near the right edge: the menu turns left of the corner and
        // stays under the button (it would not fit to the right).
        let at = (900., 44.);
        let (x, y) = menu_origin(at, (220., 160.), (1000., 800.), false);
        assert_eq!((x, y), (900. - 220., 44.));
    }
}
