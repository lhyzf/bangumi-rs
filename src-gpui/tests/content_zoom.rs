//! Exercise the macOS adapter against GPUI's unzoomed test backend on every host.

#[path = "../src/app/content_zoom/mod.rs"]
pub mod content_zoom;
mod support;

use bangumi_native::actions::Action;
use bangumi_view_logic::page::Page;
use content_zoom::ZoomWindow;
use gpui_kit::base::Root;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::{
    AppContext as _, Context, DispatchEventResult, Empty, Entity, Focusable, IntoElement,
    MouseDownEvent, ParentElement, PinchEvent, PlatformInput, PlatformWindow, Render, ScrollDelta,
    ScrollEvent, Styled, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use support::{demo_window, redraw};

#[gpui_kit::test]
fn committing_the_scale_box_updates_the_window_and_only_the_scale_preference(
    cx: &mut TestAppContext,
) {
    let (view, mut cx) = demo_window(cx, "scale");
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.dispatch(Action::Navigate(Page::Settings), cx)
        });
    });
    redraw(&mut cx);
    let (input, original_font) = cx.update(|_, cx| {
        let view = view.read(cx);
        (
            view.ui_scale_input.clone().unwrap(),
            view.app.settings.font_size,
        )
    });
    for (text, expected) in [("125", 125), ("79", 80), ("160", 150), ("100", 100)] {
        cx.update(|window, cx| {
            input.focus_handle(cx).focus(window, cx);
            input.update(cx, |state, cx| state.set_value(text, window, cx));
        });
        redraw(&mut cx);
        cx.simulate_keystrokes("enter");
        redraw(&mut cx);
        cx.update(|_, cx| {
            let view = view.read(cx);
            let saved = view.app.service.read(|service| service.load_settings());
            assert_eq!(view.last_ui_scale, Some(expected));
            assert_eq!(saved.ui_scale, expected);
            assert_eq!(saved.font_size, original_font);
            assert_eq!(input.read(cx).value().as_ref(), expected.to_string());
        });
    }
}

#[gpui_kit::test]
fn zoom_preserves_native_size_and_tracks_display_changes(cx: &mut TestAppContext) {
    let handle = cx.open_window(size(px(1200.), px(750.)), |_, _| Empty);
    let mut native = cx.test_window(handle.into());
    let mut window = ZoomWindow::new(Box::new(native.clone()));
    let placement = native.window_bounds();
    let other = cx.open_window(size(px(720.), px(480.)), |_, _| Empty);
    let other = ZoomWindow::new(Box::new(cx.test_window(other.into())));
    let last = Rc::new(Cell::new(None));
    let resized = last.clone();
    window.on_resize(Box::new(move |size, scale| {
        resized.set(Some((size, scale)))
    }));

    for z in [1.25, 1.5, 0.8, 1.01, 1.25, 1.] {
        window.set_content_zoom(z);
        assert_eq!(window.scale_factor(), 2. * z);
        assert_eq!(window.window_bounds(), placement);
        assert_eq!(other.scale_factor(), 2.);
        assert_eq!(other.content_size(), size(px(720.), px(480.)));
        assert_eq!(window.bounds().size, window.content_size());
        assert_eq!(window.visual_viewport_bounds().size, window.content_size());
        assert_eq!(
            window
                .content_size()
                .to_device_pixels(window.scale_factor()),
            native
                .content_size()
                .to_device_pixels(native.scale_factor())
        );
        assert!(last.get().is_none(), "zoom cannot re-enter resize");
    }
    window.set_content_zoom(1.25);
    native.simulate_scale_factor_change(1.);
    assert_eq!(last.get(), Some((size(px(960.), px(600.)), 1.25)));
    assert_eq!(window.scale_factor(), 1.25);
    native.simulate_resize(size(px(600.), px(450.)));
    assert_eq!(last.get(), Some((size(px(480.), px(360.)), 1.25)));
    assert_eq!(window.content_size(), size(px(480.), px(360.)));
    window.resize(size(px(640.), px(400.)));
    assert_eq!(native.content_size(), size(px(800.), px(500.)));
    for invalid in [0., -1., f32::NAN, f32::INFINITY] {
        window.set_content_zoom(invalid);
        assert_eq!(window.content_size(), native.content_size());
        assert_eq!(window.scale_factor(), native.scale_factor());
    }
}

