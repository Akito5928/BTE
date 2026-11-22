//! ANSI 24-bit (True Color) escape sequences.
//!
//! Only True Color is implemented in Phase 1. 256-colour, 16-colour and
//! monochrome output can be added as sibling functions without changing
//! [`Rgb`] or the existing sequences.

/// An 8-bit-per-channel RGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    /// Red channel, 0..=255.
    pub r: u8,
    /// Green channel, 0..=255.
    pub g: u8,
    /// Blue channel, 0..=255.
    pub b: u8,
}

impl Rgb {
    /// Pure black.
    pub const BLACK: Rgb = Rgb::new(0, 0, 0);
    /// Pure white.
    pub const WHITE: Rgb = Rgb::new(255, 255, 255);

    /// Creates a colour from its channels.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }
}

/// SGR sequence selecting `color` as the foreground: `ESC[38;2;R;G;Bm`.
pub fn foreground_sequence(color: Rgb) -> String {
    format!("\x1b[38;2;{};{};{}m", color.r, color.g, color.b)
}

/// SGR sequence selecting `color` as the background: `ESC[48;2;R;G;Bm`.
pub fn background_sequence(color: Rgb) -> String {
    format!("\x1b[48;2;{};{};{}m", color.r, color.g, color.b)
}

/// SGR sequence resetting all attributes: `ESC[0m`.
pub const fn reset_sequence() -> &'static str {
    "\x1b[0m"
}

/// SGR sequence restoring the terminal's default background: `ESC[49m`.
pub const fn default_background_sequence() -> &'static str {
    "\x1b[49m"
}

impl Rgb {
    /// Parses `#RRGGBB`, `RRGGBB`, `black` or `white` (case-insensitive).
    pub fn parse(text: &str) -> Result<Rgb, String> {
        let t = text.trim();
        match t.to_ascii_lowercase().as_str() {
            "black" => return Ok(Rgb::BLACK),
            "white" => return Ok(Rgb::WHITE),
            _ => {}
        }
        let hex = t.strip_prefix('#').unwrap_or(t);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "'{text}' is not a colour; use #RRGGBB, black or white"
            ));
        }
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| e.to_string());
        Ok(Rgb::new(channel(0)?, channel(2)?, channel(4)?))
    }
}

/// Converts an 8-bit sRGB channel to linear light in `0.0..=1.0`.
pub fn srgb_to_linear(channel: u8) -> f64 {
    static TABLE: std::sync::LazyLock<[f64; 256]> = std::sync::LazyLock::new(|| {
        let mut table = [0.0; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let c = i as f64 / 255.0;
            *slot = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
        }
        table
    });
    TABLE[usize::from(channel)]
}

/// Converts linear light (`0.0..=1.0`) to an sRGB-encoded value in `0.0..=1.0`.
pub fn linear_to_srgb(linear: f64) -> f64 {
    let l = linear.clamp(0.0, 1.0);
    if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

/// Relative luminance `Y = 0.2126 R + 0.7152 G + 0.0722 B`, computed on
/// linear RGB (so `Rgb::BLACK` is 0.0 and `Rgb::WHITE` is 1.0).
pub fn relative_luminance(color: Rgb) -> f64 {
    0.2126 * srgb_to_linear(color.r)
        + 0.7152 * srgb_to_linear(color.g)
        + 0.0722 * srgb_to_linear(color.b)
}

/// Perceptual lightness in `0.0..=1.0`: the relative luminance re-encoded
/// with the sRGB curve. Thresholds in BTE are expressed on this scale, so
/// `0.5` means "mid grey" as people perceive it.
pub fn perceptual_lightness(color: Rgb) -> f64 {
    linear_to_srgb(relative_luminance(color))
}

/// Colour depth used when writing to the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorDepth {
    /// 24-bit colour.
    TrueColor,
    /// ANSI 256-colour palette.
    Ansi256,
    /// ANSI 16 colours.
    Ansi16,
    /// No colour codes at all.
    Mono,
}

impl ColorDepth {
    /// Upper-case label for the status bar.
    pub fn label(self) -> &'static str {
        match self {
            ColorDepth::TrueColor => "TRUECOLOR",
            ColorDepth::Ansi256 => "256",
            ColorDepth::Ansi16 => "16",
            ColorDepth::Mono => "MONO",
        }
    }
}

const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn cube_index(v: u8) -> usize {
    match v {
        0..=47 => 0,
        48..=114 => 1,
        _ => usize::from((v - 35) / 40),
    }
}

