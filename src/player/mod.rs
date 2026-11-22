//! The interactive player: terminal session, input, scheduling, drawing.
//!
//! One loop on the calling thread handles key input, the master clock, frame
//! scheduling, differential drawing and the status bar. Decoding and
//! rendering run on their own threads inside the frame source, and audio on
//! the device's callback thread, so the loop only ever does cheap work and
//! stays responsive (it wakes at least every 10 ms).

pub mod audio;
pub mod clock;
pub mod controls;
pub mod gif_source;
pub mod scheduler;
pub mod source;
pub mod sync;
pub mod video_source;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event};

use crate::config::FitMode;
use crate::error::BteError;
use crate::render::RenderOptions;
use crate::render::color::ColorDepth;
use crate::terminal::backend::{CrosstermBackend, FrameWriter, SessionOptions, TerminalSession};
use crate::terminal::diff::{DiffConfig, FrameDiffer};
use crate::terminal::status::{StatusInfo, draw_line, status_text};
use crate::terminal::{CanvasSize, TerminalSize, query_terminal_size};
use audio::AudioEngine;
use clock::PlaybackState;
use controls::{Control, SeekTarget, map_key, step_speed};
use scheduler::{FrameAction, SchedulerConfig, decide};
use source::{FrameSource, LoopPolicy, RenderedFrame, SourcePoll};
use sync::{AudioLink, SyncClock};

/// Set by the signal handler (SIGINT/SIGTERM/Ctrl+Break) to request exit.
pub static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// Installs the process signal handler. Safe to call more than once.
pub fn install_signal_handler() {
    if let Err(e) = ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::SeqCst)) {
        tracing::debug!(error = %e, "signal handler was already installed");
    }
}

/// Everything configurable about a playback session.
#[derive(Debug, Clone)]
pub struct PlayOptions {
    /// Render settings (the canvas is recomputed from the terminal).
    pub render: RenderOptions,
    /// Colour depth for output.
    pub depth: ColorDepth,
    /// Reserve and draw a status bar.
    pub status_bar: bool,
    /// Reserve the status row for statistics even without a status bar.
    pub show_stats: bool,
    /// Allow dropping late frames.
    pub frame_skip: bool,
    /// Presentation rate cap.
    pub max_fps: Option<f64>,
    /// Loop forever (overrides the media's own loop count).
    pub loop_forever: bool,
    /// Start position in seconds.
    pub start: f64,
    /// Playback speed.
    pub speed: f64,
    /// Volume 0.0..=1.0.
    pub volume: f64,
    /// Start muted.
    pub muted: bool,
    /// Terminal session setup.
    pub session: SessionOptions,
    /// Delay before a terminal resize is acted upon.
    pub resize_debounce: Duration,
    /// Fixed canvas width requested by the user.
    pub fixed_width: Option<u16>,
    /// Fixed canvas height requested by the user.
    pub fixed_height: Option<u16>,
    /// Allow a fixed canvas larger than the terminal.
    pub force_size: bool,
    /// Differential rendering thresholds.
    pub diff: DiffConfig,
}

/// Measured (not estimated) playback statistics.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderStats {
    /// Frames decoded per second.
    pub decode_fps: f64,
    /// Frames rendered per second.
    pub render_fps: f64,
    /// Frames shown per second.
    pub present_fps: f64,
    /// Frames shown in total.
    pub presented: u64,
    /// Frames dropped in total.
    pub dropped: u64,
    /// Lateness of the last frame in milliseconds (negative = early).
    pub frame_delay_ms: f64,
    /// Terminal writes so far.
    pub terminal_writes: u64,
    /// Bytes written per second.
    pub bytes_per_sec: f64,
    /// Cells changed in the last frame.
    pub changed_cells: usize,
}

struct RateMeter {
    since: Instant,
    last: u64,
    rate: f64,
}

impl RateMeter {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            last: 0,
            rate: 0.0,
        }
    }

    fn update(&mut self, now: Instant, count: u64) -> f64 {
        let dt = now.duration_since(self.since).as_secs_f64();
        if dt >= 1.0 {
            self.rate = count.saturating_sub(self.last) as f64 / dt;
            self.since = now;
            self.last = count;
        }
        self.rate
    }
}

#[derive(Debug, Clone, Copy)]
struct LoopState {
    forever: bool,
    remaining: u32,
}

impl LoopState {
    fn new(policy: LoopPolicy, force_forever: bool) -> Self {
        match (force_forever, policy) {
            (true, _) | (_, LoopPolicy::Forever) => Self {
                forever: true,
                remaining: 0,
            },
            (_, LoopPolicy::Times(n)) => Self {
                forever: false,
                remaining: n,
            },
            (_, LoopPolicy::Once) => Self {
                forever: false,
                remaining: 0,
            },
        }
    }

