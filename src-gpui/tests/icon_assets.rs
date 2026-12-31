//! The icon asset pipeline's regressions (Argus `src-gpui/src/frontend/
//! assets.rs:281-318`): every bundled icon — and with it every
//! `widgets::icons` semantic constant, whose values all come from that
//! catalog — loads with the interface's stroke wherever it has one, and a
//! filled variant is the same outline, filled. The catalog is the superset
//! of the semantic table, so this covers each constant without listing them
//! twice.

use bangumi_native::assets::{Assets, FILLED_PREFIX, STROKE_WIDTH, filled_path};
use bangumi_native::widgets::{SET_COVER_PORTRAIT, SET_COVER_SQUARE};
use gpui_kit::AssetSource;
use gpui_kit::assets::{AllAssets, IconName};

fn svg(path: &str) -> String {
    let bytes = Assets
        .load(path)
        .expect("asset source")
        .unwrap_or_else(|| panic!("{path} is not embedded"));
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn app_logos_use_original_rasters_at_the_requested_scale() {
    use bangumi_native::assets::logo_path;
    let listed = Assets.list("app-logo/").expect("logo listing");
    assert_eq!(listed.len(), 5);
    for (request, expected) in [
        (16, 16_u32),
        (24, 24),
        (30, 32),
        (42, 48),
        (48, 48),
        (72, 256),
        (320, 256),
    ] {
        let path = logo_path(request);
        assert!(listed.iter().any(|entry| entry.as_ref() == path));
        let png = Assets.load(path).expect("asset lookup").expect("logo");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(png[16..20], expected.to_be_bytes());
        assert_eq!(png[20..24], expected.to_be_bytes());
    }
}

#[test]
fn cover_choices_use_the_matching_kit_outlines() {
    for (choice, shape) in [
        (SET_COVER_SQUARE, IconName::Square),
        (SET_COVER_PORTRAIT, IconName::RectangleVertical),
    ] {
        assert_eq!(choice, shape);
        let outline = svg(&choice.path());
        assert!(outline.contains("fill=\"none\""));
        assert!(outline.contains("<rect "));
    }
}

#[test]
fn every_bundled_icon_loads_in_the_interface_stroke() {
    for icon in IconName::ALL {
        let path = icon.path();
        let raw = AllAssets
            .load(&path)
            .expect("catalog")
            .unwrap_or_else(|| panic!("{path} is not in the catalog"));
        let raw = String::from_utf8_lossy(&raw);
        let svg = svg(&path);
        assert!(svg.contains("<svg"), "{path}");
        // The catalog's own stroke is gone wherever the icon has one.
        assert!(!svg.contains("stroke-width=\"2\""), "{path}");
        // A stroked icon carries the interface's stroke; solid glyphs (the
        // GitHub mark among them) are served unchanged.
        if raw.contains("stroke-width=\"2\"") {
            assert!(
                svg.contains(&format!("stroke-width=\"{STROKE_WIDTH}\"")),
                "{path}"
            );
        }
    }
}

#[test]
fn a_filled_variant_fills_the_same_outline() {
    let outline = svg(&IconName::Star.path());
    let filled_path = filled_path(IconName::Star);
    assert!(filled_path.starts_with(FILLED_PREFIX));
    let filled = svg(&filled_path);
    assert!(outline.contains("fill=\"none\""));
    assert!(!filled.contains("fill=\"none\""));
    // The filled twin is the same outline with its fill taken (Argus
    // `assets.rs:288-297` asserts the same equality).
    assert_eq!(
        outline.replacen("fill=\"none\"", "fill=\"currentColor\"", 1),
        filled
    );
}

#[test]
fn the_listing_names_the_filled_variants_that_load() {
    let listed = Assets.list(FILLED_PREFIX).expect("listing");
    assert!(listed.contains(&filled_path(IconName::Star)));
    for path in listed {
        assert!(Assets.load(&path).expect("asset source").is_some());
    }
}
