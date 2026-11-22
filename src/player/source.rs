//! Frame sources: where the player gets rendered frames from.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use crate::error::BteError;
use crate::media::ffmpeg::FfmpegTools;
use crate::render::RenderOptions;
use crate::render::frame::CellFrame;

/// A frame ready to be shown.
#[derive(Debug, Clone)]
pub struct RenderedFrame {
    /// Media time at which it should appear.
    pub time: f64,
    /// The cells.
    pub cells: CellFrame,
}

/// Result of asking a source for its next frame.
#[derive(Debug)]
pub enum SourcePoll {
    /// A frame.
    Frame(RenderedFrame),
    /// Nothing yet; try again shortly.
    Pending,
    /// No more frames.
    Ended,
}

/// How often a source repeats by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopPolicy {
    /// Play once.
    Once,
    /// Repeat forever.
    Forever,
    /// Repeat this many additional times.
    Times(u32),
}

/// Shared counters filled by decode / render threads.
#[derive(Debug, Clone, Default)]
pub struct Counters {
    /// Frames decoded.
    pub decoded: Arc<AtomicU64>,
    /// Frames rendered to cells.
    pub rendered: Arc<AtomicU64>,
}

/// Something that produces timed, rendered frames.
pub trait FrameSource {
    /// Total duration in seconds, if known.
    fn duration(&self) -> Option<f64>;
    /// Natural repetition of the media.
    fn loop_policy(&self) -> LoopPolicy;
    /// (Re)starts producing frames at `position` using `options`.
    fn start(&mut self, position: f64, options: &RenderOptions) -> Result<(), BteError>;
    /// Next frame, if any.
    fn poll(&mut self) -> Result<SourcePoll, BteError>;
    /// Stops all background work.
    fn stop(&mut self);
    /// Decode / render counters.
    fn counters(&self) -> Counters;
    /// FFmpeg tools and file when the source has an audio track to play.
    fn audio_track(&self) -> Option<(FfmpegTools, PathBuf)>;
    /// One-line description for the info overlay.
    fn describe(&self) -> String;
}
