//! Only the credited name should follow the profile link.

mod support;

use bangumi_core::i18n::{self, Locale};
use bangumi_native::{actions::Action, theme};
use bangumi_view_logic::page::Page;
use gpui_kit::{FontWeight, Modifiers, MouseButton, TestAppContext, point, px};
use support::{demo_window, redraw};

#[gpui_kit::test]
fn artwork_credit_opens_the_profile_only_on_the_name(cx: &mut TestAppContext) {
    // The locale is process-wide, and each test app remembers its last opened URL.
    for (locale, profile) in [
        (Locale::ZhCn, "artwork-credit-zh"),
        (Locale::EnUs, "artwork-credit-en"),
    ] {
        let mut app = cx.new_app();
        check_credit(&mut app, locale, profile);
        app.quit();
    }
}

fn check_credit(cx: &mut TestAppContext, locale: Locale, profile: &'static str) {
    let (view, mut window) = demo_window(cx, profile);
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.dispatch(Action::SetLanguage(locale.tag().into()), cx);
            view.dispatch(Action::Navigate(Page::About), cx);
        })
    });
    redraw(&mut window);
    redraw(&mut window);
    assert_eq!(i18n::locale(), locale);
    let row = window.debug_bounds("about-artwork").unwrap();
    let artist = "ekibun";
    let credit = bangumi_core::tr!("pages.about.artworkCredit", artist = artist);
    let middle = credit.find(artist).unwrap() + artist.len() / 2;
    // Shape at the rendered width: the name can start on a new line.
    let (prefix, name, suffix) = window.update(|window, cx| {
        let run = theme::text_run(&credit, FontWeight::NORMAL, cx);
        let lines = window
            .text_system()
            .shape_text(
                credit.into(),
                theme::caption(),
                &[run],
                Some(row.size.width),
                None,
            )
            .unwrap();
        let line = &lines[0];
        let height = row.size.height / (line.wrap_boundaries().len() + 1) as f32;
        let at = |index| {
            row.origin
                + line.position_for_index(index, height).unwrap()
                + point(px(0.), height / 2.)
        };
        let inset = point(px(1.), px(0.));
        (at(0) + inset, at(middle), at(line.len()) - inset)
    });
    for (p, expected) in [
        (prefix, None),
        (suffix, None),
        (name, Some("https://bgm.tv/user/ekibun")),
    ] {
        window.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
        redraw(&mut window);
        window.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
        redraw(&mut window);
        assert_eq!(cx.opened_url().as_deref(), expected, "{locale:?} at {p:?}");
    }
}
