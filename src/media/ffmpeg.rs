//! FFmpeg / FFprobe as external processes.
//!
//! FFmpeg is never linked: it is started as a child process that writes raw
//! video (RGB24) or raw audio (signed 16-bit PCM) to its standard output.
//! Its log output goes to standard error, which is read on a separate thread
//! (video frame timestamps are taken from the `showinfo` filter log).

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{DecodedFrame, FrameTimestamp};
use crate::config::{FfmpegConfig, ScaleFilter};
use crate::error::BteError;

/// Paths of the FFmpeg tools to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegTools {
    /// `ffmpeg` executable.
    pub ffmpeg: PathBuf,
    /// `ffprobe` executable.
    pub ffprobe: PathBuf,
}

/// Installation advice for the current operating system.
pub fn install_hint() -> String {
    let how = if cfg!(windows) {
        "winget install Gyan.FFmpeg   (or download from https://ffmpeg.org/download.html)"
    } else if cfg!(target_os = "macos") {
        "brew install ffmpeg"
    } else {
        "sudo apt install ffmpeg   (Debian/Ubuntu)  /  sudo dnf install ffmpeg   (Fedora)"
    };
    format!(
        "Install FFmpeg, for example: {how}\n\
         or point BTE at it with --ffmpeg <PATH> or `bte config set ffmpeg.path <PATH>`."
    )
}

/// Runs `<tool> -version` and returns its first output line.
pub fn tool_version(tool: &Path) -> Result<String, String> {
    let output = Command::new(tool)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("exited with {}", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_owned())
}

fn ffprobe_beside(ffmpeg: &Path) -> PathBuf {
    let sibling = ffmpeg
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .and_then(|dir| {
            let name = ffmpeg.file_name()?.to_string_lossy().into_owned();
            name.starts_with("ffmpeg")
                .then(|| dir.join(name.replacen("ffmpeg", "ffprobe", 1)))
        });
    sibling.unwrap_or_else(|| PathBuf::from("ffprobe"))
}

impl FfmpegTools {
    /// Finds working FFmpeg and FFprobe executables.
    ///
    /// Order for ffmpeg: `--ffmpeg`, then `ffmpeg.path` from the config, then
    /// `ffmpeg` on `PATH`. FFprobe: `ffmpeg.ffprobe_path`, then next to the
    /// chosen ffmpeg, then `ffprobe` on `PATH`.
    pub fn locate(config: &FfmpegConfig, cli_ffmpeg: Option<&Path>) -> Result<Self, BteError> {
        let ffmpeg = cli_ffmpeg
            .map(Path::to_path_buf)
            .or_else(|| (!config.path.is_empty()).then(|| PathBuf::from(&config.path)))
            .unwrap_or_else(|| PathBuf::from("ffmpeg"));
        let ffprobe = if config.ffprobe_path.is_empty() {
            ffprobe_beside(&ffmpeg)
        } else {
            PathBuf::from(&config.ffprobe_path)
        };
        for (name, path) in [("ffmpeg", &ffmpeg), ("ffprobe", &ffprobe)] {
            if let Err(detail) = tool_version(path) {
                return Err(BteError::FfmpegNotFound {
                    tool: if name == "ffmpeg" {
                        "ffmpeg"
                    } else {
                        "ffprobe"
                    },
                    detail: format!("could not run '{}': {detail}", path.display()),
                    hint: install_hint(),
                });
            }
        }
        Ok(Self { ffmpeg, ffprobe })
    }
}

/// A child process that is killed and reaped when dropped.
#[derive(Debug)]
pub struct ChildGuard {
    child: Child,
}