    /// Consumes one repetition; `false` when playback should end.
    fn restart(&mut self) -> bool {
        if self.forever {
            true
        } else if self.remaining > 0 {
            self.remaining -= 1;
            true
        } else {
            false
        }
    }
}

const STATUS_INTERVAL: Duration = Duration::from_millis(250);

struct Player<'a> {
    source: &'a mut dyn FrameSource,
    opts: PlayOptions,
    sync: SyncClock,
    differ: FrameDiffer,
    writer: FrameWriter,
    terminal: TerminalSize,
    canvas: CanvasSize,
    status_rows: u16,
    pending: VecDeque<RenderedFrame>,
    starting: bool,
    user_paused: bool,
    ended: bool,
    loops: LoopState,
    show_info: bool,
    show_stats: bool,
    volume: f64,
    muted: bool,
    fit: FitMode,
    resize_at: Option<Instant>,
    last_presented: Option<f64>,
    stats: RenderStats,
    decode_meter: RateMeter,
    render_meter: RateMeter,
    present_meter: RateMeter,
    bytes_meter: RateMeter,
    status_dirty: bool,
    last_status: Instant,
    duration: Option<f64>,
}

/// Runs an interactive playback session until the media ends or the user quits.
pub fn play(
    source: &mut dyn FrameSource,
    options: PlayOptions,
    audio: Option<AudioEngine>,
) -> Result<(), BteError> {
    let alternate = options.session.alternate_screen;
    let session = TerminalSession::start(options.session)?;
    let result = Player::new(source, options, audio).and_then(|mut p| {
        let r = p.run();
        p.source.stop();
        if !alternate {
            // Leave the shell prompt below the last frame.
            let below = format!("\x1b[{};1H\r\n", p.terminal.rows);
            let _ = p.writer.write_frame(&below);
        }
        r
    });
    drop(session);
    result
}

impl<'a> Player<'a> {
    fn new(
        source: &'a mut dyn FrameSource,
        opts: PlayOptions,
        audio: Option<AudioEngine>,
    ) -> Result<Self, BteError> {
        let link = match (audio, source.audio_track()) {
            (Some(engine), Some((tools, path))) => Some(AudioLink {
                engine,
                tools,
                path,
            }),
            _ => None,
        };
        let sync = SyncClock::new(opts.start, opts.speed, link);
        sync.set_volume(opts.volume);
        sync.set_muted(opts.muted);
        let status_rows = u16::from(opts.status_bar || opts.show_stats);
        let loops = LoopState::new(source.loop_policy(), opts.loop_forever);
        let duration = source.duration();
        let mut player = Player {
            differ: FrameDiffer::new(opts.depth, opts.diff),
            writer: FrameWriter::default(),
            terminal: TerminalSize { cols: 1, rows: 1 },
            canvas: CanvasSize { cols: 1, rows: 1 },
            status_rows,
            pending: VecDeque::new(),
            starting: true,
            user_paused: false,
            ended: false,
            loops,
            show_info: false,
            show_stats: opts.show_stats,
            volume: opts.volume,
            muted: opts.muted,
            fit: opts.render.fit,
            resize_at: None,
            last_presented: None,
            stats: RenderStats::default(),
            decode_meter: RateMeter::new(),
            render_meter: RateMeter::new(),
            present_meter: RateMeter::new(),
            bytes_meter: RateMeter::new(),
            status_dirty: true,
            last_status: Instant::now(),
            duration,
            opts,
            sync,
            source,
        };
        player.update_layout()?;
        let start = player.opts.start;
        player.reposition(start)?;
        Ok(player)
    }

    fn update_layout(&mut self) -> Result<bool, BteError> {
        let terminal = query_terminal_size(&CrosstermBackend)?;
        let mut canvas = terminal.layout(self.status_rows).canvas;
        let clamp = |wanted: Option<u16>, avail: u16, force: bool| match wanted {
            Some(w) if force => w,
            Some(w) => w.min(avail),
            None => avail,
        };
        canvas.cols = clamp(self.opts.fixed_width, canvas.cols, self.opts.force_size).max(1);
        canvas.rows = clamp(self.opts.fixed_height, canvas.rows, self.opts.force_size).max(1);
        let changed = canvas != self.canvas || terminal != self.terminal;
        self.terminal = terminal;
        self.canvas = canvas;
        Ok(changed)
    }

    fn render_options(&self) -> RenderOptions {
        RenderOptions {
            canvas: self.canvas,
            fit: self.fit,
            ..self.opts.render
        }
    }

    /// Restarts decoding (and audio) at `position`; the first frame that
    /// arrives is shown immediately and then the clock resumes.
    fn reposition(&mut self, position: f64) -> Result<(), BteError> {
        self.pending.clear();
        self.ended = false;
        self.starting = true;
        self.last_presented = None;
        self.sync.reposition(position);
        let options = self.render_options();
        self.source.start(position, &options)
    }

