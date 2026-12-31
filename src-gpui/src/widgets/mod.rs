//! Shared widgets, ported 1:1 from Argus's control library
//! (`src-gpui/src/frontend/widgets.rs` and its neighbours). Source priority
//! (repo rule): an Argus construct is replicated first — `button_face`,
//! `text_field`, `toggle`, the drop-down list, menus, tooltips and the
//! scroll bar are drawn here with Argus's metrics — then the gpui-kit
//! component (`Checkbox`, `Rating`, `Spinner`, the input engine), and only
//! then a hand-rolled element, whose module documents why and what would
//! replace it.

use crate::actions::Action;
use crate::frontend::View;
use crate::state::{App, NotifyType};
use crate::theme::{self, Palette};
use bangumi_core::models::EpStatusType;
use bangumi_view_logic::watch::{EpisodeForSort, trim_sort};
use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::rating::Rating;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
mod buttons;
mod clip;
mod copy;
mod edges;
mod flip;
mod forms;
pub mod group_sticky;
mod icon_motion;
mod icons;
mod inputs;
mod lift;
mod loading;
mod menus;
mod modal;
mod pill;

thread_local! {
    /// Occurrence counters of action-derived element ids in the current
    /// render frame.
    static ID_OCCURRENCES: RefCell<HashMap<String, u32>> = RefCell::new(HashMap::new());
}

/// An element id derived from `base`, unique within the current render
/// frame. GPUI keys element state by id, so two mounts of the same action
/// (a repeated list row, the same button on a page and in a dialog) collide
/// and corrupt the element-state table. The first occurrence keeps `base`
/// and later ones get a `#n` suffix; renders are deterministic, so the same
/// mount point keeps the same id across frames.
pub fn unique_id(base: impl std::fmt::Display) -> String {
    ID_OCCURRENCES.with(|counts| {
        let mut counts = counts.borrow_mut();
        let key = base.to_string();
        let n = counts.entry(key.clone()).or_insert(0);
        *n += 1;
        if *n == 1 { key } else { format!("{key}#{n}") }
    })
}

/// Called at the start of every render frame so the occurrence numbers are
/// stable per mount point instead of growing forever.
pub fn begin_frame_ids() {
    ID_OCCURRENCES.with(|counts| counts.borrow_mut().clear());
    flip::tick_frame();
}

/// How much of the accent tints a selected row of a list on a page or in a
/// dialog (`selection_mark`); the component tables' `table_active` too.
/// Argus `frontend/widgets.rs`.
pub(crate) const SELECTED_TINT: f32 = 0.15;

/// The mark at the start of a selected row, option or current item: a 3 by
/// 16 px bar in `color` (the accent), centred on the row, as Fluent's list
/// selection indicator. The mark is what sets the selection apart, at over
/// 3:1 against the row and the surface in either theme; a tint or a raised
/// face alone stays near 1:1 on the light theme's near-white surfaces. The
/// row must be `relative`; callers may move the mark (`left`).
/// Argus `frontend/widgets.rs`.
pub(crate) fn selection_mark(color: Hsla) -> Div {
    div()
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .child(div().w(px(3.)).h(px(16.)).rounded(px(2.)).bg(color))
}

mod popovers;
mod rating_drag;
mod scrollbar;
mod segmented;
mod select;
pub mod spin;
mod surfaces;
mod toggle;
mod tooltip;
pub mod zoom_picker;

pub use buttons::*;
pub use clip::*;
pub use copy::*;
pub use edges::*;
pub use flip::*;
pub(crate) use flip::{flip_busy, flip_frame_soon};
pub use forms::*;
pub(crate) use icon_motion::{icon_motion_busy, icon_probe, moving_icon};
pub use icons::*;
pub use inputs::*;
pub use lift::*;
pub use loading::*;
pub use menus::*;
pub use modal::*;
pub use pill::*;
pub use popovers::*;
pub use rating_drag::*;
pub use scrollbar::*;
pub use segmented::*;
pub use select::*;
pub use spin::*;
pub use surfaces::*;
pub use toggle::*;
pub use tooltip::*;
