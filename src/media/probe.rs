//! FFprobe metadata extraction.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

use super::ffmpeg::FfmpegTools;
use super::{AudioInfo, MediaInfo, VideoInfo};
use crate::error::BteError;

/// Runs FFprobe on `path` and parses its JSON output.
pub fn probe(tools: &FfmpegTools, path: &Path) -> Result<MediaInfo, BteError> {
    let output = Command::new(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .map_err(|e| BteError::Ffmpeg(format!("could not run ffprobe: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::debug!(%stderr, "ffprobe failed");
        return Err(BteError::UnsupportedFormat {
            path: path.to_path_buf(),
        });
    }
    parse_probe_json(&String::from_utf8_lossy(&output.stdout))
}

/// Parses `ffprobe -print_format json -show_format -show_streams` output.
pub fn parse_probe_json(text: &str) -> Result<MediaInfo, BteError> {
    let root: Value = serde_json::from_str(text)
        .map_err(|e| BteError::Ffmpeg(format!("unreadable ffprobe output: {e}")))?;
    let streams = root["streams"].as_array().cloned().unwrap_or_default();

    let video = streams
        .iter()
        .find(|s| {
            s["codec_type"] == "video"
                && s["disposition"]["attached_pic"].as_i64().unwrap_or(0) == 0
        })
        .and_then(parse_video);
    let audio = streams
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .map(parse_audio);

    let format = root["format"]["format_name"]
        .as_str()
        .unwrap_or("unknown")
        .to_owned();
    let duration = parse_f64(&root["format"]["duration"])
        .or_else(|| video.as_ref().and_then(|v| v.duration))
        .or_else(|| audio.as_ref().and_then(|a| a.duration));

    Ok(MediaInfo {
        format,
        duration,
        video,
        audio,
    })
}

fn parse_f64(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
    .filter(|d: &f64| d.is_finite() && *d >= 0.0)
}

fn parse_u32(v: &Value) -> Option<u32> {
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

/// Parses `"30000/1001"`-style rationals into `(num, den)`; zero
/// denominators and `0/0` are rejected.
pub fn parse_rational(text: &str, sep: char) -> Option<(u32, u32)> {
    let (a, b) = text.split_once(sep)?;
    let (a, b): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a > 0 && b > 0).then_some((a, b))
}

fn rational_to_f64(r: (u32, u32)) -> f64 {
    f64::from(r.0) / f64::from(r.1)
}

fn parse_video(s: &Value) -> Option<VideoInfo> {
    let width = parse_u32(&s["width"])?;
    let height = parse_u32(&s["height"])?;
    let avg = s["avg_frame_rate"]
        .as_str()
        .and_then(|t| parse_rational(t, '/'));
    let real = s["r_frame_rate"]
        .as_str()
        .and_then(|t| parse_rational(t, '/'));
    let fps = avg.or(real).map(rational_to_f64);
    let variable_frame_rate = match (avg, real) {
        (Some(a), Some(r)) => (rational_to_f64(a) - rational_to_f64(r)).abs() > 0.5,
        _ => false,
    };

    let rotation = s["side_data_list"]
        .as_array()
        .and_then(|list| list.iter().find_map(|d| d["rotation"].as_f64()))
        .or_else(|| s["tags"]["rotate"].as_str().and_then(|r| r.parse().ok()))
        .map_or(0, |deg: f64| (deg.round() as i64).rem_euclid(360) as u32);

    let sar = s["sample_aspect_ratio"]
        .as_str()
        .and_then(|t| parse_rational(t, ':'));
    let dar = s["display_aspect_ratio"]
        .as_str()
        .and_then(|t| parse_rational(t, ':'));

    let (mut dw, dh) = match sar {
        Some((n, d)) if n != d => (
            (f64::from(width) * f64::from(n) / f64::from(d))
                .round()
                .max(1.0) as u32,
            height,
        ),
        _ => (width, height),
    };
    let mut dh = dh;
    if rotation == 90 || rotation == 270 {
        std::mem::swap(&mut dw, &mut dh);
    }

    Some(VideoInfo {
        width,
        height,
        display_width: dw,
        display_height: dh,
        codec: s["codec_name"].as_str().unwrap_or("unknown").to_owned(),
        pix_fmt: s["pix_fmt"].as_str().map(str::to_owned),
        fps,
        variable_frame_rate,
        rotation,
        sar,
        dar,
        time_base: s["time_base"].as_str().and_then(|t| parse_rational(t, '/')),
        duration: parse_f64(&s["duration"]),
    })
}

fn parse_audio(s: &Value) -> AudioInfo {
    AudioInfo {
        codec: s["codec_name"].as_str().unwrap_or("unknown").to_owned(),
        sample_rate: parse_u32(&s["sample_rate"]),
        channels: parse_u32(&s["channels"]),
        duration: parse_f64(&s["duration"]),
    }
}