#[gpui_kit::test]
fn callbacks_use_the_live_zoom_and_preserve_wheel_lines(cx: &mut TestAppContext) {
    let handle = cx.open_window(size(px(900.), px(600.)), |_, _| Empty);
    let mut native = cx.test_window(handle.into());
    let window = ZoomWindow::new(Box::new(native.clone()));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let events = seen.clone();
    window.on_input(Box::new(move |event| {
        events.borrow_mut().push(event);
        DispatchEventResult {
            propagate: false,
            default_prevented: true,
        }
    }));
    let position = point(px(120.), px(60.));
    let hit = Rc::new(Cell::new(None));
    let received = hit.clone();
    window.on_hit_test_native_view(Box::new(move |point| {
        received.set(Some(point));
        None
    }));
    for z in [1., 1.5, 0.8, 1.] {
        window.set_content_zoom(z);
        native.hit_test_native_view(position);
        assert_eq!(hit.take(), Some(position / z));
        assert!(
            native.simulate_input(PlatformInput::MouseDown(MouseDownEvent {
                position,
                ..Default::default()
            }))
        );
        let Some(PlatformInput::MouseDown(event)) = seen.borrow_mut().pop() else {
            panic!("missing mouse press");
        };
        assert_eq!(event.position, position / z);
    }
    window.set_content_zoom(1.5);
    native.simulate_input(PlatformInput::Pinch(PinchEvent {
        position,
        delta: 0.1,
        ..Default::default()
    }));
    let Some(PlatformInput::Pinch(pinch)) = seen.borrow_mut().pop() else {
        panic!("missing pinch");
    };
    assert_eq!(pinch.position, point(px(80.), px(40.)));
    assert_eq!(pinch.delta, 0.1);
    for delta in [
        ScrollDelta::Pixels(point(px(-3.), px(12.))),
        ScrollDelta::Lines(point(0., 3.)),
    ] {
        native.simulate_input(PlatformInput::Scroll(ScrollEvent {
            position,
            delta,
            ..Default::default()
        }));
        let Some(PlatformInput::Scroll(event)) = seen.borrow_mut().pop() else {
            panic!("missing scroll");
        };
        assert_eq!(event.position, point(px(80.), px(40.)));
        match (delta, event.delta) {
            (ScrollDelta::Pixels(_), ScrollDelta::Pixels(p)) => {
                assert_eq!(p, point(px(-2.), px(8.)))
            }
            (ScrollDelta::Lines(_), ScrollDelta::Lines(p)) => assert_eq!(p, point(0., 3.)),
            _ => panic!("scroll units changed"),
        }
    }
}

struct TextField {
    input: Entity<InputState>,
    comment: Entity<TextareaState>,
    zoom: f32,
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(24.))
            .child(Input::new(&self.input))
            .child(Textarea::new(&self.comment).h(px(84.)))
            .children(content_zoom::text_input(self.zoom))
    }
}

#[gpui_kit::test]
fn ime_uses_native_points_and_keeps_the_kit_editing_session(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let slot = Rc::new(RefCell::new(None));
    let saved = slot.clone();
    let handle = cx.open_window(size(px(400.), px(320.)), move |window, cx| {
        let input = cx.new(|cx| InputState::new(window, cx).default_value("demo"));
        let comment = cx.new(|cx| TextareaState::new(window, cx).default_value("one\ntwo"));
        let field = cx.new(|_| TextField {
            input,
            comment,
            zoom: 1.,
        });
        saved.replace(Some(field.clone()));
        Root::new(field, window, cx)
    });
    let field = slot.take().unwrap();
    let mut native = cx.test_window(handle.into());
    let mut cx = VisualTestContext::from_window(handle.into(), cx);
    let (single, multiline) = cx.update(|_, cx| {
        let field = field.read(cx);
        (field.input.focus_handle(cx), field.comment.focus_handle(cx))
    });
    for (focus, offset) in [(single, 1), (multiline, 5)] {
        cx.update(|window, cx| focus.focus(window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let mut initial = native.take_input_handler().unwrap();
        let id = initial.focus_id();
        let bounds = initial.element_bounds().unwrap();
        let caret = initial.bounds_for_range(offset..offset).unwrap();
        let index = initial
            .character_index_for_point(caret.center())
            .unwrap_or_else(|| {
                panic!("missing character at {offset} in {bounds:?}, caret {caret:?}")
            });
        native.set_input_handler(initial);
        for zoom in [1.5, 0.8, 1.] {
            cx.update(|window, cx| {
                field.update(cx, |field, cx| {
                    field.zoom = zoom;
                    cx.notify();
                });
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let mut input = native.take_input_handler().unwrap();
            assert_eq!(input.focus_id(), id);
            assert_eq!(input.element_bounds(), Some(bounds.map(|v| v * zoom)));
            let scaled = input.bounds_for_range(offset..offset).unwrap();
            assert_eq!(scaled, caret.map(|v| v * zoom));
            assert_eq!(
                input.character_index_for_point(scaled.center()),
                Some(index)
            );
            if zoom == 0.8 {
                input.replace_and_mark_text_in_range(Some(offset..offset), "测试", Some(2..2));
                assert_eq!(input.marked_text_range(), Some(offset..offset + 2));
                input.unmark_text();
                assert_eq!(
                    input
                        .text_for_range(offset..offset + 2, &mut None)
                        .as_deref(),
                    Some("测试")
                );
                input.replace_text_in_range(Some(offset..offset + 2), "");
            }
            native.set_input_handler(input);
        }
        cx.update(|window, cx| {
            window.blur(cx);
            window.draw(cx).clear(cx);
        });
        assert!(native.take_input_handler().is_none());
    }
}
