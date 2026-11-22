//! Audio output.
//!
//! FFmpeg decodes the audio track to 16-bit PCM at the device's sample rate
//! and channel count; a `cpal` output stream plays it. The number of samples
//! the device has consumed (minus the device latency) is the audio clock,
//! which is the master clock for A/V sync.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, OutputCallbackInfo, Sample, SampleFormat, StreamConfig};

use crate::error::BteError;
use crate::media::ffmpeg::{AudioDecoder, FfmpegTools};

struct Source {
    rx: Option<Receiver<Vec<i16>>>,
    current: Vec<i16>,
    pos: usize,
    /// Frames (per-channel samples) handed to the device since the source began.
    consumed: u64,
}

struct Shared {
    source: Mutex<Source>,
    paused: AtomicBool,
    finished: AtomicBool,
    muted: AtomicBool,
    volume_bits: AtomicU32,
    latency_us: AtomicU64,
    base_bits: AtomicU64,
    speed_bits: AtomicU64,
    sample_rate: u32,
    channels: u16,
}

impl Shared {
    fn fill<T: Sample + FromSample<f32>>(&self, out: &mut [T], info: &OutputCallbackInfo) {
        let ts = info.timestamp();
        let latency = ts.playback.saturating_duration_since(ts.callback);
        self.latency_us.store(
            latency.as_micros().min(u128::from(u64::MAX)) as u64,
            Ordering::Relaxed,
        );

        let silence = T::from_sample(0.0f32);
        let Ok(mut src) = self.source.lock() else {
            out.fill(silence);
            return;
        };
        if self.paused.load(Ordering::Relaxed) {
            out.fill(silence);
            return;
        }
        let gain = if self.muted.load(Ordering::Relaxed) {
            0.0
        } else {
            f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
        };
        let channels = usize::from(self.channels).max(1);
        let mut written = 0usize;
        while written < out.len() {
            if src.pos >= src.current.len() {
                let next = match src.rx.as_ref().map(Receiver::try_recv) {
                    Some(Ok(chunk)) => Some(chunk),
                    Some(Err(TryRecvError::Disconnected)) | None => {
                        self.finished.store(true, Ordering::Relaxed);
                        None
                    }
                    Some(Err(TryRecvError::Empty)) => None,
                };
                match next {
                    Some(chunk) => {
                        src.current = chunk;
                        src.pos = 0;
                        continue;
                    }
                    None => break,
                }
            }
            let take = (out.len() - written).min(src.current.len() - src.pos);
            for i in 0..take {
                let s = f32::from(src.current[src.pos + i]) / 32768.0 * gain;
                out[written + i] = T::from_sample(s);
            }
            src.pos += take;
            written += take;
            src.consumed += (take / channels) as u64;
        }
        out[written..].fill(silence);
    }
}

/// Plays decoded audio and exposes the audio clock.
pub struct AudioEngine {
    shared: Arc<Shared>,
    _stream: cpal::Stream,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    device_name: String,
}

impl std::fmt::Debug for AudioEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioEngine")
            .field("device", &self.device_name)
            .finish()
    }
}

/// Description of the default output device, for diagnostics.
pub fn describe_default_device() -> Result<String, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no default audio output device".to_owned())?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let name = device
        .id()
        .map(|i| i.to_string())
        .unwrap_or_else(|_| "unknown".into());
    Ok(format!(
        "{name} ({} Hz, {} ch, {})",
        config.sample_rate(),
        config.channels(),
        config.sample_format()
    ))
}

impl AudioEngine {
    /// Opens the default output device.
    pub fn new(volume: f64, muted: bool) -> Result<Self, BteError> {
        let init =
            |what: &str, e: &dyn std::fmt::Display| BteError::AudioInit(format!("{what}: {e}"));
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| BteError::AudioInit("no default audio output device".to_owned()))?;
        let supported = device
            .default_output_config()
            .map_err(|e| init("cannot query the output format", &e))?;
        let config: StreamConfig = supported.into();
        let shared = Arc::new(Shared {
            source: Mutex::new(Source {
                rx: None,
                current: Vec::new(),
                pos: 0,
                consumed: 0,
            }),
            paused: AtomicBool::new(true),
            finished: AtomicBool::new(true),
            muted: AtomicBool::new(muted),
            volume_bits: AtomicU32::new((volume as f32).to_bits()),
            latency_us: AtomicU64::new(0),
            base_bits: AtomicU64::new(0f64.to_bits()),
            speed_bits: AtomicU64::new(1f64.to_bits()),
            sample_rate: config.sample_rate,
            channels: config.channels,
        });

