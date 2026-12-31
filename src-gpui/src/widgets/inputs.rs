//! Text boxes: the shared Fluent field every single-line input is drawn
//! with (Argus `src-gpui/src/frontend/widgets.rs:815-863`) and the input
//! element with its own right-click menu (`widgets.rs:446-470`).
//!
//! Why the face is ours and not the component's: the component `Input` owns
//! the text engine (editing, selection, IME) but paints its own rounded
//! outline, with no stronger bottom edge and no 2 px accent focus line; the
//! Argus field is a specific construct. Replaceable once `Input` exposes the
//! Fluent field skin. The context menu is ours because the component's
//! built-in menu is localized through its own catalog (`t!`), which has no
//! Chinese selection here (Argus `widgets.rs:450-452` builds it for the same
//! reason); its entries follow the same capability rules as the built-in
//! `default_context_menu` (Cut and Copy need a selection, Cut and Paste a box
//! that can change).

use super::*;
use gpui_kit::base::input::{Copy, Cut, InputContextMenuCapabilities, Paste, SelectAll};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::native_menu::NativeMenu;

/// The edit menu every text box shares (Argus `widgets.rs:450-470`), under
/// the rules of the component's own `default_context_menu`: Cut and Copy
/// need a selection, and the writing entries a box that can change.
pub fn edit_menu(menu: NativeMenu, capabilities: InputContextMenuCapabilities) -> NativeMenu {
    let editable = !capabilities.is_disabled() && !capabilities.is_readonly();
    let copyable = capabilities.is_copyable();
    menu.menu_with_disabled(
        theme::label("common.cut"),
        !(editable && copyable),
        Box::new(Cut),
    )
    .menu_with_disabled(theme::label("common.copy"), !copyable, Box::new(Copy))
    .menu_with_disabled(theme::label("common.paste"), !editable, Box::new(Paste))
    .separator()
    .menu(theme::label("common.selectAll"), Box::new(SelectAll))
}

/// The input element of every text box, with its right-click menu in the
/// interface's language (Argus `widgets.rs:450-470`).
pub fn input(state: &Entity<InputState>) -> Input {
    let source = state.downgrade();
    Input::new(state)
        .text_size(theme::body())
        .context_menu(move |menu: NativeMenu, _, cx| {
            let Some(source) = source.upgrade() else {
                return menu;
            };
            edit_menu(menu, source.read(cx).context_menu_capabilities())
        })
}

/// A text area's right-click menu: the same entries as [`input`]'s (Argus
/// builds one menu shape for its text boxes).
pub fn textarea(state: &Entity<TextareaState>) -> Textarea {
    let source = state.downgrade();
    Textarea::new(state)
        .text_size(theme::body())
        .context_menu(move |menu: NativeMenu, _, cx| {
            let Some(source) = source.upgrade() else {
                return menu;
            };
            edit_menu(menu, source.read(cx).context_menu_capabilities())
        })
}

/// A single-line text box drawn as the interface's: 32 px high, the control
/// face in a 1 px stroke with a stronger bottom edge; focused, the bottom
/// becomes a 2 px accent line. Drawn around `input` (built by the caller with
/// [`input`]). `enabled` is false while the box is disabled: the appearance
/// stays unchanged except for the focus ring (Argus `widgets.rs:815-863`).
pub fn text_field(
    state: &Entity<InputState>,
    input: Input,
    placeholder_text: impl Into<SharedString>,
    enabled: bool,
    window: &Window,
    cx: &gpui_kit::App,
) -> Div {
    let hint = placeholder_text.into();
    labelled_text_field(state, input, hint.clone(), hint, enabled, window, cx)
}

/// [`text_field`] with a trailing action after the clear button in the input's suffix lane.
#[allow(clippy::too_many_arguments)]
pub fn text_field_trailing(
    state: &Entity<InputState>,
    input: Input,
    placeholder_text: impl Into<SharedString>,
    enabled: bool,
    trailing: Option<AnyElement>,
    window: &Window,
    cx: &gpui_kit::App,
) -> Div {
    let input = match trailing {
        Some(trailing) => input.suffix(trailing),
        None => input,
    };
    text_field(state, input, placeholder_text, enabled, window, cx)
}

/// Use a separate accessible name when the hint is an example value
/// (Argus v0.10.1 `widgets.rs`).
pub(crate) fn labelled_text_field(
    state: &Entity<InputState>,
    input: Input,
    placeholder_text: SharedString,
    name: SharedString,
    enabled: bool,
    window: &Window,
    cx: &gpui_kit::App,
) -> Div {
    let p = crate::theme::palette();
    let state = state.read(cx);
    let focused = enabled && state.focus_handle(cx).is_focused(window);
    let empty = state.value().is_empty();
    let (height, pad) = (px(32.), px(10.));
    let face = div()
        .relative()
        .size_full()
        .px(pad)
        .flex()
        .items_center()
        .border_1()
        .border_color(p.stroke)
        .rounded(px(4.))
        .bg(p.control_face)
        .when(!focused, |d| d.child(control_edge(&p)))
        .when(empty, |d| {
            d.child(placeholder(placeholder_text, pad, pad, &p))
        })
        .child(input.appearance(false).px_0().py_0().aria_label(name));
    div()
        .relative()
        .h(height)
        .child(face)
        .when(focused, |d| d.child(accent_edge(p.accent, px(2.))))
}
