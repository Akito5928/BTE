//! Browser-independent engine behind the WebAssembly API.
//!
//! Everything here is plain Rust so it can be unit-tested on the host; the
//! `wasm-bindgen` layer in `lib.rs` only forwards calls. All rendering is done
//! by the existing BTE core (`bte::render`), so the web output is identical
//! to what the command-line player prints.

use std::collections::HashMap;
use std::path::Path;

use bte::config::{Config, FitMode, ScaleFilter};
use bte::media::gif::{GifAnimation, decode_gif_with_limit};
use bte::media::image::{flatten_alpha, load_image_from_bytes};
use bte::media::{MediaKind, sniff_bytes};
use bte::render::color::{ColorDepth, Rgb};
use bte::render::export::{HtmlOptions, TextOptions, to_html};
use bte::render::frame::CellFrame;
use bte::render::resize::{Placement, plan_placement, resize_to_placement};
use bte::render::{RenderOptions, render_dots};
use bte::terminal::CanvasSize;
use image::{RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};

/// Largest accepted still image (width x height). 36 megapixels needs about
/// 150 MB as RGBA, which is what a 32-bit WebAssembly heap can reasonably hold.
pub const MAX_PIXELS: u64 = 36_000_000;
/// Memory the decoded GIF frames may use.
pub const MAX_GIF_BYTES: u64 = 256 << 20;
/// Memory the per-frame resize cache may use.
const MAX_CACHE_BYTES: usize = 192 << 20;

/// Render settings as sent from JavaScript (`camelCase` JSON).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `adaptive`, `luminance`, `edge` or `solid`.
    pub mode: String,
    /// `none`, `ordered` or `floyd-steinberg`.
    pub dither: String,
    /// `contain`, `cover` or `fill`.
    pub fit: String,
    /// `lanczos3`, `triangle` or `nearest`.
    pub scale_filter: String,
    /// Threshold, 0.0..=1.0.
    pub threshold: f64,
    /// Contrast multiplier, 0.0..=4.0.
    pub contrast: f64,
    /// Brightness offset, -1.0..=1.0.
    pub brightness: f64,
    /// Terminal cell width / height.
    pub cell_aspect: f64,
    /// Canvas width in cells (1..=1000).
    pub cols: u32,
    /// Canvas height in cells (1..=500).
    pub rows: u32,
    /// Colour behind transparent pixels (`#RRGGBB`, `black`, `white`).
    pub background: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: "adaptive".into(),
            dither: "none".into(),
            fit: "contain".into(),
            scale_filter: "lanczos3".into(),
            threshold: 0.5,
            contrast: 1.0,
            brightness: 0.0,
            cell_aspect: 0.5,
            cols: 120,
            rows: 60,
            background: "#000000".into(),
        }
    }
}

impl Settings {
    /// Validates with the same rules as the command line / config file and
    /// converts to core render options.
    pub fn to_options(&self) -> Result<RenderOptions, String> {
        let mut config = Config::default();
        let mut set = |key: &str, value: String| config.set(key, &value).map_err(|e| e.to_string());
        set("render.mode", self.mode.clone())?;
        set("render.dither", self.dither.clone())?;
        set("render.fit", self.fit.clone())?;
        set("render.scale_filter", self.scale_filter.clone())?;
        set("render.threshold", self.threshold.to_string())?;
        set("render.cell_aspect_ratio", self.cell_aspect.to_string())?;
        if !(1..=1000).contains(&self.cols) {
            return Err(format!(
                "columns must be between 1 and 1000, got {}",
                self.cols
            ));
        }
        if !(1..=500).contains(&self.rows) {
            return Err(format!("rows must be between 1 and 500, got {}", self.rows));
        }
        if !(0.0..=4.0).contains(&self.contrast) {
            return Err(format!(
                "contrast must be between 0 and 4, got {}",
                self.contrast
            ));
        }
        if !(-1.0..=1.0).contains(&self.brightness) {
            return Err(format!(
                "brightness must be between -1 and 1, got {}",
                self.brightness
            ));
        }
        let background = Rgb::parse(&self.background)?;
        let canvas = CanvasSize {
            cols: self.cols as u16,
            rows: self.rows as u16,
        };
        let mut options = RenderOptions::from_config(&config, canvas, background);
        options.contrast = self.contrast;
        options.brightness = self.brightness;
        Ok(options)
    }
}