        let err_fn = |e: cpal::Error| tracing::warn!(error = %e, "audio stream error");
        macro_rules! build {
            ($t:ty) => {{
                let s = Arc::clone(&shared);
                device.build_output_stream(
                    config.clone(),
                    move |data: &mut [$t], info: &OutputCallbackInfo| s.fill(data, info),
                    err_fn,
                    None,
                )
            }};
        }
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build!(f32),
            SampleFormat::I16 => build!(i16),
            SampleFormat::U16 => build!(u16),
            other => {
                return Err(BteError::AudioInit(format!(
                    "unsupported device sample format {other}"
                )));
            }
        }
        .map_err(|e| init("cannot open the output stream", &e))?;
        stream
            .play()
            .map_err(|e| init("cannot start the output stream", &e))?;

        let device_name = device.id().map(|i| i.to_string()).unwrap_or_default();
        Ok(Self {
            shared,
            _stream: stream,
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
            device_name,
        })
    }

    /// Name of the output device.
    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    /// Pauses or resumes output (the clock stops while paused).
    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }

    /// Sets the volume (0.0..=1.0).
    pub fn set_volume(&self, volume: f64) {
        self.shared
            .volume_bits
            .store((volume.clamp(0.0, 1.0) as f32).to_bits(), Ordering::Relaxed);
    }

    /// Mutes or unmutes.
    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }

    /// Whether the current source has been played to its end.
    pub fn is_finished(&self) -> bool {
        self.shared.finished.load(Ordering::Relaxed)
    }

    /// Audio clock: media time of the sample currently being heard.
    pub fn position(&self) -> f64 {
        let consumed = self
            .shared
            .source
            .lock()
            .map(|s| s.consumed)
            .unwrap_or_default();
        let base = f64::from_bits(self.shared.base_bits.load(Ordering::Relaxed));
        let speed = f64::from_bits(self.shared.speed_bits.load(Ordering::Relaxed));
        let latency = self.shared.latency_us.load(Ordering::Relaxed) as f64 / 1e6;
        let played = (consumed as f64 / f64::from(self.shared.sample_rate) - latency).max(0.0);
        base + played * speed
    }

    fn stop_worker(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }

    /// Starts decoding `path` from `start` at `speed`, replacing any current
    /// source. Output stays in whatever paused state it was in.
    pub fn start_source(
        &mut self,
        tools: &FfmpegTools,
        path: &std::path::Path,
        start: f64,
        speed: f64,
    ) {
        self.stop_worker();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Arc::clone(&stop);
        let (tx, rx) = mpsc::sync_channel::<Vec<i16>>(8);
        if let Ok(mut src) = self.shared.source.lock() {
            src.rx = Some(rx);
            src.current.clear();
            src.pos = 0;
            src.consumed = 0;
        }
        self.shared
            .base_bits
            .store(start.to_bits(), Ordering::Relaxed);
        self.shared
            .speed_bits
            .store(speed.to_bits(), Ordering::Relaxed);
        self.shared.finished.store(false, Ordering::Relaxed);

        let tools = tools.clone();
        let path = path.to_path_buf();
        let (rate, channels) = (self.shared.sample_rate, self.shared.channels);
        self.worker = Some(std::thread::spawn(move || {
            let mut decoder = match AudioDecoder::spawn(&tools, &path, start, speed, rate, channels)
            {
                Ok(d) => d,
                Err(e) => {
                    tracing::warn!(error = %e, "audio decoding could not start");
                    return;
                }
            };
            let mut bytes = vec![0u8; 16384];
            let mut carry: Option<u8> = None;
            while !stop.load(Ordering::Relaxed) {
                let n = match decoder.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let mut data = Vec::with_capacity(n + 1);
                data.extend(carry.take());
                data.extend_from_slice(&bytes[..n]);
                if data.len() % 2 == 1 {
                    carry = data.pop();
                }
                let mut chunk: Vec<i16> = data
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]))
                    .collect();
                loop {
                    match tx.try_send(chunk) {
                        Ok(()) => break,
                        Err(TrySendError::Full(back)) => {
                            if stop.load(Ordering::Relaxed) {
                                return;
                            }
                            chunk = back;
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(TrySendError::Disconnected(_)) => return,
                    }
                }
            }
        }));
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop_worker();
    }
}
