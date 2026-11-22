//! `bte play` (and the `bte <INPUT>` shorthand).

use std::io::Write;
use std::time::Duration;

use super::{
    color_depth, effective_config, open_input, output_canvas, print_frame, render_options, warn,
    warn_dither,
};
use crate::cli::{CommonArgs, PlayArgs};
use crate::config::Config;
use crate::config::store::ConfigStore;
use crate::error::BteError;
use crate::media::ffmpeg::FfmpegTools;
use crate::media::gif::{GifAnimation, load_gif};
use crate::media::image::{flatten_alpha, load_image};
use crate::media::probe::probe;
use crate::media::{MediaKind, sniff_file};
use crate::player::audio::AudioEngine;
use crate::player::gif_source::GifSource;
use crate::player::source::FrameSource;
use crate::player::video_source::VideoSource;
use crate::player::{PlayOptions, install_signal_handler, play};
use crate::render::{render_rgb, render_still};
use crate::terminal::CanvasSize;
use crate::terminal::backend::SessionOptions;
use crate::terminal::diff::DiffConfig;
use crate::terminal::restore::install_panic_hook;

/// Plays the input: still images are printed, animations and videos are
/// played interactively.
pub fn run(
    args: PlayArgs,
    store: Option<&ConfigStore>,
    out: &mut dyn Write,
) -> Result<(), BteError> {
    let common = &args.common;
    let input = open_input(&args.input)?;
    let config = effective_config(store, common)?;
    tracing::debug!(?config, "effective configuration");

    let kind = sniff_file(input.path()).map_err(|source| BteError::InputFile {
        path: args.input.clone(),
        source,
    })?;
    match kind {
        MediaKind::Image => {
            let image = load_image(input.path())?;
            print_still(common, &config, out, |o| render_still(&image, o))
        }
        MediaKind::Gif => {
            let gif = load_gif(input.path())?;
            if gif.is_animated() {
                play_gif(gif, &args, &config)
            } else {
                print_still(common, &config, out, |o| {
                    let flat = flatten_alpha(&gif.frames[0].image, o.background);
                    render_rgb(&flat, o)
                })
            }
        }
        MediaKind::Video => play_video(input.path(), &args, &config),
    }
}

fn print_still(
    common: &CommonArgs,
    config: &Config,
    out: &mut dyn Write,
    render: impl FnOnce(&crate::render::RenderOptions) -> crate::render::frame::CellFrame,
) -> Result<(), BteError> {
    let canvas = output_canvas(common, 0);
    let options = render_options(config, canvas, common);
    warn_dither(common, config, false);
    let frame = render(&options);
    print_frame(&frame, canvas, color_depth(config), out)
}

fn play_gif(gif: GifAnimation, args: &PlayArgs, config: &Config) -> Result<(), BteError> {
    let label = args.input.display().to_string();
    let mut source = GifSource::new(gif, label);
    interactive(&mut source, args, config)
}

fn play_video(path: &std::path::Path, args: &PlayArgs, config: &Config) -> Result<(), BteError> {
    let tools = FfmpegTools::locate(&config.ffmpeg, args.common.ffmpeg.as_deref())?;
    let info = probe(&tools, path)?;
    let mut source = VideoSource::new(tools, path.to_path_buf(), info)?;
    interactive(&mut source, args, config)
}

fn interactive(
    source: &mut dyn FrameSource,
    args: &PlayArgs,
    config: &Config,
) -> Result<(), BteError> {
    let common = &args.common;
    warn_dither(common, config, true);

    let muted = common.muted;
    let audio = if config.player.audio && source.audio_track().is_some() {
        match AudioEngine::new(config.player.volume, muted) {
            Ok(engine) => Some(engine),
            Err(e) if common.strict => return Err(e),
            Err(e) => {
                warn(common, &format!("{e}; continuing without audio"));
                None
            }
        }
    } else {
        None
    };

    let options = PlayOptions {
        render: render_options(config, CanvasSize { cols: 1, rows: 1 }, common),
        depth: color_depth(config),
        status_bar: config.player.status_bar,
        show_stats: common.stats,
        frame_skip: config.player.frame_skip,
        max_fps: common.fps,
        loop_forever: config.player.loop_playback,
        start: common.start.unwrap_or(0.0),
        speed: config.player.speed,
        volume: config.player.volume,
        muted,
        session: SessionOptions {
            alternate_screen: config.terminal.alternate_screen,
            hide_cursor: config.terminal.hide_cursor,
        },
        resize_debounce: Duration::from_millis(u64::from(config.terminal.resize_debounce_ms)),
        fixed_width: common.width,
        fixed_height: common.height,
        force_size: common.force_size,
        diff: DiffConfig::default(),
    };
    install_signal_handler();
    install_panic_hook();
    play(source, options, audio)
}
