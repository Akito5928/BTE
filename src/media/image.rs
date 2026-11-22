//! Still image loading: format detection, decoding, EXIF orientation and
//! alpha compositing.

use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, RgbImage, RgbaImage};

use crate::error::BteError;
use crate::render::color::Rgb;

fn map_decode_error(path: &Path, error: ImageError) -> BteError {
    match error {
        ImageError::Unsupported(_) => BteError::UnsupportedFormat {
            path: path.to_path_buf(),
        },
        source => BteError::Decode {
            path: path.to_path_buf(),
            source,
        },
    }
}

/// Decodes an image file to RGBA8 with the EXIF orientation applied.
///
/// The format is detected from the file contents, not the extension. For
/// animated GIFs only the first frame is returned.
pub fn load_image(path: &Path) -> Result<RgbaImage, BteError> {
    let io_error = |source| BteError::InputFile {
        path: path.to_path_buf(),
        source,
    };
    let reader = ImageReader::open(path)
        .map_err(io_error)?
        .with_guessed_format()
        .map_err(io_error)?;
    decode_reader(reader, path)
}

/// Decodes an in-memory image; `label` is only used in error messages.
pub fn load_image_from_bytes(bytes: &[u8], label: &Path) -> Result<RgbaImage, BteError> {
    let reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|source| BteError::InputFile {
            path: label.to_path_buf(),
            source,
        })?;
    decode_reader(reader, label)
}

fn decode_reader<R: std::io::BufRead + std::io::Seek>(
    reader: ImageReader<R>,
    path: &Path,
) -> Result<RgbaImage, BteError> {
    let format = reader.format().ok_or_else(|| BteError::UnsupportedFormat {
        path: path.to_path_buf(),
    })?;
    tracing::debug!(?format, path = %path.display(), "detected image format");

    let mut decoder = reader
        .into_decoder()
        .map_err(|e| map_decode_error(path, e))?;
    let orientation = decoder.orientation().unwrap_or_else(|e| {
        tracing::debug!(error = %e, "could not read EXIF orientation; assuming none");
        image::metadata::Orientation::NoTransforms
    });
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| map_decode_error(path, e))?;
    img.apply_orientation(orientation);
    Ok(img.into_rgba8())
}

/// Composites `img` over an opaque `background`, producing an RGB image.
///
/// Fully opaque pixels are copied unchanged and fully transparent pixels
/// become `background`.
pub fn flatten_alpha(img: &RgbaImage, background: Rgb) -> RgbImage {
    let blend = |fg: u8, bg: u8, alpha: u32| -> u8 {
        ((u32::from(fg) * alpha + u32::from(bg) * (255 - alpha) + 127) / 255) as u8
    };
    RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y).0;
        let a = u32::from(p[3]);
        image::Rgb([
            blend(p[0], background.r, a),
            blend(p[1], background.g, a),
            blend(p[2], background.b, a),
        ])
    })
}
