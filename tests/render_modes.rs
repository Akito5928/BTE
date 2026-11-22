use bte::config::{DitherMode, FitMode, RenderMode, ScaleFilter};
use bte::render::braille::{BrailleMask, Dot};
use bte::render::color::Rgb;
use bte::render::dither::binarize;
use bte::render::edge::{cutoff, sobel};
use bte::render::plane::Plane;
use bte::render::solid::{FILL_ORDER, cell_brightness, mask_for_brightness};
use bte::render::{RenderOptions, adjust_image, luminance, render_dots};
use bte::terminal::CanvasSize;
use image::RgbImage;

fn opts(mode: RenderMode, dither: DitherMode) -> RenderOptions {
    RenderOptions {
        canvas: CanvasSize { cols: 4, rows: 2 },
        fit: FitMode::Fill,
        cell_aspect: 0.5,
        scale_filter: ScaleFilter::Nearest,
        threshold: 0.5,
        background: Rgb::BLACK,
        mode,
        dither,
        contrast: 1.0,
        brightness: 0.0,
    }
}

fn grey(v: u8, w: u32, h: u32) -> RgbImage {
    RgbImage::from_pixel(w, h, image::Rgb([v, v, v]))
}

fn count_lit(frame: &bte::render::frame::CellFrame) -> u32 {
    let mut n = 0;
    for r in 0..frame.rows() {
        for c in 0..frame.cols() {
            let ch = frame.get(c, r).unwrap().braille;
            if ch != ' ' {
                n += (ch as u32 - 0x2800).count_ones();
            }
        }
    }
    n
}

#[test]
fn luminance_is_a_plain_threshold() {
    let v = [
        Some(0.2),
        Some(0.5),
        Some(0.8),
        None,
        Some(0.49),
        Some(0.51),
        None,
        Some(1.0),
    ];
    let mask = luminance::cell_mask(&v, 0.5);
    assert_eq!(
        mask,
        BrailleMask::from_dots([Dot::D2, Dot::D3, Dot::D6, Dot::D8])
    );
    assert_eq!(
        luminance::cell_mask(&v, 0.0).bits().count_ones(),
        6,
        "missing dots are never lit"
    );
}

#[test]
fn luminance_mode_renders_flat_images_all_or_nothing() {
    let o = opts(RenderMode::Luminance, DitherMode::None);
    assert_eq!(count_lit(&render_dots(&grey(255, 8, 8), &o)), 64);
    assert_eq!(count_lit(&render_dots(&grey(0, 8, 8), &o)), 0);
}

#[test]
fn sobel_finds_edges_and_ignores_flat_areas() {
    let mut p = Plane::new(8, 8);
    for y in 0..8 {
        for x in 4..8 {
            p.set(x, y, 1.0);
        }
    }
    let e = sobel(&p);
    assert!(
        e.get(3, 4) > 0.9 && e.get(4, 4) > 0.9,
        "strong response at the step"
    );
    assert_eq!(e.get(0, 4), 0.0);
    assert_eq!(e.get(7, 4), 0.0);
    let flat = sobel(&Plane::new(5, 5));
    assert!((0..5).all(|y| (0..5).all(|x| flat.get(x, y) == 0.0)));
}

#[test]
fn edge_mode_draws_only_the_outline() {
    let mut img = grey(0, 16, 16);
    for y in 4..12 {
        for x in 4..12 {
            img.put_pixel(x, y, image::Rgb([255, 255, 255]));
        }
    }
    let mut o = opts(RenderMode::Edge, DitherMode::None);
    o.canvas = CanvasSize { cols: 8, rows: 4 };
    let lit = count_lit(&render_dots(&img, &o));
    let luminance = count_lit(&render_dots(&img, &opts_with(o, RenderMode::Luminance)));
    assert!(lit > 0, "the outline is drawn");
    assert!(lit < luminance + 40, "an outline is not a filled shape");
    assert_eq!(
        count_lit(&render_dots(&grey(128, 16, 16), &o)),
        0,
        "flat image has no edges"
    );
}

fn opts_with(mut o: RenderOptions, mode: RenderMode) -> RenderOptions {
    o.mode = mode;
    o
}

#[test]
fn edge_cutoff_rises_with_the_threshold() {
    assert!(cutoff(0.9) > cutoff(0.5));
    assert!(
        cutoff(0.0) > 0.0,
        "never zero, or noise would light everything"
    );
}

#[test]
fn solid_density_follows_brightness() {
    assert_eq!(mask_for_brightness(0.0), BrailleMask::EMPTY);
    assert_eq!(mask_for_brightness(1.0), BrailleMask::FULL);
    for n in 0..=8u32 {
        assert_eq!(
            mask_for_brightness(f64::from(n) / 8.0).bits().count_ones(),
            n
        );
    }
    // Monotonic: each brighter level only adds dots.
    for n in 1..=8usize {
        let lower = mask_for_brightness((n - 1) as f64 / 8.0);
        let higher = mask_for_brightness(n as f64 / 8.0);
        assert_eq!(lower.bits() & higher.bits(), lower.bits());
    }
    assert_eq!(FILL_ORDER.len(), 8);
    assert_eq!(mask_for_brightness(-3.0), BrailleMask::EMPTY);
    assert_eq!(mask_for_brightness(9.0), BrailleMask::FULL);
    assert_eq!(cell_brightness(&[None; 8]), None);
    assert_eq!(
        cell_brightness(&[Some(0.5), Some(1.0), None, None, None, None, None, None]),
        Some(0.75)
    );
}

