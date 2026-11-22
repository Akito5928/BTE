//! GIF animation as a frame source. Frames are rendered on demand and cached
//! per canvas configuration.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use super::source::{Counters, FrameSource, LoopPolicy, RenderedFrame, SourcePoll};
use crate::error::BteError;
use crate::media::ffmpeg::FfmpegTools;
use crate::media::gif::GifAnimation;
use crate::media::image::flatten_alpha;
use crate::render::frame::CellFrame;
use crate::render::{RenderOptions, render_rgb};

/// Plays a decoded [`GifAnimation`].
pub struct GifSource {
    animation: GifAnimation,
    options: Option<RenderOptions>,
    cache: Vec<Option<CellFrame>>,
    next: usize,
    counters: Counters,
    label: String,
}

impl GifSource {
    /// Wraps an animation; `label` is shown in the info overlay.
    pub fn new(animation: GifAnimation, label: String) -> Self {
        let n = animation.frames.len();
        Self {
            animation,
            options: None,
            cache: vec![None; n],
            next: 0,
            counters: Counters::default(),
            label,
        }
    }
}

fn same_render(a: &RenderOptions, b: &RenderOptions) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

impl FrameSource for GifSource {
    fn duration(&self) -> Option<f64> {
        Some(self.animation.total)
    }

    fn loop_policy(&self) -> LoopPolicy {
        match self.animation.loop_count {
            None => LoopPolicy::Once,
            Some(0) => LoopPolicy::Forever,
            Some(n) => LoopPolicy::Times(u32::from(n)),
        }
    }

    fn start(&mut self, position: f64, options: &RenderOptions) -> Result<(), BteError> {
        if !self
            .options
            .as_ref()
            .is_some_and(|o| same_render(o, options))
        {
            self.cache.iter_mut().for_each(|c| *c = None);
            self.options = Some(*options);
        }
        self.next = self.animation.frame_at(position);
        Ok(())
    }

    fn poll(&mut self) -> Result<SourcePoll, BteError> {
        let Some(options) = self.options else {
            return Ok(SourcePoll::Pending);
        };
        let Some(frame) = self.animation.frames.get(self.next) else {
            return Ok(SourcePoll::Ended);
        };
        let idx = self.next;
        let time = frame.start;
        if self.cache[idx].is_none() {
            let flat = flatten_alpha(&frame.image, options.background);
            self.cache[idx] = Some(render_rgb(&flat, &options));
            self.counters.decoded.fetch_add(1, Ordering::Relaxed);
            self.counters.rendered.fetch_add(1, Ordering::Relaxed);
        }
        self.next += 1;
        match &self.cache[idx] {
            Some(cells) => Ok(SourcePoll::Frame(RenderedFrame {
                time,
                cells: cells.clone(),
            })),
            None => Ok(SourcePoll::Pending),
        }
    }

    fn stop(&mut self) {}

    fn counters(&self) -> Counters {
        self.counters.clone()
    }

    fn audio_track(&self) -> Option<(FfmpegTools, PathBuf)> {
        None
    }

    fn describe(&self) -> String {
        format!(
            "{} - GIF, {} frames, {:.2}s",
            self.label,
            self.animation.frames.len(),
            self.animation.total
        )
    }
}