/// What was loaded.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    /// `image` or `gif`.
    pub kind: &'static str,
    /// Source width in pixels.
    pub width: u32,
    /// Source height in pixels.
    pub height: u32,
    /// Number of frames (1 for stills).
    pub frames: usize,
    /// Display time of each frame in seconds.
    pub durations: Vec<f64>,
    /// Total animation time in seconds.
    pub total: f64,
    /// Loop count: `null` = play once, `0` = forever, `n` = n more times.
    pub loop_count: Option<u16>,
    /// More than one frame.
    pub animated: bool,
}

/// Where a source frame goes on the dot grid (for pre-scaling in the browser).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanInfo {
    /// Output width in dots.
    pub dots_w: u32,
    /// Output height in dots.
    pub dots_h: u32,
    /// Source crop (cover fit): `[x, y, w, h]`.
    pub crop: Option<[u32; 4]>,
}

impl From<Placement> for PlanInfo {
    fn from(p: Placement) -> Self {
        Self {
            dots_w: p.dots_w,
            dots_h: p.dots_h,
            crop: p.crop.map(|c| [c.x, c.y, c.width, c.height]),
        }
    }
}

enum Media {
    None,
    Image(RgbaImage),
    Gif(GifAnimation),
}

#[derive(Debug, Clone, PartialEq)]
struct ResizeKey {
    cols: u32,
    rows: u32,
    fit: FitMode,
    filter: ScaleFilter,
    cell_aspect_bits: u64,
    background: Rgb,
}

/// The rendering session behind one canvas.
pub struct Engine {
    media: Media,
    settings: Settings,
    options: RenderOptions,
    cache_key: Option<ResizeKey>,
    cache: HashMap<usize, RgbImage>,
    cache_bytes: usize,
    last: Option<CellFrame>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// An empty engine with default settings.
    pub fn new() -> Self {
        let settings = Settings::default();
        let options = settings.to_options().expect("default settings are valid");
        Self {
            media: Media::None,
            settings,
            options,
            cache_key: None,
            cache: HashMap::new(),
            cache_bytes: 0,
            last: None,
        }
    }

    /// Current settings.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Replaces the settings from JSON. On error nothing changes.
    pub fn set_settings_json(&mut self, json: &str) -> Result<(), String> {
        let settings: Settings =
            serde_json::from_str(json).map_err(|e| format!("invalid settings: {e}"))?;
        self.set_settings(settings)
    }

    /// Replaces the settings. On error nothing changes.
    pub fn set_settings(&mut self, settings: Settings) -> Result<(), String> {
        self.options = settings.to_options()?;
        self.settings = settings;
        Ok(())
    }

    /// Drops the loaded media and all caches.
    pub fn clear(&mut self) {
        self.media = Media::None;
        self.cache.clear();
        self.cache_bytes = 0;
        self.cache_key = None;
        self.last = None;
    }

    /// Decodes an image or GIF file (format detected from its contents).
    pub fn load(&mut self, bytes: &[u8]) -> Result<MediaInfo, String> {
        self.clear();
        let label = Path::new("file");
        match sniff_bytes(bytes) {
            MediaKind::Gif => {
                let gif = decode_gif_with_limit(bytes, label, MAX_GIF_BYTES)
                    .map_err(|e| e.to_string())?;
                let (width, height) = gif.frames[0].image.dimensions();
                let info = MediaInfo {
                    kind: "gif",
                    width,
                    height,
                    frames: gif.frames.len(),
                    durations: gif.frames.iter().map(|f| f.duration).collect(),
                    total: gif.total,
                    loop_count: gif.loop_count,
                    animated: gif.is_animated(),
                };
                self.media = Media::Gif(gif);
                Ok(info)
            }
            MediaKind::Image => {
                check_pixel_budget(bytes)?;
                let img = load_image_from_bytes(bytes, label).map_err(|e| e.to_string())?;
                let info = MediaInfo {
                    kind: "image",
                    width: img.width(),
                    height: img.height(),
                    frames: 1,
                    durations: vec![0.0],
                    total: 0.0,
                    loop_count: None,
                    animated: false,
                };
                self.media = Media::Image(img);
                Ok(info)
            }
            MediaKind::Video => Err(
                "unsupported file: BTE Web reads PNG, JPEG, WebP, BMP and GIF here; \
                 videos are played by the browser"
                    .to_owned(),
            ),
        }
    }