    fn apply_pause(&mut self) {
        if self.user_paused {
            self.sync.pause();
        } else if !self.starting {
            self.sync.play();
        }
        self.status_dirty = true;
    }

    fn handle_control(&mut self, control: Control) -> Result<bool, BteError> {
        match control {
            Control::Quit => return Ok(true),
            Control::TogglePause => {
                self.user_paused = !self.user_paused;
                self.apply_pause();
            }
            Control::Seek(target) => {
                let now = self.sync.position();
                let mut pos = match target {
                    SeekTarget::By(d) => now + d,
                    SeekTarget::Start => 0.0,
                    SeekTarget::End => match self.duration {
                        Some(d) => d - 1.0,
                        None => return Ok(false),
                    },
                };
                if let Some(d) = self.duration {
                    pos = pos.min((d - 0.1).max(0.0));
                }
                self.reposition(pos.max(0.0))?;
            }
            Control::Volume(delta) => {
                self.volume = (self.volume + delta).clamp(0.0, 1.0);
                self.sync.set_volume(self.volume);
                self.status_dirty = true;
            }
            Control::ToggleMute => {
                self.muted = !self.muted;
                self.sync.set_muted(self.muted);
                self.status_dirty = true;
            }
            Control::SpeedStep(step) => {
                let speed = step_speed(self.sync.speed(), step);
                self.sync.set_speed(speed);
                self.status_dirty = true;
            }
            Control::SpeedReset => {
                self.sync.set_speed(1.0);
                self.status_dirty = true;
            }
            Control::ToggleLoop => {
                self.loops.forever = !self.loops.forever;
                self.loops.remaining = 0;
                self.status_dirty = true;
            }
            Control::ToggleInfo if self.status_rows > 0 => {
                self.show_info = !self.show_info;
                self.show_stats = false;
                self.status_dirty = true;
            }
            Control::ToggleStats if self.status_rows > 0 => {
                self.show_stats = !self.show_stats;
                self.show_info = false;
                self.status_dirty = true;
            }
            Control::ToggleInfo | Control::ToggleStats => {}
            Control::Redraw => {
                self.differ.invalidate();
                self.status_dirty = true;
            }
            Control::CycleFit => {
                self.fit = match self.fit {
                    FitMode::Contain => FitMode::Cover,
                    FitMode::Cover => FitMode::Fill,
                    FitMode::Fill => FitMode::Contain,
                };
                self.differ.invalidate();
                let pos = self.sync.position();
                self.reposition(pos)?;
            }
        }
        Ok(false)
    }

    fn apply_resize(&mut self) -> Result<(), BteError> {
        if self.update_layout()? {
            tracing::debug!(canvas = ?self.canvas, "terminal resized");
            self.differ.invalidate();
            self.status_dirty = true;
            let pos = self.sync.position();
            self.reposition(pos)?;
        }
        Ok(())
    }

    fn status_line(&mut self, now: Instant) -> Option<String> {
        if self.status_rows == 0 {
            return None;
        }
        let due = self.status_dirty || now.duration_since(self.last_status) >= STATUS_INTERVAL;
        if !due {
            return None;
        }
        self.status_dirty = false;
        self.last_status = now;

        let counters = self.source.counters();
        self.stats.decode_fps = self
            .decode_meter
            .update(now, counters.decoded.load(Ordering::Relaxed));
        self.stats.render_fps = self
            .render_meter
            .update(now, counters.rendered.load(Ordering::Relaxed));
        self.stats.present_fps = self.present_meter.update(now, self.stats.presented);
        self.stats.bytes_per_sec = self.bytes_meter.update(now, self.writer.bytes);
        self.stats.terminal_writes = self.writer.writes;

        let text = if self.show_info {
            self.source.describe()
        } else if self.show_stats {
            self.stats_text()
        } else {
            let position = match self.duration {
                Some(d) => self.sync.position().min(d),
                None => self.sync.position(),
            };
            status_text(&StatusInfo {
                paused: self.user_paused
                    || self.sync.state() == PlaybackState::Paused && !self.starting,
                position,
                duration: self.duration,
                fps: self.stats.present_fps,
                speed: self.sync.speed(),
                volume: self.volume,
                muted: self.muted,
                canvas: (self.canvas.cols, self.canvas.rows),
                color: self.opts.depth,
                looping: self.loops.forever,
            })
        };
        let row = self.terminal.rows.saturating_sub(1);
        Some(draw_line(&text, row, self.terminal.cols))
    }

