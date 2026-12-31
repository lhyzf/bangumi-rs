//! Windows: the installed font families for the font picker, read through
//! DirectWrite (ported from Argus `src-gpui/src/system_fonts.rs`).
//!
//! Argus's list is not the shared text system's name list: `name` is the
//! family's English name (what a choice saves and asks the text system for),
//! `shown` is its name in the interface language, and families that cannot
//! show the interface (symbol fonts, or fonts without the basic Latin letters
//! and digits) are left out. `covers` says whether the family has the
//! characters the interface language writes beyond basic Latin. This is the
//! same list, order (through `fonts::sort` with the interface collation) and
//! sample-pane hint Argus shows on Windows.
//!
//! On other platforms the picker enumerates through GPUI's shared text
//! system; GPUI reports one name per family there (see
//! `frontend/pages/settings/fonts.rs`).

use bangumi_core::i18n::Locale;
use bangumi_view_logic::fonts::{self, Family};
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, HSTRING, Interface};

/// The installed families that can show interface text (`usable`), with
/// their names in `locale`. Reads every family's first regular face: some
/// hundred milliseconds on a system with many fonts, so not on the
/// interface's thread. Empty when DirectWrite fails.
pub(crate) fn installed_families(locale: Locale) -> Vec<Family> {
    let Some(collection) = system_collection(true) else {
        return Vec::new();
    };
    let sample = fonts::script_sample(locale);
    let locale = HSTRING::from(locale.tag());
    let english = HSTRING::from("en-us");
    let count = unsafe { collection.GetFontFamilyCount() };
    let mut families = Vec::with_capacity(count as usize);
    for index in 0..count {
        let Ok(family) = (unsafe { collection.GetFontFamily(index) }) else {
            continue;
        };
        let Ok(names) = (unsafe { family.GetFamilyNames() }) else {
            continue;
        };
        let Some(name) = name_in(&names, &english).or_else(|| name_at(&names, 0)) else {
            continue;
        };
        let Some(font) = regular(&family) else {
            continue;
        };
        if !usable(&font) {
            continue;
        }
        families.push(Family {
            shown: name_in(&names, &locale).unwrap_or_else(|| name.clone()),
            name,
            monospaced: monospaced(&font),
            covers: has_all(&font, sample),
        });
    }
    families
}

/// Check the chosen face itself, before DirectWrite substitutes missing glyphs.
pub(crate) fn family_coverage(name: &str, sample: &str) -> Option<(bool, bool)> {
    let collection = system_collection(false)?;
    let (mut index, mut exists) = (0, BOOL(0));
    unsafe { collection.FindFamilyName(&HSTRING::from(name), &mut index, &mut exists) }.ok()?;
    if !exists.as_bool() {
        return None;
    }
    let family = unsafe { collection.GetFontFamily(index) }.ok()?;
    let font = regular(&family)?;
    Some((usable(&font), has_all(&font, sample)))
}

/// The system font collection; `fresh` looks again for fonts installed since
/// it was last read.
fn system_collection(fresh: bool) -> Option<IDWriteFontCollection1> {
    let read = || -> windows::core::Result<Option<IDWriteFontCollection1>> {
        unsafe {
            let factory: IDWriteFactory3 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut collection = None;
            factory.GetSystemFontCollection(false, &mut collection, fresh)?;
            Ok(collection)
        }
    };
    read().ok().flatten()
}

fn regular(family: &IDWriteFontFamily) -> Option<IDWriteFont> {
    unsafe {
        family.GetFirstMatchingFont(
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
        )
    }
    .ok()
}

/// Neither a symbol font (Wingdings, Marlett) nor one without Basic Latin
/// letters and digits (icon fonts that map private-use characters, fonts for
/// a single other script): the interface writes figures and units in them in
/// every language.
fn usable(font: &IDWriteFont) -> bool {
    !unsafe { font.IsSymbolFont() }.as_bool() && has_all(font, fonts::LATIN_SAMPLE)
}

fn has_all(font: &IDWriteFont, text: &str) -> bool {
    text.chars()
        .all(|c| unsafe { font.HasCharacter(c as u32) }.is_ok_and(|has| has.as_bool()))
}

/// Declared fixed-pitch, or its narrow and wide Latin letters and a digit
/// have one advance: fonts that pair Latin with double-width CJK characters
/// are not declared fixed-pitch, yet set code in columns.
fn monospaced(font: &IDWriteFont) -> bool {
    if font
        .cast::<IDWriteFont1>()
        .is_ok_and(|font| unsafe { font.IsMonospacedFont() }.as_bool())
    {
        return true;
    }
    let Ok(face) = (unsafe { font.CreateFontFace() }) else {
        return false;
    };
    let codepoints = ['i', 'M', '0', 'W'].map(|c| c as u32);
    let mut glyphs = [0u16; 4];
    let mut metrics = [DWRITE_GLYPH_METRICS::default(); 4];
    unsafe {
        face.GetGlyphIndices(codepoints.as_ptr(), 4, glyphs.as_mut_ptr())
            .and_then(|()| {
                face.GetDesignGlyphMetrics(glyphs.as_ptr(), 4, metrics.as_mut_ptr(), false)
            })
    }
    .is_ok()
        && glyphs.iter().all(|glyph| *glyph != 0)
        && metrics[0].advanceWidth != 0
        && metrics
            .iter()
            .all(|m| m.advanceWidth == metrics[0].advanceWidth)
}

/// The family's name in `locale`, if it has one.
fn name_in(names: &IDWriteLocalizedStrings, locale: &HSTRING) -> Option<String> {
    let (mut index, mut exists) = (0, BOOL(0));
    unsafe { names.FindLocaleName(locale, &mut index, &mut exists) }.ok()?;
    exists.as_bool().then(|| name_at(names, index)).flatten()
}

fn name_at(names: &IDWriteLocalizedStrings, index: u32) -> Option<String> {
    let length = unsafe { names.GetStringLength(index) }.ok()? as usize;
    let mut buffer = vec![0u16; length + 1];
    unsafe { names.GetString(index, &mut buffer) }.ok()?;
    let name = String::from_utf16_lossy(&buffer[..length]);
    (!name.trim().is_empty()).then_some(name)
}