fn distance(a: Rgb, b: Rgb) -> u32 {
    let d = |x: u8, y: u8| {
        let diff = i32::from(x) - i32::from(y);
        (diff * diff) as u32
    };
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// Nearest colour in the xterm 256-colour palette (cube or grey ramp).
/// Indices 0..16 (the user-configurable system colours) are never returned.
pub fn rgb_to_ansi256(c: Rgb) -> u8 {
    let (ri, gi, bi) = (cube_index(c.r), cube_index(c.g), cube_index(c.b));
    let cube = Rgb::new(CUBE_LEVELS[ri], CUBE_LEVELS[gi], CUBE_LEVELS[bi]);
    let cube_idx = 16 + 36 * ri + 6 * gi + bi;

    let avg = (u32::from(c.r) + u32::from(c.g) + u32::from(c.b)) / 3;
    let gray_step = ((avg.saturating_sub(3) + 5) / 10).min(23);
    let gray_level = (8 + 10 * gray_step) as u8;
    let gray = Rgb::new(gray_level, gray_level, gray_level);
    let gray_idx = 232 + gray_step as usize;

    if distance(c, gray) < distance(c, cube) {
        gray_idx as u8
    } else {
        cube_idx as u8
    }
}

const ANSI16_PALETTE: [Rgb; 16] = [
    Rgb::new(0, 0, 0),
    Rgb::new(205, 0, 0),
    Rgb::new(0, 205, 0),
    Rgb::new(205, 205, 0),
    Rgb::new(0, 0, 238),
    Rgb::new(205, 0, 205),
    Rgb::new(0, 205, 205),
    Rgb::new(229, 229, 229),
    Rgb::new(127, 127, 127),
    Rgb::new(255, 0, 0),
    Rgb::new(0, 255, 0),
    Rgb::new(255, 255, 0),
    Rgb::new(92, 92, 255),
    Rgb::new(255, 0, 255),
    Rgb::new(0, 255, 255),
    Rgb::new(255, 255, 255),
];

/// Nearest of the 16 standard ANSI colours (0..=15).
pub fn rgb_to_ansi16(c: Rgb) -> u8 {
    let mut best = 0;
    let mut best_d = u32::MAX;
    for (i, p) in ANSI16_PALETTE.iter().enumerate() {
        let d = distance(c, *p);
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    best as u8
}

/// A value that is equal for two colours exactly when they produce the same
/// output at `depth`. Used to skip redundant terminal writes.
pub fn color_key(depth: ColorDepth, c: Rgb) -> u32 {
    match depth {
        ColorDepth::TrueColor => (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b),
        ColorDepth::Ansi256 => u32::from(rgb_to_ansi256(c)),
        ColorDepth::Ansi16 => u32::from(rgb_to_ansi16(c)),
        ColorDepth::Mono => 0,
    }
}

/// Appends the foreground selection for `c` at `depth` (nothing for `Mono`).
pub fn push_foreground(out: &mut String, depth: ColorDepth, c: Rgb) {
    use std::fmt::Write;
    let _ = match depth {
        ColorDepth::TrueColor => write!(out, "\x1b[38;2;{};{};{}m", c.r, c.g, c.b),
        ColorDepth::Ansi256 => write!(out, "\x1b[38;5;{}m", rgb_to_ansi256(c)),
        ColorDepth::Ansi16 => {
            let i = rgb_to_ansi16(c);
            if i < 8 {
                write!(out, "\x1b[{}m", 30 + i)
            } else {
                write!(out, "\x1b[{}m", 90 + i - 8)
            }
        }
        ColorDepth::Mono => Ok(()),
    };
}

/// Appends the background selection for `c` at `depth` (nothing for `Mono`).
pub fn push_background(out: &mut String, depth: ColorDepth, c: Rgb) {
    use std::fmt::Write;
    let _ = match depth {
        ColorDepth::TrueColor => write!(out, "\x1b[48;2;{};{};{}m", c.r, c.g, c.b),
        ColorDepth::Ansi256 => write!(out, "\x1b[48;5;{}m", rgb_to_ansi256(c)),
        ColorDepth::Ansi16 => {
            let i = rgb_to_ansi16(c);
            if i < 8 {
                write!(out, "\x1b[{}m", 40 + i)
            } else {
                write!(out, "\x1b[{}m", 100 + i - 8)
            }
        }
        ColorDepth::Mono => Ok(()),
    };
}
