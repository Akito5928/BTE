//! Dithering of a lightness plane into a binary (lit / unlit) plane.

use super::plane::Plane;
use crate::config::DitherMode;

const BAYER4: [[f64; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

/// Converts `plane` to a plane of `1.0` (lit) and `0.0` (unlit).
///
/// `threshold` shifts the overall brightness: lowering it lights more dots.
/// `DitherMode::None` simply thresholds.
pub fn binarize(plane: &Plane, mode: DitherMode, threshold: f64) -> Plane {
    let bias = 0.5 - threshold;
    match mode {
        DitherMode::None => map(plane, |_, _, v| f64::from(u8::from(v >= threshold))),
        DitherMode::Ordered => map(plane, |x, y, v| {
            let limit = (BAYER4[y % 4][x % 4] + 0.5) / 16.0;
            f64::from(u8::from(v + bias > limit))
        }),
        DitherMode::FloydSteinberg => floyd_steinberg(plane, bias),
    }
}

fn map(plane: &Plane, f: impl Fn(usize, usize, f64) -> f64) -> Plane {
    let mut out = Plane::new(plane.width(), plane.height());
    for y in 0..plane.height() {
        for x in 0..plane.width() {
            out.set(x, y, f(x, y, plane.get(x, y)));
        }
    }
    out
}

fn floyd_steinberg(plane: &Plane, bias: f64) -> Plane {
    let (w, h) = (plane.width(), plane.height());
    let mut work: Vec<f64> = (0..w * h).map(|i| plane.get(i % w, i / w) + bias).collect();
    let mut out = Plane::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let old = work[y * w + x];
            let new = if old > 0.5 { 1.0 } else { 0.0 };
            out.set(x, y, new);
            let err = old - new;
            let mut spread = |dx: isize, dy: usize, weight: f64| {
                let nx = x as isize + dx;
                let ny = y + dy;
                if nx >= 0 && (nx as usize) < w && ny < h {
                    work[ny * w + nx as usize] += err * weight;
                }
            };
            spread(1, 0, 7.0 / 16.0);
            spread(-1, 1, 3.0 / 16.0);
            spread(0, 1, 5.0 / 16.0);
            spread(1, 1, 1.0 / 16.0);
        }
    }
    out
}
