//! The sites dialog's staging model and geometry, pure (one list, no GPUI).
//!
//! The panel is one list of every `siteMeta` site: each row is a drag handle,
//! an enable checkbox, the site name and the site type at the row end. The
//! panel is staging only — 保存 writes the enabled keys in panel order to
//! `sites_enabled_order`, 恢复默认 restages the default and nothing else, and
//! closing the dialog drops the staging (the reducer holds the rows in
//! `SitesState` and never writes them except on 保存).
//!
//! Drag-to-reorder keeps Argus's order-list interaction (process-columns
//! dialog `columns/dialog.rs`: `on_drag` on the grip, the row following the
//! pointer as a raised copy, `order_step` trading places with one neighbour
//! at a time; `reorder.rs::stepped` is the stack variant). The step and the
//! raised place are [`drag_step`] and [`raised_top`]; the renderer
//! (`src-gpui/src/frontend/pages/dialogs/sites.rs`) turns them into
//! elements. Everything testable lives here because UI modules carry no
//! `#[test]` (repo rule).

use bangumi_core::data::DataSet;
use std::collections::HashSet;

/// A site row's horizontal padding (the row's `px(10)`).
pub const ROW_PAD_X: f32 = 10.;
/// The gap between two lanes of a row (handle · checkbox · name · type).
pub const ROW_GAP: f32 = 8.;
/// The drag-handle lane (the ⣿ grip's hit area, Argus `columns/dialog.rs`
/// `:664-674` places its `GripIcon` in the row margin the same way).
pub const HANDLE_W: f32 = 26.;
/// The checkbox lane (the component indicator, `widgets/forms.rs`).
pub const CHECK_W: f32 = 20.;
/// Reserve space for the type label even when the site name truncates.
pub const KIND_W: f32 = 52.;
/// The list box's padding inside its 1 px border (`px(8)`).
pub const LIST_PAD: f32 = 8.;
/// The scroll-bar gutter the list reserves at its right edge
/// (`widgets/scrollbar.rs::SIZE`), clear of the rows.
pub const SCROLL_GUTTER: f32 = 10.;
/// Room kept from the window's edges when the dialog is clamped to it
/// (Argus `menus.rs:16` keeps a margin for popups the same way).
pub const MARGIN: f32 = 24.;
/// The narrowest dialog: the floor the single list keeps when the window
/// gives it no more.
pub const MIN_DIALOG: f32 = 260.;
/// The widest dialog: the single list stops growing here.
pub const MAX_DIALOG: f32 = 520.;
/// The list box's height (rows past it scroll).
pub const LIST_H: f32 = 320.;
/// A footer button's narrowest width (Argus `dialogs/frame.rs:861-887`).
pub const BUTTON_MIN_W: f32 = 96.;
/// The floor a narrow dialog gives its footer buttons instead, so the
/// three (restore · save · cancel) never spill past the footer strip.
pub const BUTTON_MIN_W_NARROW: f32 = 64.;
/// Below this dialog width the footer buttons take the narrow floor.
pub const FOOTER_FIT: f32 = 380.;

/// One site row of the panel: the staging entry behind the row's checkbox
/// and its place in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteRow {
    /// The `siteMeta` key (`bilibili`, `dmhy`, …).
    pub key: String,
    /// The site's display name (`siteMeta.title`).
    pub title: String,
    /// `siteMeta.type` as the dataset spells it (`onair`, `info`,
    /// `resource`; empty where the dataset predates the field).
    pub kind: String,
    /// The row's checkbox: enabled in the saved order when true.
    pub checked: bool,
}

/// The keys of `data`'s `siteMeta` in the dataset's own order (the
/// `site_order` first-occurrence rule of `DataSet`'s deserializer, falling
/// back to the map's key order where the order was never recorded — the
/// same key-order rule `DataSet::onair_site_keys` filters).
fn dataset_keys(data: &DataSet) -> Vec<String> {
    if data.site_order.is_empty() {
        return data.site_meta.keys().cloned().collect();
    }
    let mut seen = HashSet::new();
    data.site_order
        .iter()
        .filter(|key| data.site_meta.contains_key(*key) && seen.insert((*key).clone()))
        .cloned()
        .collect()
}