impl ChildGuard {
    /// Waits for the process to finish.
    pub fn wait(&mut self) -> io::Result<std::process::ExitStatus> {
        self.child.wait()
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn scale_flag(filter: ScaleFilter) -> &'static str {
    match filter {
        ScaleFilter::Lanczos3 => "lanczos",
        ScaleFilter::Triangle => "bilinear",
        ScaleFilter::Nearest => "neighbor",
    }
}

type Tail = Arc<Mutex<VecDeque<String>>>;

fn spawn_stderr_reader(
    stderr: impl Read + Send + 'static,
    pts_tx: Option<mpsc::Sender<f64>>,
) -> Tail {
    let tail: Tail = Arc::default();
    let sink = Arc::clone(&tail);
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let line = String::from_utf8_lossy(&buf);
            if let Some(tx) = &pts_tx
                && let Some(value) = parse_showinfo_pts(&line)
            {
                let _ = tx.send(value);
                continue;
            }
            if let Ok(mut q) = sink.lock() {
                if q.len() >= 20 {
                    q.pop_front();
                }
                q.push_back(line.trim_end().to_owned());
            }
        }
    });
    tail
}

/// Extracts `pts_time` from a `showinfo` log line (`NaN` for `N/A`).
pub fn parse_showinfo_pts(line: &str) -> Option<f64> {
    let rest = line.split("pts_time:").nth(1)?;
    let token = rest.split_whitespace().next()?;
    Some(token.parse().unwrap_or(f64::NAN))
}

fn tail_text(tail: &Tail) -> String {
    tail.lock()
        .map(|q| q.iter().cloned().collect::<Vec<_>>().join("\n"))
        .unwrap_or_default()
}

/// Parameters of a video decode.
#[derive(Debug, Clone)]
pub struct VideoRequest<'a> {
    /// Input file.
    pub path: &'a Path,
    /// Start position in seconds.
    pub start: f64,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Scaling filter.
    pub filter: ScaleFilter,
    /// Frame rate used for timestamps when FFmpeg reports none.
    pub fallback_fps: f64,
    /// Fill the output completely, cropping the overflow (cover fit).
    pub cover: bool,
    /// Apply the sample aspect ratio before scaling (non-square pixels).
    pub apply_sar: bool,
}

/// Streams raw RGB24 frames from an FFmpeg child process.
#[derive(Debug)]
pub struct VideoDecoder {
    child: ChildGuard,
    stdout: ChildStdout,
    pts_rx: Receiver<f64>,
    tail: Tail,
    frame_len: usize,
    width: u32,
    height: u32,
    start: f64,
    fallback_fps: f64,
    frames: u64,
}

impl VideoDecoder {
    /// Starts FFmpeg.
    pub fn spawn(tools: &FfmpegTools, req: &VideoRequest<'_>) -> Result<Self, BteError> {
        let flag = scale_flag(req.filter);
        let mut filter = String::new();
        if req.apply_sar {
            filter.push_str("scale=iw*sar:ih,setsar=1,");
        }
        if req.cover {
            filter.push_str(&format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase:flags={flag},crop={w}:{h}",
                w = req.width,
                h = req.height
            ));
        } else {
            filter.push_str(&format!("scale={}:{}:flags={flag}", req.width, req.height));
        }
        filter.push_str(",showinfo");
        let mut cmd = Command::new(&tools.ffmpeg);
        cmd.args(["-nostdin", "-hide_banner", "-nostats", "-loglevel", "info"]);
        if req.start > 0.0 {
            cmd.arg("-ss").arg(format!("{:.3}", req.start));
        }
        cmd.arg("-i")
            .arg(req.path)
            .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf"])
            .arg(filter)
            .args([
                "-pix_fmt",
                "rgb24",
                "-fps_mode",
                "passthrough",
                "-f",
                "rawvideo",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| BteError::FfmpegNotFound {
            tool: "ffmpeg",
            detail: format!("could not start '{}': {e}", tools.ffmpeg.display()),
            hint: install_hint(),
        })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| BteError::Ffmpeg("no stdout".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| BteError::Ffmpeg("no stderr".into()))?;
        let (pts_tx, pts_rx) = mpsc::channel();
        let tail = spawn_stderr_reader(stderr, Some(pts_tx));
        Ok(Self {
            child: ChildGuard { child },
            stdout,
            pts_rx,
            tail,
            frame_len: req.width as usize * req.height as usize * 3,
            width: req.width,
            height: req.height,
            start: req.start,
            fallback_fps: req.fallback_fps.max(1.0),
            frames: 0,
        })
    }

