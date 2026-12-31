//! Binary responses share the captured bytes. Only an explicit Save As
//! writes them to disk. Preview decoding never changes the saved payload.

use image::{Frame, ImageFormat, ImageReader, Limits};
use std::io::{self, Cursor};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
pub struct ResponseFile {
    bytes: Arc<[u8]>,
    format: Option<ImageFormat>,
}

pub struct Preview {
    pub width: u32,
    pub height: u32,
    pub frame: Frame,
}

impl ResponseFile {
    pub(super) fn new(bytes: Arc<[u8]>) -> Self {
        Self {
            format: image::guess_format(&bytes).ok(),
            bytes,
        }
    }

    pub fn is_image(&self) -> bool {
        self.format.is_some()
    }

    pub fn suggested_name(&self, id: u64) -> String {
        // Never use untrusted response filenames or URLs in the dialog.
        let ext = match self.format {
            Some(format) => format.extensions_str().first().copied().unwrap_or("bin"),
            None if self.bytes.starts_with(b"%PDF-") => "pdf",
            None if self.bytes.starts_with(b"PK\x03\x04") => "zip",
            None => "bin",
        };
        format!("response-{id}.{ext}")
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        std::fs::write(path, &self.bytes)
    }

    // Decode a single frame and bound the preview texture even for large
    // originals. Unsupported or corrupt images are still downloadable.
    pub fn preview(&self) -> Option<Preview> {
        let mut reader = ImageReader::with_format(Cursor::new(&self.bytes), self.format?);
        let mut limits = Limits::default();
        limits.max_image_width = Some(16_384);
        limits.max_image_height = Some(16_384);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader.decode().ok()?;
        let (width, height) = (decoded.width(), decoded.height());
        let mut pixels = if width.max(height) > 1600 {
            decoded.thumbnail(1600, 1600).into_rgba8()
        } else {
            decoded.into_rgba8()
        };
        // GPUI's native render image uses BGRA.
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Some(Preview {
            width,
            height,
            frame: Frame::new(pixels),
        })
    }
}
