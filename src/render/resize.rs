//! Fit calculation and resampling.
//!
//! One Braille cell is 2 dots wide and 4 dots tall. A terminal cell is
//! `cell_aspect` (width / height, typically 0.5) times as wide as it is
//! tall, so a single dot has a width / height ratio of `2 * cell_aspect`.
//! With the default 0.5 dots are square.

use image::RgbImage;
use image::imageops::{self, FilterType};

use super::braille::{CELL_DOT_COLS, CELL_DOT_ROWS};
use crate::config::{FitMode, ScaleFilter};
use crate::terminal::CanvasSize;

/// Region of the source image to keep, in source pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

/// How a source image is mapped onto the dot grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// Target width in dots.
    pub dots_w: u32,
    /// Target height in dots.
    pub dots_h: u32,
    /// Part of the source to use (`None` = all of it).
    pub crop: Option<CropRect>,
}

impl Placement {
    /// Terminal cells needed to show the result: `(cols, rows)`.
    pub fn cells(&self) -> (u32, u32) {
        (
            self.dots_w.div_ceil(CELL_DOT_COLS as u32),
            self.dots_h.div_ceil(CELL_DOT_ROWS as u32),
        )
    }
}

fn clamp_dim(value: f64, max: u32) -> u32 {
    (value.round() as i64).clamp(1, i64::from(max)) as u32
}

/// Decides the output size (and optional crop) for a source image.
///
/// * `Contain`: whole image, aspect preserved, as large as fits.
/// * `Cover`: aspect preserved, canvas completely filled, edges cropped.
/// * `Fill`: stretched to the whole canvas.
pub fn plan_placement(
    src_w: u32,
    src_h: u32,
    canvas: CanvasSize,
    cell_aspect: f64,
    fit: FitMode,
) -> Placement {
    let max_w = u32::from(canvas.cols).max(1) * CELL_DOT_COLS as u32;
    let max_h = u32::from(canvas.rows).max(1) * CELL_DOT_ROWS as u32;
    let src_w = src_w.max(1);
    let src_h = src_h.max(1);
    let dot_aspect = 2.0 * cell_aspect;
    let src_aspect = f64::from(src_w) / f64::from(src_h);

    match fit {
        FitMode::Fill => Placement {
            dots_w: max_w,
            dots_h: max_h,
            crop: None,
        },
        FitMode::Contain => {
            let ratio = src_aspect / dot_aspect; // dots_w / dots_h
            let (w, h) = if f64::from(max_w) / f64::from(max_h) > ratio {
                (f64::from(max_h) * ratio, f64::from(max_h))
            } else {
                (f64::from(max_w), f64::from(max_w) / ratio)
            };
            Placement {
                dots_w: clamp_dim(w, max_w),
                dots_h: clamp_dim(h, max_h),
                crop: None,
            }
        }
        FitMode::Cover => {
            let canvas_aspect = f64::from(max_w) / f64::from(max_h) * dot_aspect;
            let (crop_w, crop_h) = if src_aspect > canvas_aspect {
                (f64::from(src_h) * canvas_aspect, f64::from(src_h))
            } else {
                (f64::from(src_w), f64::from(src_w) / canvas_aspect)
            };
            let crop_w = clamp_dim(crop_w, src_w);
            let crop_h = clamp_dim(crop_h, src_h);
            Placement {
                dots_w: max_w,
                dots_h: max_h,
                crop: Some(CropRect {
                    x: (src_w - crop_w) / 2,
                    y: (src_h - crop_h) / 2,
                    width: crop_w,
                    height: crop_h,
                }),
            }
        }
    }
}

fn filter_type(filter: ScaleFilter) -> FilterType {
    match filter {
        ScaleFilter::Lanczos3 => FilterType::Lanczos3,
        ScaleFilter::Triangle => FilterType::Triangle,
        ScaleFilter::Nearest => FilterType::Nearest,
    }
}

/// Crops and resamples `img` according to `placement`.
pub fn resize_to_placement(img: &RgbImage, placement: &Placement, filter: ScaleFilter) -> RgbImage {
    let ft = filter_type(filter);
    match placement.crop {
        Some(c) => {
            let cropped = imageops::crop_imm(img, c.x, c.y, c.width, c.height).to_image();
            imageops::resize(&cropped, placement.dots_w, placement.dots_h, ft)
        }
        None => imageops::resize(img, placement.dots_w, placement.dots_h, ft),
    }
}