/// Place enabled sites first in the user's order. Follow with unchecked sites in dataset
/// order, ignoring repeated and unknown keys. An empty order selects all on-air sites.
pub fn panel_rows(data: &DataSet, enabled_order: &[String]) -> Vec<SiteRow> {
    let default;
    let order: &[String] = if enabled_order.is_empty() {
        default = data.onair_site_keys();
        &default
    } else {
        enabled_order
    };
    let mut rows = Vec::with_capacity(data.site_meta.len());
    let mut placed = HashSet::new();
    for key in order {
        if !placed.insert(key.clone()) {
            continue;
        }
        if let Some(meta) = data.site_meta.get(key) {
            rows.push(SiteRow {
                key: key.clone(),
                title: meta.title.clone(),
                kind: meta.kind.clone(),
                checked: true,
            });
        }
    }
    for key in dataset_keys(data) {
        if !placed.insert(key.clone()) {
            continue;
        }
        if let Some(meta) = data.site_meta.get(&key) {
            rows.push(SiteRow {
                key,
                title: meta.title.clone(),
                kind: meta.kind.clone(),
                checked: false,
            });
        }
    }
    rows
}

/// The default staging (恢复默认): every `onair` site enabled, dataset
/// order. Saving it writes exactly `DataSet::onair_site_keys`.
pub fn default_rows(data: &DataSet) -> Vec<SiteRow> {
    panel_rows(data, &[])
}

/// What 保存 writes to `sites_enabled_order`: the enabled keys in panel
/// order. Unchecked rows are not persisted — the next open places them
/// after the enabled ones in dataset order again ([`panel_rows`]).
pub fn save_order(rows: &[SiteRow]) -> Vec<String> {
    rows.iter()
        .filter(|row| row.checked)
        .map(|row| row.key.clone())
        .collect()
}

/// The locale key of a site kind's type label, shown at the row end
/// (`siteMeta.type`: `onair` sites stream the work — 视频; `resource` sites
/// search for it — 资源; `info` sites reference it — 信息).
pub fn kind_label_key(kind: &str) -> &'static str {
    match kind {
        "onair" => "dialogs.sites.kindVideo",
        "resource" => "dialogs.sites.kindResource",
        "info" => "dialogs.sites.kindInfo",
        _ => "dialogs.sites.kindOther",
    }
}

/// The dialog width that fits a `window_w`-wide window: the single list
/// grows to [`MAX_DIALOG`] and shrinks with the window, never wider than
/// the window less [`MARGIN`] a side.
pub fn dialog_width(window_w: f32) -> f32 {
    (window_w - 2. * MARGIN).clamp(MIN_DIALOG, MAX_DIALOG)
}

/// The footer buttons' minimum width at `dialog_w`: the Argus 96 px floor
/// where the dialog is wide enough for it, the narrow floor below (窄窗).
pub fn button_min_w(dialog_w: f32) -> f32 {
    if dialog_w < FOOTER_FIT {
        BUTTON_MIN_W_NARROW
    } else {
        BUTTON_MIN_W
    }
}

/// One step for the row now at `index` once the dragged row's middle has
/// reached `middle` (the same coordinate space as `middles`): `index + 1`
/// once it passed the next row's middle, `index - 1` once it passed the
/// previous one's, `None` while it stays between them (Argus
/// `columns/dialog.rs::order_step`, one neighbour at a time as in
/// `reorder.rs::stepped`). `middles` are the rows' slot middles in layout
/// order — the slots a drag shuffles the rows through — so one step per
/// neighbour keeps a fast drag from swinging past its place. The UI loops
/// this over `Action::SitesMove(index, step)` until the row rests.
pub fn drag_step(middles: &[f32], index: usize, middle: f32) -> Option<usize> {
    if index >= middles.len() {
        return None;
    }
    if middles.get(index + 1).is_some_and(|&next| middle > next) {
        return Some(index + 1);
    }
    if index > 0 && middle < middles[index - 1] {
        return Some(index - 1);
    }
    None
}

