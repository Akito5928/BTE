//! GIF animation loading.
//!
//! Frames come from the `image` crate's GIF decoder, which composes every
//! frame onto the logical screen (frame offsets, transparency and disposal
//! methods are applied), so each [`GifFrame`] is a full picture. Frame
//! delays are kept exactly; the loop count is read from the NETSCAPE
//! extension.

use std::io::Cursor;
use std::path::Path;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, RgbaImage};

use crate::error::BteError;

/// Total pixel memory allowed for decoded frames (1 GiB).
const MAX_FRAME_BYTES: u64 = 1 << 30;

/// One composed GIF frame.
#[derive(Debug, Clone)]
pub struct GifFrame {
    /// Full-canvas picture.
    pub image: RgbaImage,
    /// Start time in seconds.
    pub start: f64,
    /// Display time in seconds.
    pub duration: f64,
}

/// A decoded GIF.
#[derive(Debug, Clone)]
pub struct GifAnimation {
    /// Frames in display order.
    pub frames: Vec<GifFrame>,
    /// Sum of all frame durations.
    pub total: f64,
    /// `None`: no loop extension (play once). `Some(0)`: loop forever.
    /// `Some(n)`: the animation repeats `n` more times.
    pub loop_count: Option<u16>,
}

impl GifAnimation {
    /// Index of the frame shown at `time` (clamped to the last frame).
    pub fn frame_at(&self, time: f64) -> usize {
        if self.frames.len() <= 1 || time <= 0.0 {
            return 0;
        }
        self.frames
            .iter()
            .rposition(|f| f.start <= time)
            .unwrap_or_default()
    }

    /// Whether the file contains more than one frame.
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }
}

/// Reads the loop count from the NETSCAPE 2.0 application extension.
pub fn parse_loop_count(bytes: &[u8]) -> Option<u16> {
    let marker = b"NETSCAPE2.0";
    let pos = bytes.windows(marker.len()).position(|w| w == marker)?;
    let tail = bytes.get(pos + marker.len()..pos + marker.len() + 4)?;
    (tail[0] == 3 && tail[1] == 1).then(|| u16::from_le_bytes([tail[2], tail[3]]))
}

/// Converts a GIF delay (`numerator / denominator` milliseconds) to seconds.
/// Delays of 10 ms or less are shown for 100 ms, as browsers do.
pub fn delay_seconds(numer_ms: u32, denom: u32) -> f64 {
    let ms = if denom == 0 {
        0.0
    } else {
        f64::from(numer_ms) / f64::from(denom)
    };
    if ms <= 10.0 { 0.1 } else { ms / 1000.0 }
}

/// Loads a GIF file.
pub fn load_gif(path: &Path) -> Result<GifAnimation, BteError> {
    let bytes = std::fs::read(path).map_err(|source| BteError::InputFile {
        path: path.to_path_buf(),
        source,
    })?;
    decode_gif(&bytes, path)
}

/// Decodes GIF data; `path` is only used in error messages.
pub fn decode_gif(bytes: &[u8], path: &Path) -> Result<GifAnimation, BteError> {
    decode_gif_with_limit(bytes, path, MAX_FRAME_BYTES)
}

/// Like [`decode_gif`] with an explicit limit on the memory (in bytes) that
/// the decoded frames may occupy. Memory-constrained hosts such as the web
/// build use a smaller limit than the terminal player.
pub fn decode_gif_with_limit(
    bytes: &[u8],
    path: &Path,
    max_frame_bytes: u64,
) -> Result<GifAnimation, BteError> {
    let decode_error = |source| BteError::Decode {
        path: path.to_path_buf(),
        source,
    };
    let decoder = GifDecoder::new(Cursor::new(bytes)).map_err(decode_error)?;
    let mut frames = Vec::new();
    let mut start = 0.0;
    let mut used: u64 = 0;
    for frame in decoder.into_frames() {
        let frame = frame.map_err(decode_error)?;
        let (n, d) = frame.delay().numer_denom_ms();
        let duration = delay_seconds(n, d);
        let image = frame.into_buffer();
        used += u64::from(image.width()) * u64::from(image.height()) * 4;
        if used > max_frame_bytes {
            return Err(BteError::Input(format!(
                "'{}' is too large to play (decoded frames exceed {} MiB)",
                path.display(),
                max_frame_bytes >> 20
            )));
        }
        frames.push(GifFrame {
            image,
            start,
            duration,
        });
        start += duration;
    }
    if frames.is_empty() {
        return Err(BteError::Input(format!(
            "'{}' contains no frames",
            path.display()
        )));
    }
    Ok(GifAnimation {
        frames,
        total: start,
        loop_count: parse_loop_count(bytes),
    })
}
