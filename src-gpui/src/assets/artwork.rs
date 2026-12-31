//! Embedded page illustrations. See NOTICE for credits.

use gpui_kit::gpui::{ImageAssetLoader, ImageSource, ImgResourceLoader, Resource};
use gpui_kit::http_client::http::Uri;
use std::sync::Arc;

macro_rules! illustrations {
    ($($name:ident => $file:literal),+ $(,)?) => {
        $(pub const $name: &str = $file;)+
        const IMAGES: &[(&str, &[u8])] = &[
            $(($name, include_bytes!(concat!("../../../resources/", $file))),)+
        ];
    };
}

illustrations! {
    WELCOME => "welcome.png",
    UNAUTHORIZED => "err_401.png",
    EMPTY => "empty.png",
    NO_COVER => "err_404.png",
    NO_AVATAR => "akkarin.jpg",
}

pub(super) fn paths() -> impl Iterator<Item = &'static str> {
    IMAGES.iter().map(|&(path, _)| path)
}

pub(super) fn load(path: &str) -> Option<&'static [u8]> {
    IMAGES
        .iter()
        .find_map(|&(name, bytes)| (name == path).then_some(bytes))
}

/// A single GPUI image source keeps the placeholder out of the final image's
/// transparent pixels. Both resources use GPUI's shared image cache.
pub fn picture(source: &str, fallback: &'static str) -> ImageSource {
    let source = source.trim();
    let placeholder = Resource::Embedded(fallback.into());
    let Ok(uri) = source.parse::<Uri>() else {
        return ImageSource::Resource(placeholder);
    };
    if !matches!(uri.scheme_str(), Some("http" | "https")) || uri.host().is_none_or(str::is_empty) {
        return ImageSource::Resource(placeholder);
    }
    let remote = Resource::Uri(source.to_owned().into());
    ImageSource::Custom(Arc::new(move |window, cx| {
        // Remote errors can contain the request URL and response body. Use
        // GPUI's loader directly without its diagnostic logging wrapper.
        match window.use_asset::<ImageAssetLoader>(&remote, cx) {
            ready @ Some(Ok(_)) => ready,
            Some(Err(_)) | None => window.use_asset::<ImgResourceLoader>(&placeholder, cx),
        }
    }))
}
