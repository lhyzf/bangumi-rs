//! Decode embedded artwork through the application's asset catalog.

use bangumi_native::assets::{Assets, artwork};
use gpui_kit::AssetSource;
use gpui_kit::gpui::{Image, ImageFormat, ImageSource, Resource};

#[gpui_kit::test]
fn illustrations_decode_at_their_native_sizes(cx: &mut gpui_kit::TestAppContext) {
    use ImageFormat::{Jpeg, Png};

    let listed = Assets.list("").expect("asset listing");
    for (name, format, width, height) in [
        (artwork::WELCOME, Png, 915, 1493),
        (artwork::UNAUTHORIZED, Png, 1020, 1360),
        (artwork::EMPTY, Png, 1020, 1292),
        (artwork::NO_COVER, Png, 200, 240),
        (artwork::NO_AVATAR, Jpeg, 250, 250),
    ] {
        assert!(listed.iter().any(|path| path.as_ref() == name));
        let data = Assets.load(name).expect("asset source").expect(name);
        let image = Image::from_bytes(format, data.into_owned());
        let decoded = cx
            .update(|cx| image.to_image_data(cx.svg_renderer()))
            .expect(name);
        let size = decoded.size(0);
        assert_eq!((size.width.0, size.height.0), (width, height), "{name}");
    }
}

#[test]
fn demo_covers_are_not_embedded() {
    assert!(Assets.list("covers/").expect("asset listing").is_empty());
    // Kit can report an absent asset as either an error or an empty result.
    assert!(!matches!(Assets.load("covers/1.png"), Ok(Some(_))));
}

#[test]
fn absent_and_invalid_images_only_load_the_embedded_fallback() {
    for fallback in [artwork::NO_AVATAR, artwork::NO_COVER] {
        for source in ["", "   ", "covers/1.png", "file:///image.png", "https:///"] {
            let ImageSource::Resource(Resource::Embedded(path)) =
                artwork::picture(source, fallback)
            else {
                panic!("expected an embedded image");
            };
            assert_eq!(path.as_ref(), fallback);
        }
        // Construct the source without asking GPUI to fetch anything.
        assert!(matches!(
            artwork::picture(" https://images.example.invalid/image.png ", fallback),
            ImageSource::Custom(_)
        ));
    }
}
