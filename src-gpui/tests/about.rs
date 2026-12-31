//! Only the credited name should follow the profile link.

mod support;

use bangumi_native::{actions::Action, theme};
use bangumi_view_logic::page::Page;
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px};
use support::{demo_window, redraw};

#[gpui_kit::test]
fn artwork_credit_opens_the_profile_only_on_the_name(cx: &mut TestAppContext) {
    let (view, mut window) = demo_window(cx, "artwork-credit");
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.dispatch(Action::Navigate(Page::About), cx)
        })
    });
    redraw(&mut window);
    redraw(&mut window);
    let row = window.debug_bounds("about-artwork").unwrap();
    let artist = "ekibun";
    let credit = bangumi_core::tr!("pages.about.artworkCredit", artist = artist);
    let (prefix, _) = credit.split_once(artist).unwrap();
    let offset = window.update(|window, cx| {
        let width = |text| theme::text_width(text, theme::caption(), window, cx);
        width(prefix) + width(artist) / 2.
    });
    for (x, expected) in [(px(4.), None), (offset, Some("https://bgm.tv/user/ekibun"))] {
        let p = point(row.origin.x + x, row.center().y);
        window.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
        redraw(&mut window);
        window.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
        redraw(&mut window);
        assert_eq!(cx.opened_url().as_deref(), expected);
    }
}
