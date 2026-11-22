//! Fixed-threshold renderer: a dot is lit when its lightness reaches the
//! threshold.

use super::braille::{BrailleMask, Dot};

/// Chooses lit dots from per-dot values (`None` = outside the image).
pub fn cell_mask(values: &[Option<f64>; 8], threshold: f64) -> BrailleMask {
    Dot::ALL
        .into_iter()
        .zip(values)
        .filter(|(_, v)| v.is_some_and(|v| v >= threshold))
        .fold(BrailleMask::EMPTY, |m, (d, _)| m.with(d))
}
