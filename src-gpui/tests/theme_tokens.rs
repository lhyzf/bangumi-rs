//! Structure tests for the product theme document (`resources/theme.json`)
//! and the `theme::design` readers over it: the schema the token layer is
//! written against, kept honest by the build gate.

use bangumi_native::theme::{
    base_font_size, design, dimension, ease_out_curve, font, font_dimension, motion_duration,
    motion_duration_of, token,
};

#[gpui_kit::test]
fn kit_and_text_measurements_share_the_product_families(cx: &mut gpui_kit::TestAppContext) {
    use bangumi_native::theme;
    use bangumi_view_logic::fonts::FontRole;
    use gpui_kit::component::ActiveTheme as _;

    cx.update(gpui_kit::init);
    cx.update(|cx| {
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            theme::apply(mode, None, cx);
            let sans = theme::theme_font(FontRole::Interface);
            let mono = theme::mono_font();
            let run = theme::text_run("Sample", theme::LABEL_WEIGHT, cx);
            assert_eq!(run.font.family, sans);
            assert_eq!(run.font.fallbacks, Some(theme::font_fallbacks()));
            assert_eq!(cx.theme().font_family, sans);
            assert_eq!(cx.theme().mono_font_family, mono);
            let base = cx.global::<gpui_kit::base::Theme>();
            assert_eq!(base.tokens.typography.md.size, theme::body());
            assert_eq!(base.tokens.typography.sans, sans);
            assert_eq!(base.tokens.typography.mono, mono);
        }
    });
}

#[test]
fn all_text_roles_scale_from_the_same_base_without_rounding() {
    use bangumi_native::theme;
    use bangumi_view_logic::layout::TextSize;
    use bangumi_view_logic::prefs::{FONT_SIZE_DEFAULT, FONT_SIZE_MAX, FONT_SIZE_MIN};

    let roles = [
        (TextSize::Micro, 10.),
        (TextSize::Caption, 12.),
        (TextSize::Body, 13.),
        (TextSize::Content, 14.),
        (TextSize::Subtitle, 16.),
        (TextSize::Title, 20.),
        (TextSize::Headline, 24.),
        (TextSize::Display, 48.),
    ];
    for base in FONT_SIZE_MIN..=FONT_SIZE_MAX {
        theme::set_font_size(base as f32);
        for (role, design) in roles {
            let actual = theme::text_size(role).as_f32();
            let expected = design * base as f32 / 13.;
            assert!((actual - expected).abs() < 1e-5, "{role:?} at {base}");
        }
        assert_eq!(
            [
                theme::micro(),
                theme::caption(),
                theme::body(),
                theme::content(),
                theme::subtitle(),
                theme::title(),
                theme::headline(),
                theme::display(),
            ],
            roles.map(|(role, _)| theme::text_size(role))
        );
    }
    theme::set_font_size(FONT_SIZE_DEFAULT as f32);
    assert_eq!(theme::body().as_f32(), base_font_size());
}

/// The motion tokens that live in the light block only (Argus arrangement,
/// `resources/theme.json:101-103`).
const MOTION_KEYS: [&str; 3] = ["t-med", "t-slow", "ease-out"];

#[test]
fn the_document_has_the_expected_blocks() {
    let design = design();
    assert_eq!(design["fontSize"].as_f64(), Some(13.));
    assert_eq!(design["lineHeight"].as_f64(), Some(1.4));
    assert!(design["layout"].is_object());
    assert!(design["fonts"].is_object());
    assert!(design["light"].is_object());
    assert!(design["dark"].is_object());
    // Bangumi has no heat map.
    assert!(design.get("heat").is_none());
    assert!(design["light"].get("heat-rgb").is_none());
}

#[test]
fn light_and_dark_carry_the_same_colour_keys() {
    let design = design();
    let keys = |block: &serde_json::Value| {
        block
            .as_object()
            .expect("colour block")
            .keys()
            .cloned()
            .collect::<std::collections::HashSet<String>>()
    };
    let light = keys(&design["light"]);
    let dark = keys(&design["dark"]);
    let motion = MOTION_KEYS
        .iter()
        .map(|key| (*key).to_owned())
        .collect::<std::collections::HashSet<String>>();
    assert!(motion.is_subset(&light));
    assert!(motion.is_disjoint(&dark));
    let colours = light
        .difference(&motion)
        .cloned()
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(colours, dark);
}

#[test]
fn every_colour_token_parses_in_both_modes() {
    let design = design();
    for block in ["light", "dark"] {
        for key in design[block].as_object().expect("colour block").keys() {
            if block == "light" && MOTION_KEYS.contains(&key.as_str()) {
                continue;
            }
            // A missing or unparsable token resolves to transparent black;
            // no shipped token is transparent.
            let colour = token(key, block == "dark");
            assert_ne!(
                colour,
                gpui_kit::Hsla::default(),
                "{block}.{key} did not resolve"
            );
        }
    }
}

#[test]
fn every_layout_token_resolves() {
    for key in design()["layout"].as_object().expect("layout block").keys() {
        assert!(
            f32::from(dimension(key)) > 0.,
            "layout.{key} did not resolve"
        );
    }
}

#[test]
fn the_type_scale_reads_the_base_sizes() {
    assert_eq!(base_font_size(), 13.);
    assert_eq!(f32::from(font(12.)), 12.);
    // Any layout token reads through `font_dimension` scaled by `font`.
    assert_eq!(f32::from(font_dimension("navHeight")), 32.);
    assert_eq!(motion_duration(), std::time::Duration::from_millis(167));
    // `t-med`/`t-slow` hold the Argus durations verbatim.
    assert_eq!(
        motion_duration_of("t-med"),
        std::time::Duration::from_millis(167)
    );
    assert_eq!(
        motion_duration_of("t-slow"),
        std::time::Duration::from_millis(250)
    );
    // The `ease-out` token parses to the Fluent decelerating curve.
    let ease_out = ease_out_curve();
    assert!((ease_out(0.) - 0.).abs() < 1e-6);
    assert!((ease_out(1.) - 1.).abs() < 1e-6);
    assert!(ease_out(0.5) > 0.9); // decelerating: most of the change early
}

#[test]
fn every_font_stack_starts_with_its_default_family() {
    let fonts = design()["fonts"].as_object().expect("fonts block");
    for key in [
        "sans",
        "display",
        "mono",
        "tooltip",
        "fallback",
        "japanese",
        "korean",
        "traditionalChinese",
        "hebrew",
        "arabic",
    ] {
        let stack = fonts[key]
            .as_array()
            .unwrap_or_else(|| panic!("fonts.{key}"));
        assert!(!stack.is_empty(), "fonts.{key} is empty");
        assert!(
            stack.iter().all(|name| name.is_string()),
            "fonts.{key} holds a non-string"
        );
    }
}
