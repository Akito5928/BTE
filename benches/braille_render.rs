//! Cost of converting one dot image to Braille cells, per render mode.
//! Run with `cargo bench --bench braille_render`.

use std::hint::black_box;
use std::time::Instant;

use bte::config::{DitherMode, FitMode, RenderMode, ScaleFilter};
use bte::render::color::Rgb;
use bte::render::{RenderOptions, render_dots};
use bte::terminal::CanvasSize;
use image::RgbImage;

fn test_image(cols: u32, rows: u32) -> RgbImage {
    RgbImage::from_fn(cols * 2, rows * 4, |x, y| {
        let r = ((x * 255) / (cols * 2)) as u8;
        let g = ((y * 255) / (rows * 4)) as u8;
        let b = (((x / 8 + y / 8) % 2) * 200) as u8;
        image::Rgb([r, g, b])
    })
}

fn main() {
    println!("braille_render: dot image -> cells (higher fps = better)");
    for (cols, rows) in [(80u16, 24u16), (120, 30), (160, 45)] {
        let img = test_image(u32::from(cols), u32::from(rows));
        for (name, mode, dither) in [
            ("adaptive", RenderMode::Adaptive, DitherMode::None),
            ("luminance", RenderMode::Luminance, DitherMode::None),
            ("edge", RenderMode::Edge, DitherMode::None),
            ("solid", RenderMode::Solid, DitherMode::None),
            ("ordered", RenderMode::Adaptive, DitherMode::Ordered),
            (
                "floyd-steinberg",
                RenderMode::Adaptive,
                DitherMode::FloydSteinberg,
            ),
        ] {
            let options = RenderOptions {
                canvas: CanvasSize { cols, rows },
                fit: FitMode::Fill,
                cell_aspect: 0.5,
                scale_filter: ScaleFilter::Nearest,
                threshold: 0.5,
                background: Rgb::BLACK,
                mode,
                dither,
                contrast: 1.0,
                brightness: 0.0,
            };
            for _ in 0..3 {
                black_box(render_dots(black_box(&img), &options));
            }
            let iters = 60;
            let start = Instant::now();
            for _ in 0..iters {
                black_box(render_dots(black_box(&img), &options));
            }
            let per = start.elapsed().as_secs_f64() / f64::from(iters);
            println!(
                "  {cols:>3}x{rows:<2} {name:<16} {:>7.3} ms/frame  ({:>7.0} fps)",
                per * 1e3,
                1.0 / per
            );
        }
    }
}
