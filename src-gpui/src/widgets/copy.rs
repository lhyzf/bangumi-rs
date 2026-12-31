//! Drag selection and context menus for static text.
//!
//! Why both: plain GPUI text holds no selection at all (`elements/text.rs`
//! paints highlights only), but gpui-base ships a window-scoped text
//! selection — `base::SelectableText` runs register with it, `base::Root`
//! mounts `TextSelectionLayer`, and `Root::on_action_copy` puts the
//! selection on the clipboard. Argus wraps its details values that way
//! (`pages/details.rs:1957 selectable()`) and gives table cells a
//! right-click copy menu beside it (`tables/display.rs::cell_copy`,
//! `menus.rs::open_row_menu`). This module is that pair: [`selectable`]
//! makes a text drag-selectable, [`copyable`] adds the named copy entries
//! for the texts whose whole value is worth one click.
//!
//! Scope: only the texts a page names attach these (titles and subject
//! info); cards keep their own right-click menus untouched.

use super::*;
use crate::actions::{Action, CopyMenu};
use crate::reduce::reduce;
use gpui_kit::base::SelectableText;

/// Argus `details.rs:1957 selectable()`: plain text that joins the window's
/// text selection — drag to select, Cmd+C / Ctrl+C to copy. The id must stay
/// stable: the selection state is keyed by it, and `SelectableText` panics in
/// layout without one (never derive it from content).
pub fn selectable(id: impl Into<gpui_kit::ElementId>, text: impl Into<SharedString>) -> AnyElement {
    SelectableText::new(id, text).into_any_element()
}

/// Whether a key press is the platform's copy chord — Cmd+C on macOS,
/// Ctrl+C on Windows and Linux (Ctrl+C did not copy the
/// selection). The window root matches the chord itself and copies what the
/// window selection holds: the framework's `Root::on_action_copy` binding
/// alone did not reach the selection. The chord's platform rules live in
/// `bangumi_view_logic::keys` where both are tested.
pub fn is_copy_keystroke(keystroke: &gpui_kit::Keystroke) -> bool {
    let modifiers = keystroke.modifiers;
    bangumi_view_logic::keys::is_copy_chord(
        keystroke.key.as_str(),
        bangumi_view_logic::keys::Modifiers {
            control: modifiers.control,
            alt: modifiers.alt,
            shift: modifiers.shift,
            platform: modifiers.platform,
        },
        cfg!(target_os = "macos"),
    )
}

/// Wraps `content` so a right press opens its copy menu at the pointer
/// (Argus `menus.rs::open_row_menu` opens at the press the same
/// way). The wrapper keeps its child's layout: one more box in the parent's
/// flow, no padding or sizing of its own. `id` must be unique in the frame —
/// these are page-local literals, one mount per page.
pub fn copyable(
    id: &'static str,
    menu: CopyMenu,
    content: impl IntoElement,
    cx: &mut Context<View>,
) -> AnyElement {
    div()
        .id(id)
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                let pos = event.position;
                let effects = reduce(
                    &mut this.app,
                    Action::OpenCopyMenu(pos.x.as_f32(), pos.y.as_f32(), menu.clone()),
                );
                this.run_effects(effects, cx);
            }),
        )
        .child(content)
        .into_any_element()
}
