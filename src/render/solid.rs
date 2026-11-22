//! Density renderer: the number of lit dots follows the cell's brightness.

use super::braille::{BrailleMask, Dot};

/// Order in which dots are switched on; spread out so partial fills look even.
pub const FILL_ORDER: [Dot; 8] = [
    Dot::D1,
    Dot::D8,
    Dot::D5,
    Dot::D3,
    Dot::D4,
    Dot::D7,
    Dot::D2,
    Dot::D6,
];

/// Mask lighting `round(brightness * 8)` dots. `brightness` is clamped to
/// `0.0..=1.0`.
pub fn mask_for_brightness(brightness: f64) -> BrailleMask {
    let n = (brightness.clamp(0.0, 1.0) * 8.0).round() as usize;
    BrailleMask::from_dots(FILL_ORDER.into_iter().take(n))
}

/// Mean of the present values, or `None` for a cell fully outside the image.
pub fn cell_brightness(values: &[Option<f64>; 8]) -> Option<f64> {
    let present: Vec<f64> = values.iter().flatten().copied().collect();
    (!present.is_empty()).then(|| present.iter().sum::<f64>() / present.len() as f64)
}