/// Where the raised (dragged) row is drawn over the list: its top under the
/// pointer, clamped to the viewport so the row never leaves its list (Argus
/// `columns/dialog.rs::column_order`, `top.clamp(0., …)`).
pub fn raised_top(top: f32, viewport_h: f32, row_h: f32) -> f32 {
    top.clamp(0., (viewport_h - row_h).max(0.))
}

#[cfg(test)]
mod tests {
    use super::{
        CHECK_W, HANDLE_W, KIND_W, MIN_DIALOG, SiteRow, button_min_w, default_rows, dialog_width,
        drag_step, kind_label_key, panel_rows, raised_top, save_order,
    };
    use bangumi_core::data::{DataSet, SiteMeta};
    use std::collections::BTreeMap;

    fn site(title: &str, kind: &str) -> SiteMeta {
        SiteMeta {
            title: title.into(),
            kind: kind.into(),
            ..SiteMeta::default()
        }
    }

    /// Dataset order: acfun(onair), dmhy(resource), bilibili(onair),
    /// bangumi(info). `site_meta` alone would sort them away.
    fn data() -> DataSet {
        let mut site_meta = BTreeMap::new();
        site_meta.insert("acfun".to_string(), site("AcFun", "onair"));
        site_meta.insert("dmhy".to_string(), site("dmhy", "resource"));
        site_meta.insert("bilibili".to_string(), site("哔哩哔哩", "onair"));
        site_meta.insert("bangumi".to_string(), site("Bangumi", "info"));
        DataSet {
            site_meta,
            items: Vec::new(),
            site_order: vec![
                "acfun".into(),
                "dmhy".into(),
                "bilibili".into(),
                "bangumi".into(),
            ],
        }
    }

    fn keys(rows: &[SiteRow]) -> Vec<&str> {
        rows.iter().map(|row| row.key.as_str()).collect()
    }

    #[test]
    fn the_default_staging_enables_every_onair_site_in_dataset_order() {
        let rows = default_rows(&data());
        // Enabled rows first in the default (onair) order, the rest in
        // dataset order, unchecked.
        assert_eq!(keys(&rows), ["acfun", "bilibili", "dmhy", "bangumi"]);
        assert_eq!(
            rows.iter().map(|row| row.checked).collect::<Vec<_>>(),
            [true, true, false, false]
        );
        // Saving the initial selection preserves dataset order.
        assert_eq!(save_order(&rows), ["acfun", "bilibili"]);
    }

    #[test]
    fn a_saved_order_places_its_enabled_rows_first_and_the_rest_after_in_dataset_order() {
        let rows = panel_rows(&data(), &["bilibili".into(), "dmhy".into()]);
        assert_eq!(keys(&rows), ["bilibili", "dmhy", "acfun", "bangumi"]);
        assert_eq!(
            rows.iter().map(|row| row.checked).collect::<Vec<_>>(),
            [true, true, false, false]
        );
    }

    #[test]
    fn stale_and_repeated_keys_are_dropped() {
        let rows = panel_rows(&data(), &["gone".into(), "dmhy".into(), "dmhy".into()]);
        assert_eq!(keys(&rows), ["dmhy", "acfun", "bilibili", "bangumi"]);
    }

    #[test]
    fn saving_round_trips_the_enabled_order_and_unchecked_rows_resort() {
        let mut staged = panel_rows(&data(), &["dmhy".into(), "acfun".into()]);
        // The user drags `acfun` below `dmhy`'s neighbour: the enabled order
        // alone is what 保存 keeps.
        staged.swap(0, 1);
        let saved = save_order(&staged);
        assert_eq!(saved, ["acfun", "dmhy"]);
        // The next open keeps that order and puts the unchecked rows back
        // after it in dataset order (their drag places are not persisted).
        let reopened = panel_rows(&data(), &saved);
        assert_eq!(keys(&reopened), ["acfun", "dmhy", "bilibili", "bangumi"]);
    }

