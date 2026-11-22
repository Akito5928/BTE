//! Cost of serialising a full frame to ANSI text, per colour depth.
//! Run with `cargo bench --bench ansi_output`.

use std::hint::black_box;
use std::time::Instant;

use bte::render::braille::BrailleMask;
use bte::render::color::{ColorDepth, Rgb};
use bte::render::frame::{Cell, CellFrame};

fn main() {
    println!("ansi_output: CellFrame -> text");
    let (cols, rows) = (160, 45);
    let mut f = CellFrame::new(cols, rows);
    for r in 0..rows {
        for c in 0..cols {
            let v = ((r * cols + c) * 11 % 255) as u8;
            f.set(
                c,
                r,
                Cell::from_mask(BrailleMask::new(v | 1), Rgb::new(v, 255 - v, 90), None),
            );
        }
    }
    for depth in [
        ColorDepth::TrueColor,
        ColorDepth::Ansi256,
        ColorDepth::Ansi16,
        ColorDepth::Mono,
    ] {
        let iters = 400;
        let mut len = 0;
        let start = Instant::now();
        for _ in 0..iters {
            len = black_box(black_box(&f).to_ansi_with_depth(0, depth)).len();
        }
        let per = start.elapsed().as_secs_f64() / f64::from(iters);
        println!(
            "  {cols}x{rows} {:<9} {:>7.1} us/frame, {len:>7} bytes",
            depth.label(),
            per * 1e6
        );
    }
}
