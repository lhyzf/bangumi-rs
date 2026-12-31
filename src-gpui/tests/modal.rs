//! Exercise real dialog registration, hit testing and keyboard focus together.

mod support;

use bangumi_native::{
    actions::Action,
    frontend::View,
    state::{ModalKind, NotifyType},
};
use bangumi_view_logic::page::Page;
use gpui_kit::component::WindowExt as _;
use gpui_kit::gpui::{PlatformInput, ScrollDelta, ScrollEvent};
use gpui_kit::{
    Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size,
};
use std::time::{Duration, Instant};
use support::{demo_window, redraw};

fn click(cx: &mut VisualTestContext, x: f32, y: f32) {
    let p = point(px(x), px(y));
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
    redraw(cx);
}

fn assert_open(cx: &mut VisualTestContext, view: &Entity<View>, open: bool) {
    cx.update(|window, cx| {
        assert_eq!(window.has_active_dialog(cx), open);
        let app = &view.read(cx).app;
        assert_eq!(matches!(app.modal, ModalKind::LogoutConfirm), open);
        assert!(!app.loading, "cancelling must never submit logout");
    });
}

#[gpui_kit::test]
fn backdrop_and_escape_dismiss_only_the_active_dialog(cx: &mut TestAppContext) {
    let (view, mut cx) = demo_window(cx, "dismiss");
    for escape in [false, true] {
        cx.update(|_, cx| view.update(cx, |view, cx| view.dispatch(Action::LogoutConfirm, cx)));
        redraw(&mut cx);
        redraw(&mut cx);
        assert_open(&mut cx, &view, true);
        click(&mut cx, 425., 300.);
        assert_open(&mut cx, &view, true);
        click(&mut cx, 150., 14.);
        assert_open(&mut cx, &view, true);
        if escape {
            cx.simulate_keystrokes("escape");
            redraw(&mut cx);
        } else {
            click(&mut cx, 25., 190.);
        }
        assert_open(&mut cx, &view, false);
    }
}

#[gpui_kit::test]
fn escape_keeps_the_loading_indicator_centred_until_the_editor_closes(cx: &mut TestAppContext) {
    let (view, mut cx) = demo_window(cx, "loading-exit");
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            // Keep the edit pending by leaving the reducer's fetch jobs unstarted.
            bangumi_native::reduce::reduce(&mut view.app, Action::EditCollectionOpen(1));
            cx.notify();
        });
    });
    redraw(&mut cx);
    redraw(&mut cx);
    let mask = cx.debug_bounds("collection-loading-mask").unwrap();
    let assert_centred = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            // Check the painted spokes. The SVG's layout box stayed centred
            // even when the combination of zoom and rotation displaced its ink.
            let center = mask.center().scale(window.scale_factor());
            assert!(window.rendered_scene().paths.iter().any(|path| {
                let delta = path.bounds.center() - center;
                delta.x.as_f32().abs() < 1.5 && delta.y.as_f32().abs() < 1.5
            }));
        });
    };
    assert_centred(&mut cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let exit = view.modal_leaving.as_mut().expect("Escape begins the exit");
            let now = Instant::now();
            exit.shown = now - Duration::from_secs(1);
            exit.leaving = now - Duration::from_millis(40);
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
    assert_centred(&mut cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    redraw(&mut cx);
    assert!(cx.debug_bounds("collection-loading-mask").is_none());
}

#[gpui_kit::test]
fn closed_select_stops_drawing_and_does_not_return_after_a_dialog(cx: &mut TestAppContext) {
    use bangumi_native::actions::SelectKind;
    let (view, mut cx) = demo_window(cx, "select");
    let send = |cx: &mut VisualTestContext, action| {
        cx.update(|_, cx| view.update(cx, |view, cx| view.dispatch(action, cx)));
        redraw(cx);
    };
    send(&mut cx, Action::Navigate(Page::Settings));
    let open = || Action::OpenSelectMenu(SelectKind::Language, 144.);
    send(&mut cx, open());
    assert!(cx.debug_bounds("select-list-language").is_some());
    send(&mut cx, Action::CloseSelect);
    assert!(cx.debug_bounds("select-list-language").is_none());
    send(&mut cx, open());
    send(&mut cx, Action::LogoutConfirm);
    assert!(cx.debug_bounds("select-list-language").is_none());
    send(&mut cx, Action::CloseModal);
    assert!(cx.debug_bounds("select-list-language").is_none());
}

#[gpui_kit::test]
fn notifications_above_a_dialog_scroll_without_dismissing_it(cx: &mut TestAppContext) {
    let (view, mut cx) = demo_window(cx, "notices");
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.dispatch(Action::LogoutConfirm, cx);
            for id in 0..4 {
                view.app.notify(format!("Message {id}"), NotifyType::Error);
                let toast = view.app.toasts.last_mut().unwrap();
                toast
                    .actions
                    .push(("Dismiss".into(), Action::DismissToast(id)));
            }
        });
    });
    redraw(&mut cx);
    redraw(&mut cx);
    let footer = cx.debug_bounds("dialog-footer").unwrap();
    let stack = cx.debug_bounds("dialog-toasts").unwrap();
    let newest = cx.debug_bounds("toast-3").unwrap();
    assert!(stack.top() >= px(32.));
    assert!(stack.bottom() + px(8.) <= footer.top());
    assert!(newest.top() >= stack.top() && newest.bottom() <= stack.bottom() + px(1.));

    // The entire card, including its text, must pass wheel events to the stack.
    let position = newest.center();
    cx.simulate_mouse_move(position, None, Modifiers::default());
    cx.update(|window, cx| {
        window.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.), px(500.))),
                ..Default::default()
            }),
            cx,
        );
    });
    redraw(&mut cx);
    let oldest = cx.debug_bounds("toast-0").unwrap();
    assert!((oldest.top() - stack.top()).abs() <= px(1.));
    click(
        &mut cx,
        oldest.right().as_f32() - 24.,
        oldest.top().as_f32() + 23.,
    );
    assert_open(&mut cx, &view, true);
    cx.update(|_, cx| {
        let toasts = &view.read(cx).app.toasts;
        assert!(toasts[0].leaving.is_some());
        assert!(toasts[1..].iter().all(|toast| toast.leaving.is_none()));
    });

    // A new notice follows the newest card even after scrolling to the top.
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.app.notify("Latest", NotifyType::Error);
            cx.notify();
        });
    });
    redraw(&mut cx);
    let latest = cx.debug_bounds("toast-4").unwrap();
    assert!((latest.bottom() - stack.bottom()).abs() <= px(1.));
    click(
        &mut cx,
        footer.right().as_f32() - 176.,
        footer.bottom().as_f32() - 32.,
    );
    assert_open(&mut cx, &view, false);
    assert!(cx.debug_bounds("dialog-toasts").is_none());
}

