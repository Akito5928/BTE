//! Frame scheduling: wait for, present or drop a frame.

use std::time::Duration;

/// What to do with the frame at the head of the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameAction {
    /// Show it now.
    Present,
    /// Not due yet; check again after this (real-time) delay.
    Wait(Duration),
    /// Discard it (late, or above the FPS cap).
    Drop,
}

/// Scheduler settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SchedulerConfig {
    /// Allow dropping late frames to catch up.
    pub frame_skip: bool,
    /// Maximum presentation rate in frames per second.
    pub max_fps: Option<f64>,
}

/// Tolerance within which a frame counts as on time (seconds).
const ON_TIME: f64 = 0.001;

/// Decides the action for a frame.
///
/// * `frame_time`: media time of the frame; `position`: current master clock.
/// * `next_time`: media time of the following queued frame, if any.
/// * `last_presented`: media time of the frame shown last, if any.
/// * `speed`: playback speed (converts media time to real waiting time).
///
/// With frame skipping a due frame is dropped when the *next* frame is due
/// as well, so the display always catches up to the clock (audio wins).
pub fn decide(
    frame_time: f64,
    position: f64,
    speed: f64,
    next_time: Option<f64>,
    last_presented: Option<f64>,
    config: &SchedulerConfig,
) -> FrameAction {
    if let (Some(fps), Some(last)) = (config.max_fps, last_presented)
        && fps > 0.0
        && frame_time - last < 1.0 / fps - ON_TIME
        && frame_time >= last
    {
        return FrameAction::Drop;
    }
    let early = frame_time - position;
    if early > ON_TIME {
        let real = early / speed.max(0.01);
        return FrameAction::Wait(Duration::from_secs_f64(real));
    }
    if config.frame_skip
        && let Some(next) = next_time
        && next <= position + ON_TIME
    {
        return FrameAction::Drop;
    }
    FrameAction::Present
}
