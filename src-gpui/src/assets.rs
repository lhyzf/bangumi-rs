//! Embedded illustrations and Lucide icons. Match the 1.875/24 stroke of Argus
//! frontend/assets.rs and expose filled variants under icons-filled/.

use gpui_kit::assets::{AllAssets, IconName};
use gpui_kit::private::anyhow::Result;
use gpui_kit::{AssetSource, SharedString};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

pub mod artwork;
mod logos;

/// Choose the smallest raster that covers the requested physical size.
pub fn logo_path(pixels: u32) -> &'static str {
    let mut path = logos::LOGOS[0].1;
    for &(size, name, _) in logos::LOGOS {
        path = name;
        if size >= pixels {
            break;
        }
    }
    path
}

/// The interface's icon stroke on the catalog's 24 px grid (Argus
/// `STROKE_WIDTH`, `assets.rs:162-167`).
pub const STROKE_WIDTH: &str = "1.875";
/// Where the filled variants are served (Argus `FILLED`, `assets.rs:165`).
pub const FILLED_PREFIX: &str = "icons-filled/";

/// Restyled SVGs by (catalog path, filled): each icon is transformed once
/// and its bytes cached (the transform is pure).
type RestyledCache = RefCell<HashMap<(String, bool), Cow<'static, [u8]>>>;

thread_local! {
    static RESTYLED: RestyledCache = RefCell::default();
}

/// The catalog SVG with the interface's stroke; filled, the same outline
/// keeps its stroke and takes `currentColor` as its fill (Argus `restyle`,
/// `assets.rs:181-193`). Icons without a stroke — the GitHub mark and the
/// solid glyphs — are served as they are (Argus `assets.rs:186`).
pub fn restyle(svg: &[u8], filled: bool) -> Vec<u8> {
    let mut svg = String::from_utf8_lossy(svg).replacen(
        "stroke-width=\"2\"",
        &format!("stroke-width=\"{STROKE_WIDTH}\""),
        1,
    );
    if filled {
        svg = svg.replacen("fill=\"none\"", "fill=\"currentColor\"", 1);
    }
    svg.into_bytes()
}

/// The asset path of `icon`'s filled variant: the same outline, filled
/// (Argus `icon_path` routes its `*FilledIcon` names to `argus/filled/`,
/// `assets.rs:169-177`).
pub fn filled_path(icon: IconName) -> SharedString {
    format!("{FILLED_PREFIX}{}", icon.path()).into()
}

/// One arrow of a number box's spin button in `color`, for a 15 × 9 px half
/// of the button at `scale`: a triangle with rounded corners, as Chromium
/// draws it there (Argus `src-gpui/src/frontend/assets.rs:199-222`, whose
/// `resources/spin-up.svg`/`spin-down.svg` carry the same geometry: a
/// 3.4 × 4 core grown by a 2 px round-joined stroke in a 15 × 9 slot). It is
/// a colour image rather than a tinted icon: icons take the text contrast
/// boost, which draws these small arrows heavier than the interface's plain
/// coverage. The rasters are cached by (direction, colour, scale).
pub fn spin_arrow(
    up: bool,
    color: gpui_kit::Hsla,
    scale: f32,
    cx: &gpui_kit::App,
) -> Option<Arc<gpui_kit::RenderImage>> {
    thread_local! {
        static ARROWS: RefCell<HashMap<(bool, u32, u32), Arc<gpui_kit::RenderImage>>> =
            RefCell::new(HashMap::new());
    }
    let rgba = gpui_kit::Rgba::from(color);
    let [r, g, b] = [rgba.r, rgba.g, rgba.b].map(|c| (c * 255.).round() as u8);
    let key = (up, u32::from_be_bytes([0, r, g, b]), scale.to_bits());
    if let Some(image) = ARROWS.with_borrow(|arrows| arrows.get(&key).cloned()) {
        return Some(image);
    }
    let outline = if up {
        "M7.2 2h.6l2.8 4H4.4Z"
    } else {
        "M7.2 8h.6l2.8-4H4.4Z"
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"15\" height=\"9\" viewBox=\"0 0 15 9\">\
         <path d=\"{outline}\" fill=\"#{r:02x}{g:02x}{b:02x}\" stroke=\"#{r:02x}{g:02x}{b:02x}\" \
         stroke-width=\"2\" stroke-linejoin=\"round\"/></svg>"
    );
    let image = cx
        .svg_renderer()
        .render_single_frame(svg.as_bytes(), scale)
        .ok()?;
    ARROWS.with_borrow_mut(|arrows| arrows.insert(key, image.clone()));
    Some(image)
}

/// The restyled bytes of one catalog icon, cached across calls.
fn restyled(icon_path: &str, filled: bool) -> Option<Cow<'static, [u8]>> {
    let key = (icon_path.to_string(), filled);
    if let Some(bytes) = RESTYLED.with(|cache| cache.borrow().get(&key).cloned()) {
        return Some(bytes);
    }
    let bytes = AllAssets
        .load(icon_path)
        .ok()?
        .map(|svg| Cow::Owned(restyle(&svg, filled)));
    if let Some(bytes) = bytes.clone() {
        RESTYLED.with(|cache| cache.borrow_mut().insert(key, bytes));
    }
    bytes
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = artwork::load(path).or_else(|| {
            logos::LOGOS
                .iter()
                .find_map(|&(_, name, bytes)| (path == name).then_some(bytes))
        }) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        let filled = path.strip_prefix(FILLED_PREFIX);
        if let Some(icon_path) = filled.or_else(|| path.strip_prefix("icons/").map(|_| path)) {
            return Ok(restyled(icon_path, filled.is_some()));
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = AllAssets.list(path)?;
        paths.extend(
            artwork::paths()
                .chain(logos::LOGOS.iter().map(|&(_, name, _)| name))
                .filter(|p| p.starts_with(path))
                .map(SharedString::from),
        );
        for icon in AllAssets.list("icons/")? {
            let filled = format!("{FILLED_PREFIX}{icon}");
            if filled.starts_with(path) {
                paths.push(filled.into());
            }
        }
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