#[gpui_kit::test]
fn a_long_notice_at_minimum_size_opens_at_its_close_button(cx: &mut TestAppContext) {
    let (view, mut cx) = demo_window(cx, "short-notice");
    cx.simulate_resize(size(px(320.), px(200.)));
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.dispatch(Action::LogoutConfirm, cx);
            view.app
                .notify("Long message. ".repeat(40), NotifyType::Error);
        });
    });
    redraw(&mut cx);
    redraw(&mut cx);
    let card = cx.debug_bounds("toast-0").unwrap();
    let stack = cx.debug_bounds("dialog-toasts").unwrap();
    let footer = cx.debug_bounds("dialog-footer").unwrap();
    assert!(stack.size.height < card.size.height);
    assert!(stack.top() >= px(32.), "stack {stack:?}");
    assert!(
        stack.bottom() <= footer.top() - px(8.),
        "stack {stack:?}, footer {footer:?}"
    );
    assert!((card.top() - stack.top()).abs() <= px(1.));
    click(
        &mut cx,
        card.right().as_f32() - 24.,
        card.top().as_f32() + 23.,
    );
    assert_open(&mut cx, &view, true);
    cx.update(|_, cx| assert!(view.read(cx).app.toasts[0].leaving.is_some()));
}

#[gpui_kit::test]
fn a_corner_notice_is_clickable_above_the_backdrop(cx: &mut TestAppContext) {
    let (view, mut cx) = demo_window(cx, "corner-notice");
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.dispatch(Action::LogoutConfirm, cx);
            view.app.notify("Message", NotifyType::Error);
            view.app.toasts[0]
                .actions
                .push(("Dismiss".into(), Action::DismissToast(0)));
        });
    });
    redraw(&mut cx);
    redraw(&mut cx);
    let card = cx.debug_bounds("toast-0").unwrap();
    assert_eq!(card.right(), px(830.));
    assert_eq!(card.bottom(), px(560.));
    click(
        &mut cx,
        card.left().as_f32() + 60.,
        card.bottom().as_f32() - 23.,
    );
    assert_open(&mut cx, &view, true);
    cx.update(|_, cx| assert!(view.read(cx).app.toasts[0].leaving.is_some()));
}

#[gpui_kit::test]
fn confirmation_is_inert_during_exit_and_live_again_on_reopen(cx: &mut TestAppContext) {
    let (view, mut cx) = demo_window(cx, "exit");
    let open = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.update(cx, |view, cx| view.dispatch(Action::LogoutConfirm, cx)));
        redraw(cx);
        redraw(cx);
        assert_open(cx, &view, true);
    };
    open(&mut cx);
    let bounds = cx.debug_bounds("dialog-0").unwrap();
    let confirm = point(bounds.right() - px(72.), bounds.bottom() - px(32.));
    let page = cx.update(|_, cx| {
        cx.set_reduce_motion(false);
        view.update(cx, |view, cx| {
            view.dispatch(Action::CloseModal, cx);
            // Hold the exit's first frame independently of wall-clock scheduling.
            view.modal_leaving.as_mut().unwrap().leaving = Instant::now() + Duration::from_secs(10);
            view.app.page
        })
    });
    redraw(&mut cx);
    cx.update(|window, cx| assert!(window.has_active_dialog(cx)));
    cx.simulate_click(confirm, Modifiers::default());
    cx.update(|_, cx| {
        let app = &view.read(cx).app;
        assert_eq!(app.page, page);
        assert!(!app.loading);
        cx.set_reduce_motion(true);
    });
    open(&mut cx);
    cx.simulate_click(confirm, Modifiers::default());
    cx.update(|_, cx| {
        let app = &view.read(cx).app;
        assert!(app.loading || app.page == Page::Login);
    });
}
