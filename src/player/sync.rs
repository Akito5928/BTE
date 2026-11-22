//! A/V synchronisation: one master clock for the whole player.
//!
//! With audio the master is the audio device clock; without audio (or after
//! the audio track has ended) it is the monotonic [`PlaybackClock`].

use std::path::PathBuf;
use std::time::Instant;

use super::audio::AudioEngine;
use super::clock::{PlaybackClock, PlaybackState};
use crate::media::ffmpeg::FfmpegTools;

/// Audio output plus what is needed to restart its decoder.
pub struct AudioLink {
    /// The output engine.
    pub engine: AudioEngine,
    /// FFmpeg paths.
    pub tools: FfmpegTools,
    /// Media file.
    pub path: PathBuf,
}

/// Largest disagreement (seconds) between audio and monotonic clock for the
/// audio clock to be believed.
pub const MAX_DRIFT: f64 = 1.0;

/// The master clock.
pub struct SyncClock {
    mono: PlaybackClock,
    audio: Option<AudioLink>,
    last_track: Instant,
}

/// How fast (seconds of correction per second) the monotonic clock may be
/// pulled towards the audio clock. Real audio devices drift by far less; a
/// runaway or stalled audio clock exceeds this and is detected as drift.
const MAX_SLEW: f64 = 0.05;

impl SyncClock {
    /// Creates a paused clock at `position`.
    pub fn new(position: f64, speed: f64, audio: Option<AudioLink>) -> Self {
        Self {
            mono: PlaybackClock::new(position, speed, Instant::now()),
            audio,
            last_track: Instant::now(),
        }
    }

    /// Whether audio drives the clock.
    pub fn has_audio(&self) -> bool {
        self.audio.is_some()
    }

    /// Audio device name, if any.
    pub fn audio_device(&self) -> Option<&str> {
        self.audio.as_ref().map(|a| a.engine.device_name())
    }

    /// Current state.
    pub fn state(&self) -> PlaybackState {
        self.mono.state()
    }

    /// Current speed.
    pub fn speed(&self) -> f64 {
        self.mono.speed()
    }

    /// Master time in seconds.
    ///
    /// The audio clock is followed while it agrees with the monotonic clock
    /// to within [`MAX_DRIFT`]; the monotonic clock is slowly steered
    /// towards it (at most 5 % rate correction).
    /// A larger disagreement means the audio clock cannot be trusted at that
    /// moment (device burst, stalled decoder), so the monotonic time is used.
    pub fn position(&mut self) -> f64 {
        let now = Instant::now();
        let mono = self.mono.position_at(now);
        if let Some(a) = &self.audio
            && self.mono.state() == PlaybackState::Playing
            && !a.engine.is_finished()
        {
            let audio = a.engine.position();
            let diff = audio - mono;
            if diff.abs() <= MAX_DRIFT {
                let dt = now.duration_since(self.last_track).as_secs_f64();
                self.last_track = now;
                let step = diff.clamp(-MAX_SLEW * dt, MAX_SLEW * dt);
                self.mono.seek_at(mono + step, now);
                return audio;
            }
            tracing::debug!(
                audio,
                mono,
                "audio clock disagrees with the monotonic clock; ignoring it"
            );
        }
        mono
    }

    /// Starts or resumes.
    pub fn play(&mut self) {
        self.mono.play_at(Instant::now());
        if let Some(a) = &self.audio {
            a.engine.set_paused(false);
        }
    }

    /// Pauses.
    pub fn pause(&mut self) {
        let pos = self.position();
        let now = Instant::now();
        self.mono.pause_at(now);
        self.mono.seek_at(pos, now);
        if let Some(a) = &self.audio {
            a.engine.set_paused(true);
        }
    }

    /// Marks the end of playback.
    pub fn end(&mut self) {
        self.mono.end_at(Instant::now());
        if let Some(a) = &self.audio {
            a.engine.set_paused(true);
        }
    }

    /// Jumps to `position` (paused state kept) and restarts the audio
    /// decoder there. Call [`SyncClock::play`] once video is ready.
    pub fn reposition(&mut self, position: f64) {
        let now = Instant::now();
        // Time stands still while the decoders restart.
        self.mono.pause_at(now);
        self.mono.seek_at(position, now);
        let speed = self.mono.speed();
        if let Some(a) = &mut self.audio {
            a.engine.set_paused(true);
            a.engine.start_source(&a.tools, &a.path, position, speed);
        }
    }

    /// Changes the speed, keeping the current position.
    pub fn set_speed(&mut self, speed: f64) {
        let pos = self.position();
        let now = Instant::now();
        self.mono.set_speed_at(speed, now);
        self.mono.seek_at(pos, now);
        if let Some(a) = &mut self.audio {
            let playing = self.mono.state() == PlaybackState::Playing;
            a.engine.set_paused(true);
            a.engine.start_source(&a.tools, &a.path, pos, speed);
            a.engine.set_paused(!playing);
        }
    }

    /// Sets the output volume.
    pub fn set_volume(&self, volume: f64) {
        if let Some(a) = &self.audio {
            a.engine.set_volume(volume);
        }
    }

    /// Mutes or unmutes.
    pub fn set_muted(&self, muted: bool) {
        if let Some(a) = &self.audio {
            a.engine.set_muted(muted);
        }
    }
}
