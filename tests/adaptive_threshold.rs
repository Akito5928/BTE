use bte::render::adaptive::{cell_mask, render_cells};
use bte::render::braille::{BrailleMask, Dot};
use bte::render::color::{
    Rgb, linear_to_srgb, perceptual_lightness, relative_luminance, srgb_to_linear,
};
use image::RgbImage;

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn luminance_of_black_and_white() {
    approx(relative_luminance(Rgb::BLACK), 0.0);
    approx(relative_luminance(Rgb::WHITE), 1.0);
}

#[test]
fn luminance_uses_rec709_weights_on_linear_rgb() {
    approx(relative_luminance(Rgb::new(255, 0, 0)), 0.2126);
    approx(relative_luminance(Rgb::new(0, 255, 0)), 0.7152);
    approx(relative_luminance(Rgb::new(0, 0, 255)), 0.0722);
}

#[test]
fn srgb_transfer_function_is_correct_and_invertible() {
    approx(srgb_to_linear(0), 0.0);
    approx(srgb_to_linear(255), 1.0);
    // sRGB 128 is about 21.6% linear light, not 50%.
    assert!((srgb_to_linear(128) - 0.2159).abs() < 1e-3);
    // Below the knee the curve is linear.
    approx(srgb_to_linear(10), (10.0 / 255.0) / 12.92);
    for v in 0..=255u8 {
        let back = linear_to_srgb(srgb_to_linear(v)) * 255.0;
        assert!((back - f64::from(v)).abs() < 1e-6, "{v}");
    }
}

#[test]
fn mid_grey_has_perceptual_lightness_near_one_half() {
    let l = perceptual_lightness(Rgb::new(128, 128, 128));
    assert!((l - 128.0 / 255.0).abs() < 1e-6, "{l}");
}

#[test]
fn flat_cells_use_the_global_threshold() {
    let bright = [Some(0.8); 8];
    let dark = [Some(0.2); 8];
    assert_eq!(cell_mask(&bright, 0.5), BrailleMask::FULL);
    assert_eq!(cell_mask(&dark, 0.5), BrailleMask::EMPTY);
    // Moving the threshold flips the decision.
    assert_eq!(cell_mask(&bright, 0.9), BrailleMask::EMPTY);
    assert_eq!(cell_mask(&dark, 0.1), BrailleMask::FULL);
}

#[test]
fn high_contrast_cells_adapt_to_their_own_mean() {
    // A dark-only region (all values far below the global 0.5) with a clear
    // internal edge: the bright side must still be lit.
    let mut cell = [Some(0.05); 8];
    for i in [3, 4, 5, 7] {
        cell[i] = Some(0.30);
    }
    let mask = cell_mask(&cell, 0.5);
    let expected = BrailleMask::from_dots([Dot::D4, Dot::D5, Dot::D6, Dot::D8]);
    assert_eq!(mask, expected);

    // Same shape but bright overall: the dark side stays off.
    let mut bright = [Some(0.95); 8];
    for i in [0, 1, 2, 6] {
        bright[i] = Some(0.70);
    }
    let mask = cell_mask(&bright, 0.5);
    assert_eq!(
        mask,
        BrailleMask::from_dots([Dot::D4, Dot::D5, Dot::D6, Dot::D8])
    );
}

#[test]
fn missing_dots_at_the_image_edge_are_never_lit() {
    let mut cell = [None; 8];
    cell[0] = Some(1.0);
    cell[1] = Some(1.0);
    let mask = cell_mask(&cell, 0.5);
    assert_eq!(mask, BrailleMask::from_dots([Dot::D1, Dot::D2]));
    assert_eq!(cell_mask(&[None; 8], 0.5), BrailleMask::EMPTY);
}

#[test]
fn render_cells_places_dots_in_the_right_positions() {
    // 2x4 image, only the top-left pixel (Dot 1) is white.
    let mut img = RgbImage::new(2, 4);
    img.put_pixel(0, 0, image::Rgb([255, 255, 255]));
    let frame = render_cells(&img, 0.5);
    assert_eq!((frame.cols(), frame.rows()), (1, 1));
    let cell = frame.get(0, 0).unwrap();
    assert_eq!(cell.braille, '⠁');
    assert_eq!(cell.foreground, Rgb::WHITE);
    assert_eq!(cell.background, None);

    // Bottom-right pixel -> Dot 8.
    let mut img = RgbImage::new(2, 4);
    img.put_pixel(1, 3, image::Rgb([200, 100, 50]));
    let frame = render_cells(&img, 0.4);
    let cell = frame.get(0, 0).unwrap();
    assert_eq!(cell.braille, '⢀');
    assert_eq!(cell.foreground, Rgb::new(200, 100, 50));
}

#[test]
fn render_cells_rounds_partial_cells_up_and_leaves_dark_cells_blank() {
    let img = RgbImage::from_pixel(3, 5, image::Rgb([0, 0, 0]));
    let frame = render_cells(&img, 0.5);
    assert_eq!((frame.cols(), frame.rows()), (2, 2));
    for row in 0..2 {
        for col in 0..2 {
            assert_eq!(frame.get(col, row).unwrap().braille, ' ');
        }
    }
    let white = RgbImage::from_pixel(3, 5, image::Rgb([255, 255, 255]));
    let frame = render_cells(&white, 0.5);
    // Interior cell is full; the right/bottom edge cells only light the
    // dots that exist (right column 2 dots wide would be 1 here).
    assert_eq!(frame.get(0, 0).unwrap().braille, '⣿');
    assert_eq!(frame.get(1, 0).unwrap().braille, '⡇'); // left column only
    assert_eq!(frame.get(0, 1).unwrap().braille, '⠉'); // top row only
}

#[test]
fn foreground_is_the_average_of_lit_pixels() {
    let mut img = RgbImage::new(2, 4);
    img.put_pixel(0, 0, image::Rgb([200, 0, 0]));
    img.put_pixel(1, 0, image::Rgb([255, 255, 255]));
    // Make the pair clearly lit relative to the rest.
    let frame = render_cells(&img, 0.3);
    let cell = frame.get(0, 0).unwrap();
    assert_eq!(cell.braille, mask_char(&[Dot::D1, Dot::D4]));
    assert_eq!(cell.foreground, Rgb::new(228, 128, 128)); // (200+255)/2 rounded, etc.
}

fn mask_char(dots: &[Dot]) -> char {
    BrailleMask::from_dots(dots.iter().copied()).to_char()
}
