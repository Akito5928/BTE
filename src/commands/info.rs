//! `bte info`.

use std::io::Write;

use super::{effective_config, open_input};
use crate::cli::InfoArgs;
use crate::config::store::ConfigStore;
use crate::error::BteError;
use crate::media::ffmpeg::FfmpegTools;
use crate::media::gif::load_gif;
use crate::media::probe::probe;
use crate::media::status_helpers::format_duration;
use crate::media::{MediaKind, sniff_file};

/// Prints information about the input.
pub fn run(
    args: InfoArgs,
    store: Option<&ConfigStore>,
    out: &mut dyn Write,
) -> Result<(), BteError> {
    let input = open_input(&args.input)?;
    let config = effective_config(store, &args.common)?;
    let shown = if args.input.as_os_str() == "-" {
        "(standard input)".to_owned()
    } else {
        args.input.display().to_string()
    };
    writeln!(out, "File:      {shown}")?;

    let kind = sniff_file(input.path()).map_err(|source| BteError::InputFile {
        path: args.input.clone(),
        source,
    })?;
    match kind {
        MediaKind::Image => {
            let reader = image::ImageReader::open(input.path())
                .and_then(|r| r.with_guessed_format())
                .map_err(|source| BteError::InputFile {
                    path: args.input.clone(),
                    source,
                })?;
            let format = reader.format();
            let (w, h) = reader
                .into_dimensions()
                .map_err(|source| BteError::Decode {
                    path: args.input.clone(),
                    source,
                })?;
            writeln!(out, "Type:      image")?;
            writeln!(
                out,
                "Format:    {}",
                format.map_or("unknown".into(), |f| format!("{f:?}"))
            )?;
            writeln!(out, "Size:      {w}x{h}")?;
        }
        MediaKind::Gif => {
            let gif = load_gif(input.path())?;
            let (w, h) = gif.frames[0].image.dimensions();
            writeln!(
                out,
                "Type:      gif ({})",
                if gif.is_animated() {
                    "animated"
                } else {
                    "still"
                }
            )?;
            writeln!(out, "Size:      {w}x{h}")?;
            writeln!(out, "Frames:    {}", gif.frames.len())?;
            writeln!(out, "Duration:  {}", format_duration(Some(gif.total)))?;
            let looping = match gif.loop_count {
                None => "play once".to_owned(),
                Some(0) => "forever".to_owned(),
                Some(n) => format!("{n} more time(s)"),
            };
            writeln!(out, "Loop:      {looping}")?;
        }
        MediaKind::Video => {
            let tools = FfmpegTools::locate(&config.ffmpeg, args.common.ffmpeg.as_deref())?;
            let info = probe(&tools, input.path())?;
            writeln!(out, "Type:      video")?;
            writeln!(out, "Format:    {}", info.format)?;
            writeln!(out, "Duration:  {}", format_duration(info.duration))?;
            match &info.video {
                Some(v) => {
                    writeln!(
                        out,
                        "Video:     {}, {}x{} (displayed {}x{}), {} fps{}, {}, rotation {}",
                        v.codec,
                        v.width,
                        v.height,
                        v.display_width,
                        v.display_height,
                        v.fps.map_or("?".into(), |f| format!("{f:.3}")),
                        if v.variable_frame_rate {
                            " (variable)"
                        } else {
                            ""
                        },
                        v.pix_fmt.as_deref().unwrap_or("?"),
                        v.rotation
                    )?;
                    if let Some((n, d)) = v.sar {
                        writeln!(out, "Aspect:    SAR {n}:{d}")?;
                    }
                    if let Some((n, d)) = v.time_base {
                        writeln!(out, "Time base: {n}/{d}")?;
                    }
                }
                None => writeln!(out, "Video:     none")?,
            }
            match &info.audio {
                Some(a) => writeln!(
                    out,
                    "Audio:     {}, {} Hz, {} ch",
                    a.codec,
                    a.sample_rate.map_or("?".into(), |v| v.to_string()),
                    a.channels.map_or("?".into(), |v| v.to_string())
                )?,
                None => writeln!(out, "Audio:     none")?,
            }
        }
    }
    Ok(())
}
