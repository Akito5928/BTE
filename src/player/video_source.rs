//! Video as a frame source: FFmpeg decode thread -> render thread -> queue.
//!
//! Both queues are bounded (3 decoded frames, 2 rendered frames), so a slow
//! consumer stalls the decoder instead of exhausting memory. Stopping sets a
//! flag, drops the receiving end and joins the threads; FFmpeg children are
//! killed when their guards drop.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use image::RgbImage;

use super::source::{Counters, FrameSource, LoopPolicy, RenderedFrame, SourcePoll};
use crate::config::FitMode;
use crate::error::BteError;
use crate::media::ffmpeg::{FfmpegTools, VideoDecoder, VideoRequest};
use crate::media::{DecodedFrame, MediaInfo, VideoInfo};
use crate::render::resize::plan_placement;
use crate::render::{RenderOptions, render_dots};

/// Capacity of the decoded-frame queue.
pub const DECODED_QUEUE: usize = 3;
/// Capacity of the rendered-frame queue.
pub const RENDERED_QUEUE: usize = 2;

/// How FFmpeg must scale a video for the given render options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScaleParams {
    /// Output width in dots.
    pub width: u32,
    /// Output height in dots.
    pub height: u32,
    /// Fill and crop instead of fitting inside.
    pub cover: bool,
    /// Non-square pixels: apply the sample aspect ratio first.
    pub apply_sar: bool,
}

/// Computes the FFmpeg scaling for `video` on the canvas in `options`.
pub fn scale_params(video: &VideoInfo, options: &RenderOptions) -> ScaleParams {
    let placement = plan_placement(
        video.display_width,
        video.display_height,
        options.canvas,
        options.cell_aspect,
        options.fit,
    );
    ScaleParams {
        width: placement.dots_w,
        height: placement.dots_h,
        cover: options.fit == FitMode::Cover,
        apply_sar: video.sar.is_some_and(|(n, d)| n != d),
    }
}

struct Pipeline {
    stop: Arc<AtomicBool>,
    rx: Receiver<RenderedFrame>,
    threads: Vec<JoinHandle<()>>,
    error: Arc<Mutex<Option<BteError>>>,
}

/// Plays a video file through FFmpeg.
pub struct VideoSource {
    tools: FfmpegTools,
    path: PathBuf,
    info: MediaInfo,
    video: VideoInfo,
    pipeline: Option<Pipeline>,
    counters: Counters,
}

impl VideoSource {
    /// Creates a source for a probed file that has a video stream.
    pub fn new(tools: FfmpegTools, path: PathBuf, info: MediaInfo) -> Result<Self, BteError> {
        let video = info
            .video
            .clone()
            .ok_or_else(|| BteError::Ffmpeg("the file has no video stream".to_owned()))?;
        Ok(Self {
            tools,
            path,
            info,
            video,
            pipeline: None,
            counters: Counters::default(),
        })
    }

    fn shut_down(&mut self) {
        if let Some(mut p) = self.pipeline.take() {
            p.stop.store(true, Ordering::Relaxed);
            drop(p.rx);
            for t in p.threads.drain(..) {
                let _ = t.join();
            }
        }
    }
}

