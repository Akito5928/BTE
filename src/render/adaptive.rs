//! Adaptive Braille renderer.
//!
//! For every 2x4 cell the lit dots are chosen by comparing each pixel's
//! perceptual lightness with a per-cell threshold that blends the global
//! threshold (flat areas) with the cell's own mean (high-contrast areas), so
//! detail survives in both bright and dark regions.

use image::RgbImage;

use super::braille::{BrailleMask, CELL_DOT_COLS, CELL_DOT_ROWS, Dot};
use super::color::Rgb;
use super::frame::{Cell, CellFrame};
use super::plane::Plane;

/// Local contrast (max - min lightness) at which the cell mean fully
/// replaces the global threshold.
const FULL_ADAPTATION_CONTRAST: f64 = 0.25;

/// Chooses which dots of one cell are lit.
///
/// `lightness[i]` is the perceptual lightness (`0.0..=1.0`) of the dot with
/// bit `1 << i` in Dot order D1..D8, or `None` where the cell hangs over the
/// image edge (such dots are never lit).
pub fn cell_mask(lightness: &[Option<f64>; 8], global_threshold: f64) -> BrailleMask {
    let present: Vec<f64> = lightness.iter().flatten().copied().collect();
    if present.is_empty() {
        return BrailleMask::EMPTY;
    }
    let mean = present.iter().sum::<f64>() / present.len() as f64;
    let min = present.iter().copied().fold(f64::INFINITY, f64::min);
    let max = present.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let weight = ((max - min) / FULL_ADAPTATION_CONTRAST).clamp(0.0, 1.0);
    let threshold = (1.0 - weight) * global_threshold + weight * mean;

    Dot::ALL
        .into_iter()
        .zip(lightness)
        .filter(|(_, l)| l.is_some_and(|l| l >= threshold))
        .fold(BrailleMask::EMPTY, |mask, (dot, _)| mask.with(dot))
}

/// Renders an RGB dot image to a [`CellFrame`].
///
/// `threshold` is the global lightness threshold in `0.0..=1.0`. Lit dots
/// are drawn in the average colour of the lit pixels; unlit dots show the
/// terminal background.
pub fn render_cells(img: &RgbImage, threshold: f64) -> CellFrame {
    let plane = Plane::lightness(img);
    build_frame(img, &plane, false, |values| cell_mask(values, threshold))
}

/// Shared cell assembly for all render modes.
///
/// For every 2x4 cell the dot values are read from `plane` (`None` where the
/// cell hangs over the edge) and `decide` returns the lit dots. The cell
/// colour is the average of the lit pixels, or of all pixels of the cell when
/// `colour_from_all` is set.
pub fn build_frame(
    img: &RgbImage,
    plane: &Plane,
    colour_from_all: bool,
    mut decide: impl FnMut(&[Option<f64>; 8]) -> BrailleMask,
) -> CellFrame {
    let cols = (img.width() as usize).div_ceil(CELL_DOT_COLS);
    let rows = (img.height() as usize).div_ceil(CELL_DOT_ROWS);
    let mut frame = CellFrame::new(cols, rows);

    for row in 0..rows {
        for col in 0..cols {
            let mut values = [None; 8];
            let mut colors = [None; 8];
            for (i, dot) in Dot::ALL.into_iter().enumerate() {
                let (dx, dy) = dot.position();
                let x = col * CELL_DOT_COLS + dx;
                let y = row * CELL_DOT_ROWS + dy;
                if x < img.width() as usize && y < img.height() as usize {
                    let p = img.get_pixel(x as u32, y as u32).0;
                    values[i] = Some(plane.get(x, y));
                    colors[i] = Some(Rgb::new(p[0], p[1], p[2]));
                }
            }
            let mask = decide(&values);
            if mask.is_empty() {
                continue;
            }
            let fg = average_color(
                Dot::ALL
                    .into_iter()
                    .enumerate()
                    .filter(|(_, dot)| colour_from_all || mask.contains(*dot))
                    .filter_map(|(i, _)| colors[i]),
            );
            frame.set(col, row, Cell::from_mask(mask, fg, None));
        }
    }
    frame
}

fn average_color(colors: impl Iterator<Item = Rgb>) -> Rgb {
    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
    for c in colors {
        r += u32::from(c.r);
        g += u32::from(c.g);
        b += u32::from(c.b);
        n += 1;
    }
    if n == 0 {
        return Rgb::BLACK;
    }
    let avg = |sum: u32| ((sum + n / 2) / n) as u8;
    Rgb::new(avg(r), avg(g), avg(b))
}