    fn stats_text(&self) -> String {
        let s = &self.stats;
        // Measured values first so they survive truncation on narrow terminals.
        format!(
            "DEC {:.1} REN {:.1} OUT {:.1} | shown {} drop {} | late {:.0}ms | wr {} {:.0}K/s | chg {} | {:?} {} {}x{}",
            s.decode_fps,
            s.render_fps,
            s.present_fps,
            s.presented,
            s.dropped,
            s.frame_delay_ms,
            s.terminal_writes,
            s.bytes_per_sec / 1024.0,
            s.changed_cells,
            self.opts.render.mode,
            self.opts.depth.label(),
            self.canvas.cols,
            self.canvas.rows,
        )
    }

    fn present(&mut self, frame: &RenderedFrame, position: f64) -> Result<(), BteError> {
        let fc = u16::try_from(frame.cells.cols()).unwrap_or(u16::MAX);
        let fr = u16::try_from(frame.cells.rows()).unwrap_or(u16::MAX);
        self.differ.set_origin((
            self.canvas.cols.saturating_sub(fc) / 2,
            self.canvas.rows.saturating_sub(fr) / 2,
        ));
        let mut out = String::new();
        let result = self.differ.render(&frame.cells, &mut out);
        self.stats.changed_cells = result.changed_cells;
        self.stats.presented += 1;
        self.stats.frame_delay_ms = (position - frame.time) * 1000.0;
        self.last_presented = Some(frame.time);
        if let Some(status) = self.status_line(Instant::now()) {
            out.push_str(&status);
        }
        self.writer.write_frame(&out)?;
        Ok(())
    }

    fn fill_pending(&mut self) -> Result<(), BteError> {
        while self.pending.len() < 2 && !self.ended {
            match self.source.poll()? {
                SourcePoll::Frame(f) => self.pending.push_back(f),
                SourcePoll::Pending => break,
                SourcePoll::Ended => self.ended = true,
            }
        }
        Ok(())
    }

    fn run(&mut self) -> Result<(), BteError> {
        let scheduler = SchedulerConfig {
            frame_skip: self.opts.frame_skip,
            max_fps: self.opts.max_fps,
        };
        let idle = Duration::from_millis(10);

        loop {
            if INTERRUPTED.load(Ordering::SeqCst) {
                return Ok(());
            }
            let mut timeout = idle;

            // 1. Frames from the source.
            self.fill_pending()?;

            // 2. First frame after a (re)start: show it, then let time run.
            if self.starting
                && let Some(frame) = self.pending.pop_front()
            {
                let pos = self.sync.position();
                self.present(&frame, pos)?;
                self.starting = false;
                if !self.user_paused {
                    self.sync.play();
                }
            } else if !self.starting && self.sync.state() == PlaybackState::Playing {
                // 3. Scheduling against the master clock.
                let position = self.sync.position();
                while let Some(front) = self.pending.front() {
                    let next = self.pending.get(1).map(|f| f.time);
                    match decide(
                        front.time,
                        position,
                        self.sync.speed(),
                        next,
                        self.last_presented,
                        &scheduler,
                    ) {
                        FrameAction::Drop => {
                            self.pending.pop_front();
                            self.stats.dropped += 1;
                            self.fill_pending()?;
                        }
                        FrameAction::Wait(d) => {
                            timeout = d.min(idle);
                            break;
                        }
                        FrameAction::Present => {
                            if let Some(frame) = self.pending.pop_front() {
                                self.present(&frame, position)?;
                            }
                            timeout = Duration::ZERO;
                            break;
                        }
                    }
                }
            }

            // 4. End of media (wait until the clock reaches the duration).
            if self.ended && self.pending.is_empty() && !self.starting {
                let now_pos = self.sync.position();
                let finished = self.duration.is_none_or(|d| now_pos >= d - 0.001);
                if finished && self.sync.state() == PlaybackState::Playing {
                    if self.loops.restart() {
                        self.reposition(0.0)?;
                    } else {
                        self.sync.end();
                        return Ok(());
                    }
                }
            }

            // 5. Status bar without a new frame (paused, or between frames).
            if let Some(status) = self.status_line(Instant::now()) {
                self.writer.write_frame(&status)?;
            }

            // 6. Input / resize; this is also the loop's sleep.
            let mut wait = timeout;
            while event::poll(wait).map_err(|e| BteError::TerminalInit(e.to_string()))? {
                wait = Duration::ZERO;
                match event::read().map_err(|e| BteError::TerminalInit(e.to_string()))? {
                    Event::Key(key) => {
                        if let Some(control) = map_key(key)
                            && self.handle_control(control)?
                        {
                            return Ok(());
                        }
                    }
                    Event::Resize(..) => self.resize_at = Some(Instant::now()),
                    _ => {}
                }
            }
            if let Some(t) = self.resize_at
                && t.elapsed() >= self.opts.resize_debounce
            {
                self.resize_at = None;
                self.apply_resize()?;
            }
        }
    }
}
