//! The copy keystroke over a drag selection: select text,
//! press the platform chord, read the clipboard back.
//!
//! The focus step is the fix's invariant, not a formality: with nothing
//! focused, gpui dispatches keys and actions only to the synthetic dispatch
//! root and every listener below — the copy chord included — is unreachable.
//! The application root therefore holds the window's key focus (`View::
//! root_focus`); this test holds it the same way before pressing the chord.
//! The chord's platform rules live in `bangumi_view_logic::keys` where both
//! are tested.
//!
//! Integration tests live here, never inside the UI modules (repo rule).

use gpui_kit::base::{Root, SelectableText, TextSelection};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    Modifiers, MouseButton, ParentElement, Pixels, Render, Styled, TestAppContext,
    VisualTestContext, Window, WindowHandle, div, point, px, size,
};
use std::cell::RefCell;
use std::rc::Rc;

struct CopyView {
    focus: FocusHandle,
}

impl Render for CopyView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(SelectableText::new("target", "copy me"))
            .id("root")
            .track_focus(&self.focus)
    }
}

/// The Base Root around the content in a synchronous test window (the
/// gpui-kit integration fixtures' `open_window`).
fn open(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<CopyView>) {
    let content: Rc<RefCell<Option<Entity<CopyView>>>> = Rc::new(RefCell::new(None));
    let slot = content.clone();
    let window = cx.open_window(size(px(400.), px(120.)), move |window, cx| {
        let focus = cx.focus_handle();
        let view = cx.new(|_| CopyView { focus });
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    (
        window,
        content
            .borrow_mut()
            .take()
            .expect("the window ran its builder"),
    )
}

fn drag(cx: &mut VisualTestContext, from: gpui_kit::Point<Pixels>, to: gpui_kit::Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn copy_key_puts_the_drag_selection_on_the_clipboard(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (window, view) = open(cx);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    // The keyboard chord reaches dispatch only when the root holds focus.
    cx.update(|window, cx| {
        let focus = view.read(cx).focus.clone();
        focus.focus(window, cx);
        window.draw(cx).clear(cx);
    });

    // Drag across the line: the window selection holds its text.
    drag(&mut cx, point(px(1.), px(10.)), point(px(390.), px(10.)));
    let selected = cx.update(TextSelection::selected_text);
    assert_eq!(selected.trim(), "copy me", "the drag must select the text");

    // Poison the clipboard so an unhandled chord cannot pass on an old
    // payload, then press the platform's copy chord.
    cx.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("NO_COPY".to_string()));
    });
    #[cfg(target_os = "macos")]
    cx.simulate_keystrokes("cmd-c");
    #[cfg(not(target_os = "macos"))]
    cx.simulate_keystrokes("ctrl-c");
    cx.run_until_parked();

    let copied = cx
        .update(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        })
        .trim()
        .to_string();
    assert_eq!(copied, "copy me", "the copy chord must copy the selection");
}
