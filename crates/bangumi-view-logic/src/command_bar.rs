//! Determine when the episode command bar needs icon-only buttons. The host measures the
//! labels with the same typography used to draw them.

/// The bar's horizontal inset, either side (`command_bar.rs` `px(18)`).
const BAR_INSET_X: f32 = 18.;
/// The gap between the bar's children (`command_bar.rs` `gap(px(6))`).
const BAR_GAP: f32 = 6.;
/// The 1 px separator rule between 详情 and 分享 (`command_bar.rs`).
const SEPARATOR: f32 = 1.;
/// A labelled face: 12 px padding either side, the 16 px glyph and the
/// 6 px icon–label gap (`widgets/buttons.rs::button_face`).
const LABELLED_FACE: f32 = 2. * 12. + 16. + 6.;
/// The icon-only face is the button's 32 px square (`button_face` draws an
/// empty label as `h × h`).
const ICON_FACE: f32 = 32.;

/// The row's needed width with every label showing: the inset, one face per
/// command, the separator and the gaps (`n` commands + the separator are
/// `n + 1` children, hence `n` gaps).
pub fn labelled_need(labels_w: &[f32]) -> f32 {
    let faces: f32 = labels_w.iter().map(|w| LABELLED_FACE + w).sum();
    let gaps = labels_w.len() as f32 * BAR_GAP;
    2. * BAR_INSET_X + faces + SEPARATOR + gaps
}

/// The row's needed width with every label folded to its icon.
pub fn icon_need(commands: usize) -> f32 {
    let n = commands as f32;
    2. * BAR_INSET_X + ICON_FACE * n + SEPARATOR + BAR_GAP * n
}

/// Keep labels when the whole row fits. Allow the same subpixel slack as
/// [`crate::nav_layout::fit_level`].
pub fn labels_fit(labels_w: &[f32], room: f32) -> bool {
    labelled_need(labels_w) <= room + 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_labelled_row_is_the_inset_plus_faces_and_separator() {
        // 收藏 26 / 详情 26 / 分享 26 / 访问网页 52 at 13 px.
        assert_eq!(labelled_need(&[26., 26., 26., 52.]), 375.);
    }

    #[test]
    fn the_icon_row_is_the_square_faces() {
        assert_eq!(icon_need(4), 189.);
        // The icon row always fits the narrowest page column (256 px), so
        // the fold can never overflow the bar.
        assert!(icon_need(4) < crate::nav_layout::MIN_INTERACTIVE_PAGE_WIDTH);
    }

    #[test]
    fn labels_fold_while_the_bar_is_too_narrow() {
        let labels = [26., 26., 26., 52.];
        // The labelled row needs 375 px: wide rooms keep the labels …
        assert!(labels_fit(&labels, 420.));
        assert!(labels_fit(&labels, 375.));
        // … and narrow ones fold them away until the room returns.
        assert!(!labels_fit(&labels, 374.4));
        assert!(!labels_fit(&labels, 320.));
    }

    #[test]
    fn a_label_set_growing_with_the_status_name_still_folds() {
        // The 收藏 label names the collection status (想看/看过/在看/搁置/
        // 抛弃/收藏 — two characters each here); a longer one raises the
        // need and folds earlier, never later.
        assert!(labels_fit(&[26., 26., 26., 52.], 380.));
        assert!(!labels_fit(&[52., 26., 26., 52.], 380.));
    }
}
