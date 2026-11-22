//! Sobel edge detection.

use super::plane::Plane;

/// Edge strength in `0.0..=1.0` for every sample (Sobel magnitude divided by
/// 4, the response to a full-scale step edge).
pub fn sobel(plane: &Plane) -> Plane {
    let mut out = Plane::new(plane.width(), plane.height());
    if plane.width() == 0 || plane.height() == 0 {
        return out;
    }
    for y in 0..plane.height() {
        for x in 0..plane.width() {
            let (xi, yi) = (x as isize, y as isize);
            let p = |dx: isize, dy: isize| plane.get_clamped(xi + dx, yi + dy);
            let gx = (p(1, -1) + 2.0 * p(1, 0) + p(1, 1)) - (p(-1, -1) + 2.0 * p(-1, 0) + p(-1, 1));
            let gy = (p(-1, 1) + 2.0 * p(0, 1) + p(1, 1)) - (p(-1, -1) + 2.0 * p(0, -1) + p(1, -1));
            out.set(x, y, (gx.hypot(gy) / 4.0).min(1.0));
        }
    }
    out
}

/// Strength above which a dot is part of an edge, derived from the user's
/// `threshold` (a higher threshold keeps only stronger edges).
pub fn cutoff(threshold: f64) -> f64 {
    (threshold * 0.5).max(0.02)
}
