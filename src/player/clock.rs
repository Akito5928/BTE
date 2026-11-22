//! Monotonic playback clock.
//!
//! Media time advances with `Instant` (never the wall clock) scaled by the
//! playback speed, and can be paused, seeked and re-timed. All methods take
//! the "now" instant explicitly so behaviour is deterministic in tests.

use std::time::Instant;

/// Playback state shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    /// Time is advancing.
    Playing,
    /// Time is frozen.
    Paused,
    /// Playback reached the end.
    Ended,
}

/// A pausable, seekable, speed-adjustable clock.
#[derive(Debug, Clone)]
pub struct PlaybackClock {
    base_media: f64,
    base_instant: Instant,
    speed: f64,
    state: PlaybackState,
}

impl PlaybackClock {
    /// A paused clock at `position` seconds.
    pub fn new(position: f64, speed: f64, now: Instant) -> Self {
        Self {
            base_media: position,
            base_instant: now,
            speed,
            state: PlaybackState::Paused,
        }
    }

    /// Current state.
    pub fn state(&self) -> PlaybackState {
        self.state
    }

    /// Current speed multiplier.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Media time at `now`.
    pub fn position_at(&self, now: Instant) -> f64 {
        match self.state {
            PlaybackState::Playing => {
                let elapsed = now
                    .saturating_duration_since(self.base_instant)
                    .as_secs_f64();
                self.base_media + elapsed * self.speed
            }
            _ => self.base_media,
        }
    }

    fn rebase(&mut self, now: Instant) {
        self.base_media = self.position_at(now);
        self.base_instant = now;
    }

    /// Starts or resumes.
    pub fn play_at(&mut self, now: Instant) {
        if self.state != PlaybackState::Playing {
            self.base_instant = now;
            self.state = PlaybackState::Playing;
        }
    }

    /// Freezes time.
    pub fn pause_at(&mut self, now: Instant) {
        if self.state == PlaybackState::Playing {
            self.rebase(now);
        }
        self.state = PlaybackState::Paused;
    }

    /// Marks the clock as ended (time stops where it is).
    pub fn end_at(&mut self, now: Instant) {
        self.pause_at(now);
        self.state = PlaybackState::Ended;
    }

    /// Jumps to `position`, keeping the play/pause state.
    pub fn seek_at(&mut self, position: f64, now: Instant) {
        self.base_media = position.max(0.0);
        self.base_instant = now;
        if self.state == PlaybackState::Ended {
            self.state = PlaybackState::Paused;
        }
    }

    /// Changes speed without a jump in media time.
    pub fn set_speed_at(&mut self, speed: f64, now: Instant) {
        self.rebase(now);
        self.speed = speed;
    }
}