    /// Reads the next complete frame; `Ok(None)` at the end of the stream.
    /// A trailing partial frame is discarded, never returned.
    pub fn next_frame(&mut self) -> Result<Option<DecodedFrame>, BteError> {
        let mut buf = vec![0u8; self.frame_len];
        let mut filled = 0;
        while filled < self.frame_len {
            match self.stdout.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(BteError::Ffmpeg(format!("reading video failed: {e}"))),
            }
        }
        if filled < self.frame_len {
            if filled > 0 {
                tracing::debug!(filled, "discarding incomplete trailing frame");
            }
            let status = self.child.wait();
            let failed = status.map(|s| !s.success()).unwrap_or(true);
            if failed && self.frames == 0 {
                // Give the stderr reader a moment to collect the message.
                std::thread::sleep(Duration::from_millis(50));
                return Err(BteError::Ffmpeg(tail_text(&self.tail)));
            }
            return Ok(None);
        }
        let index = self.frames;
        self.frames += 1;
        let pts = match self.pts_rx.recv_timeout(Duration::from_millis(300)) {
            Ok(v) if v.is_finite() => Some(v),
            _ => None,
        };
        let seconds = match pts {
            Some(p) => self.start + p,
            None => self.start + index as f64 / self.fallback_fps,
        };
        Ok(Some(DecodedFrame {
            timestamp: FrameTimestamp::from_seconds(seconds),
            width: self.width,
            height: self.height,
            rgb: buf,
        }))
    }
}

/// Decodes the single frame at `time`.
pub fn extract_frame(
    tools: &FfmpegTools,
    req: &VideoRequest<'_>,
) -> Result<DecodedFrame, BteError> {
    let mut decoder = VideoDecoder::spawn(tools, req)?;
    decoder.next_frame()?.ok_or_else(|| {
        BteError::Ffmpeg(format!(
            "no video frame could be decoded at {:.3}s (is the time past the end?)",
            req.start
        ))
    })
}

/// `atempo` filter chain for a playback speed (each `atempo` instance only
/// accepts 0.5..=2.0). Returns `None` for normal speed.
pub fn atempo_chain(speed: f64) -> Option<String> {
    if (speed - 1.0).abs() < 1e-9 {
        return None;
    }
    let mut parts = Vec::new();
    let mut remaining = speed;
    while remaining < 0.5 {
        parts.push("atempo=0.5".to_owned());
        remaining /= 0.5;
    }
    while remaining > 2.0 {
        parts.push("atempo=2.0".to_owned());
        remaining /= 2.0;
    }
    parts.push(format!("atempo={remaining:.4}"));
    Some(parts.join(","))
}

/// Streams signed 16-bit little-endian PCM from an FFmpeg child process.
#[derive(Debug)]
pub struct AudioDecoder {
    _child: ChildGuard,
    stdout: ChildStdout,
}

impl AudioDecoder {
    /// Starts decoding the audio of `path` from `start`, resampled to
    /// `sample_rate` Hz and `channels` channels, at `speed`.
    pub fn spawn(
        tools: &FfmpegTools,
        path: &Path,
        start: f64,
        speed: f64,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Self, BteError> {
        let mut cmd = Command::new(&tools.ffmpeg);
        cmd.args(["-nostdin", "-hide_banner", "-nostats", "-loglevel", "error"]);
        if start > 0.0 {
            cmd.arg("-ss").arg(format!("{start:.3}"));
        }
        cmd.arg("-i")
            .arg(path)
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn"]);
        if let Some(chain) = atempo_chain(speed) {
            cmd.arg("-af").arg(chain);
        }
        cmd.args(["-f", "s16le", "-acodec", "pcm_s16le", "-ac"])
            .arg(channels.to_string())
            .arg("-ar")
            .arg(sample_rate.to_string())
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| BteError::Ffmpeg(format!("could not start ffmpeg for audio: {e}")))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| BteError::Ffmpeg("no stdout".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| BteError::Ffmpeg("no stderr".into()))?;
        let _ = spawn_stderr_reader(stderr, None);
        Ok(Self {
            _child: ChildGuard { child },
            stdout,
        })
    }

    /// Reads up to `buf.len()` bytes; `Ok(0)` means the audio has ended.
    pub fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.stdout.read(buf) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                other => return other,
            }
        }
    }
}
