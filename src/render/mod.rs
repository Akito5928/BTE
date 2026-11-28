//! Rendering: image -> dot grid -> Braille cells -> ANSI text.

pub mod adaptive;
pub mod braille;
pub mod color;
pub mod dither;
pub mod edge;
pub mod export;
pub mod frame;
pub mod luminance;
pub mod plane;
pub mod resize;
pub mod solid;

use std::borrow::Cow;

use image::{RgbImage, RgbaImage};

use crate::config::{Config, DitherMode, FitMode, RenderMode, ScaleFilter};
use crate::media::image::flatten_alpha;
use crate::terminal::CanvasSize;
use braille::BrailleMask;
use color::Rgb;
use frame::CellFrame;
use plane::Plane;

/// Everything needed to render an image or video frame.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// Drawing area in terminal cells.
    pub canvas: CanvasSize,
    /// Fit mode.
    pub fit: FitMode,
    /// Terminal cell width / height.
    pub cell_aspect: f64,
    /// Resampling filter.
    pub scale_filter: ScaleFilter,
    /// Global threshold (`0.0..=1.0`).
    pub threshold: f64,
    /// Colour used behind transparent pixels.
    pub background: Rgb,
    /// Dot selection strategy.
    pub mode: RenderMode,
    /// Dithering strategy.
    pub dither: DitherMode,
    /// Contrast multiplier around mid grey (1.0 = unchanged).
    pub contrast: f64,
    /// Brightness offset (-1.0..=1.0, 0.0 = unchanged).
    pub brightness: f64,
}

impl RenderOptions {
    /// Options from the effective configuration; adjustments are neutral.
    pub fn from_config(config: &Config, canvas: CanvasSize, background: Rgb) -> Self {
        Self {
            canvas,
            fit: config.render.fit,
            cell_aspect: config.render.cell_aspect_ratio,
            scale_filter: config.render.scale_filter,
            threshold: config.render.threshold,
            background,
            mode: config.render.mode,
            dither: config.render.dither,
            contrast: 1.0,
            brightness: 0.0,
        }
    }
}

/// Applies brightness and contrast; borrows the input when nothing changes.
pub fn adjust_image(img: &RgbImage, contrast: f64, brightness: f64) -> Cow<'_, RgbImage> {
    if (contrast - 1.0).abs() < f64::EPSILON && brightness.abs() < f64::EPSILON {
        return Cow::Borrowed(img);
    }
    let mut lut = [0u8; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let v = (i as f64 / 255.0 - 0.5) * contrast + 0.5 + brightness;
        *slot = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    let mut out = img.clone();
    for p in out.pixels_mut() {
        for c in &mut p.0 {
            *c = lut[usize::from(*c)];
        }
    }
    Cow::Owned(out)
}

/// Converts an RGB image that is already at dot resolution into cells.
pub fn render_dots(img: &RgbImage, options: &RenderOptions) -> CellFrame {
    let img = adjust_image(img, options.contrast, options.brightness);
    let img = img.as_ref();
    let lightness = Plane::lightness(img);
    let threshold = options.threshold;

    match options.mode {
        RenderMode::Adaptive | RenderMode::Luminance => {
            let adaptive_mode = options.mode == RenderMode::Adaptive;
            if options.dither == DitherMode::None {
                adaptive::build_frame(img, &lightness, false, |v| {
                    if adaptive_mode {
                        adaptive::cell_mask(v, threshold)
                    } else {
                        luminance::cell_mask(v, threshold)
                    }
                })
            } else {
                // Dithering already produces the final binary pattern.
                let binary = dither::binarize(&lightness, options.dither, threshold);
                adaptive::build_frame(img, &binary, false, |v| luminance::cell_mask(v, 0.5))
            }
        }
        RenderMode::Edge => {
            let edges = edge::sobel(&lightness);
            let cutoff = edge::cutoff(threshold);
            adaptive::build_frame(img, &edges, false, |v| luminance::cell_mask(v, cutoff))
        }
        RenderMode::Solid => {
            let bias = 0.5 - threshold;
            adaptive::build_frame(img, &lightness, true, |v| match solid::cell_brightness(v) {
                Some(b) => solid::mask_for_brightness(b + bias),
                None => BrailleMask::EMPTY,
            })
        }
    }
}

/// Renders a still RGBA image: composite, fit, resample, convert to cells.
pub fn render_still(image: &RgbaImage, options: &RenderOptions) -> CellFrame {
    let flat = flatten_alpha(image, options.background);
    render_rgb(&flat, options)
}

/// Renders an opaque RGB image (any size) to cells.
pub fn render_rgb(flat: &RgbImage, options: &RenderOptions) -> CellFrame {
    let placement = resize::plan_placement(
        flat.width(),
        flat.height(),
        options.canvas,
        options.cell_aspect,
        options.fit,
    );
    tracing::debug!(?placement, "planned placement");
    let resized = resize::resize_to_placement(flat, &placement, options.scale_filter);
    render_dots(&resized, options)
}
