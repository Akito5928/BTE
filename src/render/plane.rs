//! A 2-D grid of `f64` values (lightness, edge strength, ...).

use image::RgbImage;

use super::color::{Rgb, perceptual_lightness};

/// Row-major grid of values, normally in `0.0..=1.0`.
#[derive(Debug, Clone, PartialEq)]
pub struct Plane {
    width: usize,
    height: usize,
    data: Vec<f64>,
}

impl Plane {
    /// Creates a zero-filled plane.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0.0; width * height],
        }
    }

    /// Perceptual lightness of every pixel.
    pub fn lightness(img: &RgbImage) -> Self {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let data = img
            .pixels()
            .map(|p| perceptual_lightness(Rgb::new(p.0[0], p.0[1], p.0[2])))
            .collect();
        Self {
            width: w,
            height: h,
            data,
        }
    }

    /// Width in samples.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Height in samples.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Value at `(x, y)`; the caller guarantees bounds.
    pub fn get(&self, x: usize, y: usize) -> f64 {
        self.data[y * self.width + x]
    }

    /// Value at a possibly out-of-range position, clamped to the border.
    pub fn get_clamped(&self, x: isize, y: isize) -> f64 {
        let cx = x.clamp(0, self.width as isize - 1) as usize;
        let cy = y.clamp(0, self.height as isize - 1) as usize;
        self.get(cx, cy)
    }

    /// Stores a value; ignored outside the plane.
    pub fn set(&mut self, x: usize, y: usize, v: f64) {
        if x < self.width && y < self.height {
            self.data[y * self.width + x] = v;
        }
    }
}
