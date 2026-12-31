//! Check the names delivered to AccessKit by the actual settings page.

mod support;

use bangumi_native::{actions::Action, state::NotifyType, theme};
use bangumi_view_logic::page::Page;
use gpui_kit::TestAppContext;
use serde_json::Value;
use support::{demo_window, redraw};

#[gpui_kit::test]
fn proxy_and_notice_controls_expose_localized_names(cx: &mut TestAppContext) {
    let (view, mut cx) = demo_window(cx, "accessible-settings");
    cx.update(|window, cx| {
        window.activate_a11y_for_test();
        view.update(cx, |view, cx| {
            view.app.settings.proxy_mode = "custom".into();
            view.dispatch(Action::Navigate(Page::Settings), cx);
            view.settings_rail.open_at(1);
            view.app.notify("Message", NotifyType::Error);
        });
    });
    redraw(&mut cx);
    redraw(&mut cx);
    let json = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: Value = serde_json::from_str(&json).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    for (role, key) in [
        ("TextInput", "settings.network.customProxy"),
        ("Button", "common.close"),
    ] {
        let name = theme::label(key);
        assert!(
            nodes.values().any(|node| {
                let aria = &node["aria"];
                aria["role"] == role && aria["label"] == name
            }),
            "missing {role} for {key}"
        );
    }
}