    /// Uses RGBA pixels decoded by the browser (for formats the BTE core does
    /// not read itself, such as AVIF or SVG) as the loaded image.
    pub fn load_rgba(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<MediaInfo, String> {
        self.clear();
        let pixels = u64::from(width) * u64::from(height);
        if width == 0 || height == 0 || rgba.len() as u64 != pixels * 4 {
            return Err(format!(
                "expected {width}x{height} RGBA pixels ({} bytes), got {} bytes",
                pixels * 4,
                rgba.len()
            ));
        }
        if pixels > MAX_PIXELS {
            return Err(format!(
                "image is too large ({width}x{height} = {} megapixels; the limit is {})",
                pixels / 1_000_000,
                MAX_PIXELS / 1_000_000
            ));
        }
        let img = RgbaImage::from_raw(width, height, rgba.to_vec())
            .ok_or_else(|| "invalid pixel buffer".to_owned())?;
        self.media = Media::Image(img);
        Ok(MediaInfo {
            kind: "image",
            width,
            height,
            frames: 1,
            durations: vec![0.0],
            total: 0.0,
            loop_count: None,
            animated: false,
        })
    }

    /// Number of frames of the loaded media.
    pub fn frame_count(&self) -> usize {
        match &self.media {
            Media::None => 0,
            Media::Image(_) => 1,
            Media::Gif(g) => g.frames.len(),
        }
    }

    fn resize_key(&self) -> ResizeKey {
        ResizeKey {
            cols: self.settings.cols,
            rows: self.settings.rows,
            fit: self.options.fit,
            filter: self.options.scale_filter,
            cell_aspect_bits: self.options.cell_aspect.to_bits(),
            background: self.options.background,
        }
    }

    /// Renders frame `index` of the loaded image or GIF.
    pub fn render_frame(&mut self, index: usize) -> Result<&CellFrame, String> {
        let count = self.frame_count();
        if count == 0 {
            return Err("no image loaded".to_owned());
        }
        let index = index.min(count - 1);
        let key = self.resize_key();
        if self.cache_key.as_ref() != Some(&key) {
            self.cache.clear();
            self.cache_bytes = 0;
            self.cache_key = Some(key);
        }
        if !self.cache.contains_key(&index) {
            let source = match &self.media {
                Media::Image(img) => img,
                Media::Gif(g) => &g.frames[index].image,
                Media::None => unreachable!("checked above"),
            };
            let flat = flatten_alpha(source, self.options.background);
            let placement = plan_placement(
                flat.width(),
                flat.height(),
                self.options.canvas,
                self.options.cell_aspect,
                self.options.fit,
            );
            let dots = resize_to_placement(&flat, &placement, self.options.scale_filter);
            let bytes = dots.as_raw().len();
            if self.cache_bytes + bytes <= MAX_CACHE_BYTES {
                self.cache_bytes += bytes;
                self.cache.insert(index, dots);
            } else {
                let frame = render_dots(&dots, &self.options);
                return Ok(self.last.insert(frame));
            }
        }
        let dots = &self.cache[&index];
        let frame = render_dots(dots, &self.options);
        Ok(self.last.insert(frame))
    }

    /// Renders RGBA pixels that are already at dot resolution (video frames
    /// scaled by the browser using [`Engine::plan`]).
    pub fn render_rgba(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> Result<&CellFrame, String> {
        let expected = u64::from(width) * u64::from(height) * 4;
        if width == 0 || height == 0 || rgba.len() as u64 != expected {
            return Err(format!(
                "expected {width}x{height} RGBA pixels ({expected} bytes), got {} bytes",
                rgba.len()
            ));
        }
        let img = RgbaImage::from_raw(width, height, rgba.to_vec())
            .ok_or_else(|| "invalid pixel buffer".to_owned())?;
        let flat = flatten_alpha(&img, self.options.background);
        let frame = render_dots(&flat, &self.options);
        Ok(self.last.insert(frame))
    }

    /// How a `src_w` x `src_h` source maps onto the dot grid with the current
    /// settings.
    pub fn plan(&self, src_w: u32, src_h: u32) -> PlanInfo {
        plan_placement(
            src_w,
            src_h,
            self.options.canvas,
            self.options.cell_aspect,
            self.options.fit,
        )
        .into()
    }

    /// The most recently rendered frame.
    pub fn last_frame(&self) -> Option<&CellFrame> {
        self.last.as_ref()
    }

    fn last_or_err(&self) -> Result<&CellFrame, String> {
        self.last
            .as_ref()
            .ok_or_else(|| "nothing has been rendered yet".to_owned())
    }

    /// Plain Braille text of the last frame.
    pub fn export_text(&self, blank_braille: bool) -> Result<String, String> {
        Ok(self
            .last_or_err()?
            .to_plain_text(TextOptions { blank_braille }))
    }

    /// ANSI text of the last frame at `depth` (`truecolor`, `256`, `16`, `mono`).
    pub fn export_ansi(&self, depth: &str) -> Result<String, String> {
        Ok(self
            .last_or_err()?
            .to_ansi_with_depth(0, parse_depth(depth)?))
    }

    /// Standalone HTML page of the last frame.
    pub fn export_html(&self, title: &str, mono: bool) -> Result<String, String> {
        let frame = self.last_or_err()?;
        let options = HtmlOptions {
            title: title.to_owned(),
            background: self.options.background,
            mono: mono.then_some(Rgb::WHITE),
            font_size_px: 12,
        };
        Ok(to_html(frame, &options))
    }
}

/// Parses a colour depth name.
pub fn parse_depth(name: &str) -> Result<ColorDepth, String> {
    match name {
        "truecolor" => Ok(ColorDepth::TrueColor),
        "256" => Ok(ColorDepth::Ansi256),
        "16" => Ok(ColorDepth::Ansi16),
        "mono" => Ok(ColorDepth::Mono),
        other => Err(format!(
            "unknown colour depth '{other}' (use truecolor, 256, 16 or mono)"
        )),
    }
}

/// Rejects images whose pixel count would not fit in memory, before decoding.
fn check_pixel_budget(bytes: &[u8]) -> Result<(), String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if let Ok((w, h)) = reader.into_dimensions() {
        let pixels = u64::from(w) * u64::from(h);
        if pixels > MAX_PIXELS {
            return Err(format!(
                "image is too large ({w}x{h} = {} megapixels; the limit is {})",
                pixels / 1_000_000,
                MAX_PIXELS / 1_000_000
            ));
        }
    }
    Ok(())
}

/// Packs a frame for the JavaScript canvas renderer: 4 bytes per cell,
/// `[dot mask, r, g, b]`, row by row. Mask 0 means an empty cell.
pub fn pack_cells(frame: &CellFrame) -> Vec<u8> {
    let mut out = Vec::with_capacity(frame.cols() * frame.rows() * 4);
    for row in 0..frame.rows() {
        for col in 0..frame.cols() {
            match frame.get(col, row) {
                Some(cell) if cell.braille != ' ' => {
                    let mask = (cell.braille as u32).wrapping_sub(0x2800) as u8;
                    out.extend_from_slice(&[
                        mask,
                        cell.foreground.r,
                        cell.foreground.g,
                        cell.foreground.b,
                    ]);
                }
                _ => out.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }
    out
}