    #[test]
    fn an_empty_saved_order_is_the_default_again() {
        // An empty saved order requests the default selection.
        let rows = panel_rows(&data(), &[]);
        assert_eq!(rows, default_rows(&data()));
    }

    #[test]
    fn a_kind_maps_to_its_type_label_key() {
        assert_eq!(kind_label_key("onair"), "dialogs.sites.kindVideo");
        assert_eq!(kind_label_key("resource"), "dialogs.sites.kindResource");
        assert_eq!(kind_label_key("info"), "dialogs.sites.kindInfo");
        assert_eq!(kind_label_key(""), "dialogs.sites.kindOther");
    }

    #[test]
    fn the_dialog_fits_the_window() {
        assert_eq!(dialog_width(1060.), 520.);
        assert_eq!(dialog_width(320.), 320. - 2. * super::MARGIN);
        assert_eq!(dialog_width(200.), MIN_DIALOG);
    }

    #[test]
    fn narrow_dialogs_give_the_footer_buttons_a_smaller_floor() {
        assert_eq!(button_min_w(520.), super::BUTTON_MIN_W);
        assert_eq!(button_min_w(super::FOOTER_FIT), super::BUTTON_MIN_W);
        assert_eq!(button_min_w(dialog_width(320.)), super::BUTTON_MIN_W_NARROW);
        // The three buttons (a label-width restore plus two floored ones)
        // fit the footer strip even at the narrowest dialog.
        let footer_inner = MIN_DIALOG + 40. - 48.;
        assert!(
            78. + 2. * super::BUTTON_MIN_W_NARROW + 16. <= footer_inner,
            "the footer buttons must fit a {footer_inner} px strip"
        );
    }

    #[test]
    fn the_floor_width_leaves_the_name_lane_room_after_the_fixed_lanes() {
        // Handle, checkbox, type label, their gaps and the row padding all
        // fit inside the narrowest dialog, with room for the name to take
        // what is left and ellipsize (the renderer lays the name lane out
        // flexibly: `flex_1` + `min_w_0` + ellipsis).
        let lanes = HANDLE_W + CHECK_W + KIND_W + 3. * super::ROW_GAP + 2. * super::ROW_PAD_X;
        assert!(
            MIN_DIALOG > lanes,
            "MIN_DIALOG {MIN_DIALOG} must exceed the row lanes {lanes}"
        );
    }

    #[test]
    fn a_dragged_row_steps_past_a_neighbour_whose_middle_it_passed() {
        let slots = [100., 132., 164., 196.];
        // Between the neighbours: nothing moves.
        assert_eq!(drag_step(&slots, 1, 132.), None);
        assert_eq!(drag_step(&slots, 1, 150.), None);
        // Past the next one's middle: one step down (and again, one at a
        // time — the caller loops).
        assert_eq!(drag_step(&slots, 1, 165.), Some(2));
        assert_eq!(drag_step(&slots, 2, 197.), Some(3));
        // Past the previous one's middle: one step up.
        assert_eq!(drag_step(&slots, 2, 115.), Some(1));
        // The ends only have one way to go.
        assert_eq!(drag_step(&slots, 0, 50.), None);
        assert_eq!(drag_step(&slots, 3, 250.), None);
        assert_eq!(drag_step(&slots, 0, 140.), Some(1));
        // An index past the slots is refused.
        assert_eq!(drag_step(&slots, 4, 120.), None);
    }

    #[test]
    fn the_raised_row_stays_inside_the_viewport() {
        assert_eq!(raised_top(-20., 300., 32.), 0.);
        assert_eq!(raised_top(100., 300., 32.), 100.);
        assert_eq!(raised_top(400., 300., 32.), 268.);
        // A viewport shorter than its row cannot go negative.
        assert_eq!(raised_top(5., 20., 32.), 0.);
    }
}