/// Sends `value`, waiting while the queue is full, unless `stop` is set.
fn send_blocking<T>(tx: &SyncSender<T>, mut value: T, stop: &AtomicBool) -> bool {
    loop {
        match tx.try_send(value) {
            Ok(()) => return true,
            Err(TrySendError::Full(back)) => {
                if stop.load(Ordering::Relaxed) {
                    return false;
                }
                value = back;
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(TrySendError::Disconnected(_)) => return false,
        }
    }
}

fn to_image(frame: DecodedFrame) -> Option<(f64, RgbImage)> {
    let t = frame.timestamp.seconds;
    RgbImage::from_raw(frame.width, frame.height, frame.rgb).map(|i| (t, i))
}

impl FrameSource for VideoSource {
    fn duration(&self) -> Option<f64> {
        self.info.duration
    }

    fn loop_policy(&self) -> LoopPolicy {
        LoopPolicy::Once
    }

    fn start(&mut self, position: f64, options: &RenderOptions) -> Result<(), BteError> {
        self.shut_down();

        let sp = scale_params(&self.video, options);
        let fallback_fps = self.video.fps.unwrap_or(30.0);
        let stop = Arc::new(AtomicBool::new(false));
        let error: Arc<Mutex<Option<BteError>>> = Arc::default();

        let (dec_tx, dec_rx) = mpsc::sync_channel::<DecodedFrame>(DECODED_QUEUE);
        let (out_tx, out_rx) = mpsc::sync_channel::<RenderedFrame>(RENDERED_QUEUE);

        let decode_thread = {
            let (tools, path, filter) =
                (self.tools.clone(), self.path.clone(), options.scale_filter);
            let (stop, error) = (Arc::clone(&stop), Arc::clone(&error));
            let decoded: Arc<AtomicU64> = Arc::clone(&self.counters.decoded);
            std::thread::spawn(move || {
                let request = VideoRequest {
                    path: &path,
                    start: position,
                    width: sp.width,
                    height: sp.height,
                    filter,
                    fallback_fps,
                    cover: sp.cover,
                    apply_sar: sp.apply_sar,
                };
                let mut decoder = match VideoDecoder::spawn(&tools, &request) {
                    Ok(d) => d,
                    Err(e) => {
                        *error.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
                        return;
                    }
                };
                while !stop.load(Ordering::Relaxed) {
                    match decoder.next_frame() {
                        Ok(Some(frame)) => {
                            decoded.fetch_add(1, Ordering::Relaxed);
                            if !send_blocking(&dec_tx, frame, &stop) {
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            if !stop.load(Ordering::Relaxed) {
                                *error.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
                            }
                            break;
                        }
                    }
                }
            })
        };

        let render_thread = {
            let stop = Arc::clone(&stop);
            let options = *options;
            let rendered = Arc::clone(&self.counters.rendered);
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match dec_rx.recv_timeout(Duration::from_millis(20)) {
                        Ok(frame) => {
                            let Some((time, img)) = to_image(frame) else {
                                continue;
                            };
                            let cells = render_dots(&img, &options);
                            rendered.fetch_add(1, Ordering::Relaxed);
                            if !send_blocking(&out_tx, RenderedFrame { time, cells }, &stop) {
                                break;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
        };

        self.pipeline = Some(Pipeline {
            stop,
            rx: out_rx,
            threads: vec![decode_thread, render_thread],
            error,
        });
        Ok(())
    }

    fn poll(&mut self) -> Result<SourcePoll, BteError> {
        let Some(p) = &self.pipeline else {
            return Ok(SourcePoll::Ended);
        };
        match p.rx.try_recv() {
            Ok(frame) => Ok(SourcePoll::Frame(frame)),
            Err(TryRecvError::Empty) => {
                match p.error.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    Some(e) => Err(e),
                    None => Ok(SourcePoll::Pending),
                }
            }
            Err(TryRecvError::Disconnected) => {
                match p.error.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    Some(e) => Err(e),
                    None => Ok(SourcePoll::Ended),
                }
            }
        }
    }

    fn stop(&mut self) {
        self.shut_down();
    }

    fn counters(&self) -> Counters {
        self.counters.clone()
    }

    fn audio_track(&self) -> Option<(FfmpegTools, PathBuf)> {
        self.info
            .audio
            .as_ref()
            .map(|_| (self.tools.clone(), self.path.clone()))
    }

    fn describe(&self) -> String {
        let name = self
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let audio = self
            .info
            .audio
            .as_ref()
            .map_or("no audio".to_owned(), |a| format!("audio {}", a.codec));
        format!(
            "{name} - {} {}x{} {} fps{}, {audio}",
            self.video.codec,
            self.video.width,
            self.video.height,
            self.video.fps.map_or("?".to_owned(), |f| format!("{f:.2}")),
            if self.video.variable_frame_rate {
                " (VFR)"
            } else {
                ""
            },
        )
    }
}

impl Drop for VideoSource {
    fn drop(&mut self) {
        self.shut_down();
    }
}
