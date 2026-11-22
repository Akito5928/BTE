use bte::config::{FitMode, ScaleFilter};
use bte::render::resize::{CropRect, plan_placement, resize_to_placement};
use bte::terminal::CanvasSize;
use image::RgbImage;

fn canvas(cols: u16, rows: u16) -> CanvasSize {
    CanvasSize { cols, rows }
}

/// Physical width / height of the dot grid for a given cell aspect.
fn physical_aspect(dots_w: u32, dots_h: u32, cell_aspect: f64) -> f64 {
    f64::from(dots_w) / f64::from(dots_h) * (2.0 * cell_aspect)
}

#[test]
fn contain_preserves_source_aspect_ratio() {
    for (sw, sh) in [(100, 100), (1920, 1080), (1080, 1920), (300, 50), (7, 900)] {
        for (cols, rows) in [(80, 24), (120, 29), (40, 40), (10, 3)] {
            let p = plan_placement(sw, sh, canvas(cols, rows), 0.5, FitMode::Contain);
            assert!(p.crop.is_none());
            assert!(p.dots_w <= u32::from(cols) * 2 && p.dots_h <= u32::from(rows) * 4);
            assert!(p.dots_w >= 1 && p.dots_h >= 1);
            if p.dots_w == 1 || p.dots_h == 1 {
                // Below one dot of resolution the ratio cannot be represented.
                continue;
            }
            let got = physical_aspect(p.dots_w, p.dots_h, 0.5);
            let want = f64::from(sw) / f64::from(sh);
            // Rounding to whole dots allows a small error (one dot on the short side).
            let tolerance = 1.5 / f64::from(p.dots_w.min(p.dots_h));
            assert!(
                (got / want - 1.0).abs() <= tolerance,
                "{sw}x{sh} in {cols}x{rows}: got {got}, want {want}"
            );
        }
    }
}

#[test]
fn contain_fills_one_axis_completely() {
    let p = plan_placement(1920, 1080, canvas(80, 24), 0.5, FitMode::Contain);
    assert_eq!(p.dots_w, 160); // width-limited: 16:9 is wide
    assert_eq!(p.dots_h, 90);

    let p = plan_placement(1080, 1920, canvas(80, 24), 0.5, FitMode::Contain);
    assert_eq!(p.dots_h, 96); // height-limited: portrait
    assert_eq!(p.dots_w, 54);
}

#[test]
fn square_image_is_square_on_screen_with_default_cell_ratio() {
    let p = plan_placement(500, 500, canvas(80, 24), 0.5, FitMode::Contain);
    assert_eq!((p.dots_w, p.dots_h), (96, 96));
    assert_eq!(p.cells(), (48, 24)); // 48 cols * 0.5 == 24 rows
}

#[test]
fn cell_aspect_changes_the_result() {
    let narrow = plan_placement(500, 500, canvas(80, 24), 0.4, FitMode::Contain);
    let wide = plan_placement(500, 500, canvas(80, 24), 0.6, FitMode::Contain);
    // Narrower cells need more columns to look square.
    assert!(narrow.dots_w > wide.dots_w);
    assert!((physical_aspect(narrow.dots_w, narrow.dots_h, 0.4) - 1.0).abs() < 0.02);
    assert!((physical_aspect(wide.dots_w, wide.dots_h, 0.6) - 1.0).abs() < 0.02);
}

#[test]
fn fill_uses_the_whole_canvas_without_cropping() {
    let p = plan_placement(1920, 1080, canvas(80, 24), 0.5, FitMode::Fill);
    assert_eq!((p.dots_w, p.dots_h), (160, 96));
    assert!(p.crop.is_none());
}

#[test]
fn cover_fills_canvas_and_crops_the_overflowing_axis() {
    // 16:9 source on a (physically) square canvas: sides are cropped.
    let p = plan_placement(1600, 900, canvas(48, 24), 0.5, FitMode::Cover);
    assert_eq!((p.dots_w, p.dots_h), (96, 96));
    let c = p.crop.expect("crop");
    assert_eq!((c.height, c.y), (900, 0));
    assert_eq!(c.width, 900);
    assert_eq!(c.x, 350); // centred

    // Portrait source on the same canvas: top and bottom are cropped.
    let p = plan_placement(900, 1600, canvas(48, 24), 0.5, FitMode::Cover);
    let c = p.crop.expect("crop");
    assert_eq!((c.width, c.x), (900, 0));
    assert_eq!(c.height, 900);
    assert_eq!(c.y, 350);
}

#[test]
fn cover_crop_matches_canvas_aspect() {
    let p = plan_placement(1000, 400, canvas(80, 24), 0.5, FitMode::Cover);
    let c: CropRect = p.crop.expect("crop");
    let crop_aspect = f64::from(c.width) / f64::from(c.height);
    let canvas_aspect = physical_aspect(160, 96, 0.5);
    assert!((crop_aspect / canvas_aspect - 1.0).abs() < 0.01);
    assert!(c.x + c.width <= 1000 && c.y + c.height <= 400);
}

#[test]
fn degenerate_sizes_never_produce_zero_dimensions() {
    for (sw, sh) in [(1, 1), (1, 10_000), (10_000, 1)] {
        for fit in [FitMode::Contain, FitMode::Cover, FitMode::Fill] {
            let p = plan_placement(sw, sh, canvas(1, 1), 0.5, fit);
            assert!(p.dots_w >= 1 && p.dots_h >= 1, "{sw}x{sh} {fit:?}");
            if let Some(c) = p.crop {
                assert!(c.width >= 1 && c.height >= 1);
                assert!(c.x + c.width <= sw && c.y + c.height <= sh);
            }
        }
    }
}

#[test]
fn resize_produces_the_planned_dimensions_for_every_filter() {
    let img = RgbImage::from_pixel(64, 32, image::Rgb([10, 20, 30]));
    for filter in [
        ScaleFilter::Lanczos3,
        ScaleFilter::Triangle,
        ScaleFilter::Nearest,
    ] {
        for fit in [FitMode::Contain, FitMode::Cover, FitMode::Fill] {
            let p = plan_placement(64, 32, canvas(10, 5), 0.5, fit);
            let out = resize_to_placement(&img, &p, filter);
            assert_eq!((out.width(), out.height()), (p.dots_w, p.dots_h));
            assert_eq!(out.get_pixel(0, 0).0, [10, 20, 30]);
        }
    }
}
