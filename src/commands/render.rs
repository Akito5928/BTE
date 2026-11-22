//! `bte render`: draw one frame to stdout.

use std::io::Write;

use image::RgbImage;

use super::{
    color_depth, effective_config, open_input, output_canvas, print_frame, render_options,
};
use crate::cli::RenderArgs;
use crate::config::store::ConfigStore;
use crate::error::BteError;
use crate::media::ffmpeg::{FfmpegTools, VideoRequest, extract_frame};
use crate::media::gif::load_gif;
use crate::media::image::{flatten_alpha, load_image};
use crate::media::probe::probe;
use crate::media::{MediaKind, sniff_file};
use crate::player::video_source::scale_params;
use crate::render::frame::CellFrame;
use crate::render::{RenderOptions, render_dots, render_rgb, render_still};

/// Renders the frame selected by `args` and writes it to `out`.
pub fn run(
    args: RenderArgs,
    store: Option<&ConfigStore>,
    out: &mut dyn Write,
) -> Result<(), BteError> {
    let input = open_input(&args.input)?;
    let config = effective_config(store, &args.common)?;
    tracing::debug!(?config, "effective configuration");
    let canvas = output_canvas(&args.common, 0);
    let options = render_options(&config, canvas, &args.common);

    let kind = sniff_file(input.path()).map_err(|source| BteError::InputFile {
        path: args.input.clone(),
        source,
    })?;
    let frame = match kind {
        MediaKind::Image => render_still(&load_image(input.path())?, &options),
        MediaKind::Gif => {
            let gif = load_gif(input.path())?;
            let index = gif.frame_at(args.time.unwrap_or(0.0));
            let flat = flatten_alpha(&gif.frames[index].image, options.background);
            render_rgb(&flat, &options)
        }
        MediaKind::Video => render_video_frame(&args, input.path(), &config, &options)?,
    };
    print_frame(&frame, canvas, color_depth(&config), out)
}

fn render_video_frame(
    args: &RenderArgs,
    path: &std::path::Path,
    config: &crate::config::Config,
    options: &RenderOptions,
) -> Result<CellFrame, BteError> {
    let tools = FfmpegTools::locate(&config.ffmpeg, args.common.ffmpeg.as_deref())?;
    let info = probe(&tools, path)?;
    let video = info
        .video
        .ok_or_else(|| BteError::Ffmpeg("the file has no video stream".to_owned()))?;
    let sp = scale_params(&video, options);
    let frame = extract_frame(
        &tools,
        &VideoRequest {
            path,
            start: args.time.unwrap_or(0.0),
            width: sp.width,
            height: sp.height,
            filter: options.scale_filter,
            fallback_fps: video.fps.unwrap_or(30.0),
            cover: sp.cover,
            apply_sar: sp.apply_sar,
        },
    )?;
    let img = RgbImage::from_raw(frame.width, frame.height, frame.rgb)
        .ok_or_else(|| BteError::Ffmpeg("decoded frame has the wrong size".to_owned()))?;
    Ok(render_dots(&img, options))
}
