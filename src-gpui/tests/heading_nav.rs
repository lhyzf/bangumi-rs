//! The group headings' primary-only press guard and the window root's
//! `MouseButton::Navigate` capture.
//!
//! A sticky group heading is a plain title: it must not let a primary press
//! fall through to the tiles hidden under the clip line, so it stops a left
//! press in the capture phase (`pages/episode/tiles.rs::
//! swallow_primary_press`). It must NOT use a `block_mouse_except_scroll`
//! hitbox: that makes every hitbox behind it look unhovered, which silently
//! swallows the window root's back/forward capture wherever the pointer
//! rests (the bug this test locks out).
//!
//! Integration tests live here, never inside the UI modules (repo rule).

use gpui_kit::base::Root;
use gpui_kit::{
    App, AppContext as _, Context, InteractiveElement, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, NavigationDirection, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, point, px, size,
};
use std::cell::Cell;
use std::rc::Rc;

struct HeadingView {
    back: Rc<Cell<usize>>,
    tile: Rc<Cell<usize>>,
}

impl Render for HeadingView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let back = self.back.clone();
        let tile = self.tile.clone();
        div()
            .size_full()
            .relative()
            // The window-root capture (`frontend/mod.rs`'s navigate listeners).
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                move |_: &MouseDownEvent, _: &mut Window, _: &mut App| {
                    back.set(back.get() + 1);
                },
            )
            // The content the sticky clip hides under a heading.
            .child(
                div()
                    .id("hidden-tile")
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(200.))
                    .h(px(40.))
                    .on_mouse_down(
                        MouseButton::Left,
                        move |_: &MouseDownEvent, _: &mut Window, _: &mut App| {
                            tile.set(tile.get() + 1);
                        },
                    ),
            )
            // The heading's guard: stop only the primary button's press, in
            // the capture phase (the same shape as the episode heading).
            .child(
                div()
                    .id("heading")
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(100.))
                    .h(px(40.))
                    .capture_any_mouse_down(|event, _window, cx| {
                        if event.button == MouseButton::Left {
                            cx.stop_propagation();
                        }
                    }),
            )
    }
}

fn open(
    cx: &mut TestAppContext,
) -> (
    gpui_kit::WindowHandle<Root>,
    Rc<Cell<usize>>,
    Rc<Cell<usize>>,
) {
    let back = Rc::new(Cell::new(0));
    let tile = Rc::new(Cell::new(0));
    let view_back = back.clone();
    let view_tile = tile.clone();
    let window = cx.open_window(size(px(400.), px(120.)), move |window, cx| {
        let view = cx.new(|_| HeadingView {
            back: view_back,
            tile: view_tile,
        });
        Root::new(view, window, cx)
    });
    (window, back, tile)
}

#[gpui_kit::test]
fn heading_guard_lets_the_window_root_see_navigate(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (window, back, tile) = open(cx);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    // The back side button lands on the heading's box and still reaches the
    // window root (no hitbox behind is made unhovered).
    cx.simulate_mouse_down(
        point(px(50.), px(20.)),
        MouseButton::Navigate(NavigationDirection::Back),
        Modifiers::default(),
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        back.get(),
        1,
        "the root's back capture must receive the press"
    );
    assert_eq!(tile.get(), 0, "the side button is not a primary click");

    // The tile's own handler is alive just beside the heading: a primary
    // press there is received (so the swallow below is the guard, not a
    // dead hitbox).
    cx.simulate_mouse_down(
        point(px(150.), px(20.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        tile.get(),
        1,
        "the uncovered tile receives its primary press"
    );

    // A primary press under the heading is swallowed by its capture guard
    // before the hidden tile's own handler can run.
    cx.simulate_mouse_down(
        point(px(50.), px(20.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        tile.get(),
        1,
        "a hidden tile must not receive the primary press"
    );
    assert_eq!(back.get(), 1, "a primary press is not a navigate event");
}
