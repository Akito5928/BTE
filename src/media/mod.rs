//! Media loading and probing: still images, GIF animations and video (via
//! external FFmpeg / FFprobe processes).

#[cfg(feature = "cli")]
pub mod ffmpeg;
pub mod gif;
pub mod image;
#[cfg(feature = "cli")]
pub mod probe;
#[cfg(feature = "cli")]
pub mod stdin;

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Timestamp of a frame. FFmpeg's raw PTS and time base are kept when known;
/// `seconds` is always filled and is what playback uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTimestamp {
    /// Presentation time in seconds.
    pub seconds: f64,
    /// Raw presentation timestamp in `time_base` units, if known.
    pub pts: Option<i64>,
    /// Time base as `(numerator, denominator)`, if known.
    pub time_base: Option<(u32, u32)>,
}

impl FrameTimestamp {
    /// A timestamp known only in seconds.
    pub fn from_seconds(seconds: f64) -> Self {
        Self {
            seconds,
            pts: None,
            time_base: None,
        }
    }
}

/// One decoded video frame: tightly packed RGB24.
#[derive(Debug, Clone)]
pub struct DecodedFrame {
    /// When the frame is to be shown.
    pub timestamp: FrameTimestamp,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

/// Video stream properties.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    /// Coded width.
    pub width: u32,
    /// Coded height.
    pub height: u32,
    /// Width as displayed (rotation and sample aspect ratio applied).
    pub display_width: u32,
    /// Height as displayed.
    pub display_height: u32,
    /// Codec name, e.g. `h264`.
    pub codec: String,
    /// Pixel format, e.g. `yuv420p`.
    pub pix_fmt: Option<String>,
    /// Average frame rate.
    pub fps: Option<f64>,
    /// Whether the frame rate looks variable.
    pub variable_frame_rate: bool,
    /// Rotation in degrees (0, 90, 180, 270).
    pub rotation: u32,
    /// Sample aspect ratio.
    pub sar: Option<(u32, u32)>,
    /// Display aspect ratio as reported.
    pub dar: Option<(u32, u32)>,
    /// Stream time base.
    pub time_base: Option<(u32, u32)>,
    /// Stream duration in seconds.
    pub duration: Option<f64>,
}

/// Audio stream properties.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioInfo {
    /// Codec name, e.g. `aac`.
    pub codec: String,
    /// Sample rate in Hz.
    pub sample_rate: Option<u32>,
    /// Channel count.
    pub channels: Option<u32>,
    /// Stream duration in seconds.
    pub duration: Option<f64>,
}

/// What a probed file contains.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    /// Container format name(s).
    pub format: String,
    /// Total duration in seconds, if known.
    pub duration: Option<f64>,
    /// First video stream.
    pub video: Option<VideoInfo>,
    /// First audio stream.
    pub audio: Option<AudioInfo>,
}

/// Broad kind of an input, decided from its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    /// Still image handled in-process.
    Image,
    /// GIF (animated or not) handled in-process.
    Gif,
    /// Anything else; FFmpeg decides.
    Video,
}

/// Classifies `header` (the first bytes of a file).
pub fn sniff_bytes(header: &[u8]) -> MediaKind {
    if header.starts_with(b"GIF8") {
        MediaKind::Gif
    } else if header.starts_with(b"\x89PNG\r\n\x1a\n")
        || header.starts_with(&[0xFF, 0xD8, 0xFF])
        || header.starts_with(b"BM")
        || (header.len() >= 12 && &header[..4] == b"RIFF" && &header[8..12] == b"WEBP")
    {
        MediaKind::Image
    } else {
        MediaKind::Video
    }
}

/// Classifies the file at `path` by reading its first bytes.
pub fn sniff_file(path: &Path) -> std::io::Result<MediaKind> {
    let mut header = [0u8; 16];
    let n = File::open(path)?.read(&mut header)?;
    Ok(sniff_bytes(&header[..n]))
}

/// Parses `SS`, `MM:SS` or `HH:MM:SS` (seconds may have a fraction) into
/// seconds.
pub fn parse_time(text: &str) -> Result<f64, String> {
    let bad = || format!("'{text}' is not a time; use SS, MM:SS or HH:MM:SS");
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return Err(bad());
    }
    let mut total = 0.0;
    for (i, part) in parts.iter().enumerate() {
        let is_last = i == parts.len() - 1;
        let value: f64 = if is_last {
            part.parse().map_err(|_| bad())?
        } else {
            f64::from(part.parse::<u32>().map_err(|_| bad())?)
        };
        if !value.is_finite() || value < 0.0 {
            return Err(bad());
        }
        total = total * 60.0 + value;
    }
    Ok(total)
}

/// Small formatting helpers shared by commands.
pub mod status_helpers {
    /// `HH:MM:SS.mmm (S.SSS s)`, or `unknown`.
    pub fn format_duration(seconds: Option<f64>) -> String {
        match seconds {
            Some(s) if s.is_finite() && s >= 0.0 => {
                let total = s as u64;
                format!(
                    "{:02}:{:02}:{:02} ({s:.3} s)",
                    total / 3600,
                    (total / 60) % 60,
                    total % 60
                )
            }
            _ => "unknown".to_owned(),
        }
    }
}
