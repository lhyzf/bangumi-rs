//! AppKit asks the focused text client for a rectangle in window points,
//! outside the normal pointer event path. Keep Kit's editing engine and
//! translate only geometry at that boundary.

use gpui_kit::base::input::{InputBaseState, InputModeKind};
use gpui_kit::component::{WindowExt as _, input::AnyInputState};
use gpui_kit::*;
use std::ops::Range;

pub(crate) fn text_input(zoom: f32) -> Option<impl IntoElement> {
    (zoom != 1.).then(|| {
        // GPUI uses the last focused handler painted. Run after Kit's fields,
        // including those in dialogs, so text_bounds belongs to this frame.
        deferred(
            canvas(
                |_, _, _| {},
                move |_, _, window, cx| match window.focused_input(cx) {
                    Some(AnyInputState::Input(state)) => register(state, zoom, window, cx),
                    Some(AnyInputState::Textarea(state)) => register(state, zoom, window, cx),
                    _ => {}
                },
            )
            .absolute()
            .size_0(),
        )
        .with_priority(gpui_kit::base::TOP_PRIORITY + 1)
    })
}

fn register<M: InputModeKind>(
    state: Entity<InputBaseState<M>>,
    zoom: f32,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(bounds) = state.read(cx).text_bounds() {
        let focus = state.focus_handle(cx);
        let inner = ElementInputHandler::new(bounds, state);
        window.handle_input(&focus, ZoomInput { inner, zoom }, cx);
    }
}

struct ZoomInput<I> {
    inner: I,
    zoom: f32,
}

macro_rules! forward_editing {
    ($(fn $method:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        $(
            fn $method(&mut self, $($arg: $ty,)* window: &mut Window, cx: &mut App) $(-> $ret)? {
                self.inner.$method($($arg,)* window, cx)
            }
        )*
    };
}

impl<I: InputHandler> InputHandler for ZoomInput<I> {
    fn element_bounds(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.inner
            .element_bounds(window, cx)
            .map(|b| b.map(|v| v * self.zoom))
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        self.inner
            .bounds_for_range(range, window, cx)
            .map(|b| b.map(|v| v * self.zoom))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<usize> {
        self.inner
            .character_index_for_point(point / self.zoom, window, cx)
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        let mut bounds = self.inner.selection_bounds_for_range(range, window, cx);
        for rect in &mut bounds {
            *rect = rect.map(|v| v * self.zoom);
        }
        bounds
    }

    forward_editing! {
        fn selected_text_range(ignore_disabled: bool) -> Option<UTF16Selection>;
        fn marked_text_range() -> Option<Range<usize>>;
        fn text_for_range(range: Range<usize>, adjusted: &mut Option<Range<usize>>) -> Option<String>;
        fn replace_text_in_range(range: Option<Range<usize>>, text: &str);
        fn replace_and_mark_text_in_range(range: Option<Range<usize>>, text: &str, selected: Option<Range<usize>>);
        fn unmark_text();
        fn paste(item: ClipboardItem);
        fn accepts_text_input() -> bool;
        fn prefers_ime_for_printable_keys() -> bool;
        fn text_input_configuration() -> TextInputConfiguration;
        fn set_selected_text_range(range: Range<usize>);
        fn text_length_utf16() -> Option<usize>;
        fn text_input_editable_range() -> Option<Range<usize>>;
    }
}