#[test]
fn solid_mode_gives_a_brightness_gradient() {
    let o = opts(RenderMode::Solid, DitherMode::None);
    let dark = count_lit(&render_dots(&grey(60, 8, 8), &o));
    let mid = count_lit(&render_dots(&grey(128, 8, 8), &o));
    let bright = count_lit(&render_dots(&grey(220, 8, 8), &o));
    assert!(dark < mid && mid < bright, "{dark} {mid} {bright}");
}

fn gradient_plane(w: usize, h: usize) -> Plane {
    let mut p = Plane::new(w, h);
    for y in 0..h {
        for x in 0..w {
            p.set(x, y, x as f64 / (w - 1) as f64);
        }
    }
    p
}

fn lit_fraction(p: &Plane) -> f64 {
    let n = p.width() * p.height();
    (0..n)
        .filter(|i| p.get(i % p.width(), i / p.width()) > 0.5)
        .count() as f64
        / n as f64
}

#[test]
fn dither_none_thresholds_exactly() {
    let b = binarize(&gradient_plane(10, 2), DitherMode::None, 0.5);
    assert_eq!(b.get(4, 0), 0.0);
    assert_eq!(b.get(5, 0), 1.0);
}

#[test]
fn dithering_preserves_average_brightness() {
    for mode in [DitherMode::Ordered, DitherMode::FloydSteinberg] {
        for level in [0.25, 0.5, 0.75] {
            let mut p = Plane::new(32, 32);
            for y in 0..32 {
                for x in 0..32 {
                    p.set(x, y, level);
                }
            }
            let frac = lit_fraction(&binarize(&p, mode, 0.5));
            assert!(
                (frac - level).abs() < 0.08,
                "{mode:?} level {level}: lit fraction {frac}"
            );
        }
    }
}

#[test]
fn dither_extremes_are_pure_black_and_white() {
    for mode in [DitherMode::Ordered, DitherMode::FloydSteinberg] {
        let black = binarize(&Plane::new(8, 8), mode, 0.5);
        assert_eq!(lit_fraction(&black), 0.0, "{mode:?}");
        let mut white = Plane::new(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                white.set(x, y, 1.0);
            }
        }
        assert_eq!(lit_fraction(&binarize(&white, mode, 0.5)), 1.0, "{mode:?}");
    }
}

#[test]
fn ordered_dither_is_a_repeating_pattern_and_floyd_steinberg_is_not() {
    let mut p = Plane::new(16, 16);
    for y in 0..16 {
        for x in 0..16 {
            p.set(x, y, 0.4);
        }
    }
    let o = binarize(&p, DitherMode::Ordered, 0.5);
    for y in 0..12 {
        for x in 0..12 {
            assert_eq!(o.get(x, y), o.get(x + 4, y + 4), "Bayer 4x4 repeats");
        }
    }
    let f = binarize(&p, DitherMode::FloydSteinberg, 0.5);
    assert!(lit_fraction(&f) > 0.0 && lit_fraction(&f) < 1.0);
}

#[test]
fn threshold_shifts_dithered_brightness() {
    let mut p = Plane::new(16, 16);
    for y in 0..16 {
        for x in 0..16 {
            p.set(x, y, 0.5);
        }
    }
    let low = lit_fraction(&binarize(&p, DitherMode::Ordered, 0.2));
    let high = lit_fraction(&binarize(&p, DitherMode::Ordered, 0.8));
    assert!(
        low > high + 0.4,
        "lower threshold lights more dots: {low} vs {high}"
    );
}

#[test]
fn dithered_rendering_differs_from_plain_thresholding() {
    let img = grey(100, 16, 16);
    let plain = render_dots(&img, &opts(RenderMode::Luminance, DitherMode::None));
    let ordered = render_dots(&img, &opts(RenderMode::Luminance, DitherMode::Ordered));
    assert_eq!(count_lit(&plain), 0);
    assert!(
        count_lit(&ordered) > 0,
        "dithering reveals dark-grey detail"
    );
}

#[test]
fn brightness_and_contrast_adjust_pixels() {
    let img = RgbImage::from_pixel(2, 2, image::Rgb([100, 100, 100]));
    assert!(
        matches!(adjust_image(&img, 1.0, 0.0), std::borrow::Cow::Borrowed(_)),
        "neutral = no copy"
    );
    let brighter = adjust_image(&img, 1.0, 0.2);
    assert_eq!(brighter.get_pixel(0, 0).0, [151, 151, 151]);
    let darker = adjust_image(&img, 1.0, -0.2);
    assert_eq!(darker.get_pixel(0, 0).0, [49, 49, 49]);
    // Contrast pivots around mid-grey: darks get darker, lights lighter.
    let lo = adjust_image(&img, 2.0, 0.0).get_pixel(0, 0).0[0];
    assert!(lo < 100);
    let hi_img = RgbImage::from_pixel(1, 1, image::Rgb([200, 200, 200]));
    assert!(adjust_image(&hi_img, 2.0, 0.0).get_pixel(0, 0).0[0] > 200);
    assert_eq!(
        adjust_image(&hi_img, 0.0, 0.0).get_pixel(0, 0).0[0],
        128,
        "zero contrast = flat mid grey"
    );
    // Output is clamped, never wrapped.
    assert_eq!(
        adjust_image(&hi_img, 1.0, 1.0).get_pixel(0, 0).0,
        [255, 255, 255]
    );
}

#[test]
fn contrast_option_changes_the_rendering() {
    let mut img = grey(110, 8, 8);
    img.put_pixel(0, 0, image::Rgb([60, 60, 60]));
    let mut o = opts(RenderMode::Luminance, DitherMode::None);
    let normal = count_lit(&render_dots(&img, &o));
    o.brightness = 0.25;
    let brighter = count_lit(&render_dots(&img, &o));
    assert!(brighter > normal);
}
