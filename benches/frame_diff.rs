//! Cost of differential rendering. Run with `cargo bench --bench frame_diff`.

use std::hint::black_box;
use std::time::Instant;

use bte::render::braille::BrailleMask;
use bte::render::color::{ColorDepth, Rgb};
use bte::render::frame::{Cell, CellFrame};
use bte::terminal::diff::{DiffConfig, FrameDiffer};

fn frame(cols: usize, rows: usize, seed: usize, changed_percent: usize) -> CellFrame {
    let mut f = CellFrame::new(cols, rows);
    for r in 0..rows {
        for c in 0..cols {
            let idx = r * cols + c;
            let salt = if idx % 100 < changed_percent { seed } else { 0 };
            let v = ((idx * 7 + salt * 13) % 255) as u8;
            f.set(
                c,
                r,
                Cell::from_mask(BrailleMask::new(v | 1), Rgb::new(v, 255 - v, 128), None),
            );
        }
    }
    f
}

fn main() {
    println!("frame_diff: previous frame -> escape sequence");
    let (cols, rows) = (160, 45);
    for percent in [0usize, 5, 35, 75, 100] {
        let a = frame(cols, rows, 0, 0);
        let b = frame(cols, rows, 1, percent);
        let mut differ = FrameDiffer::new(ColorDepth::TrueColor, DiffConfig::default());
        let mut out = String::new();
        differ.render(&a, &mut out);
        let iters = 400;
        let mut bytes = 0;
        let start = Instant::now();
        for i in 0..iters {
            out.clear();
            let (x, y) = if i % 2 == 0 { (&b, &a) } else { (&a, &b) };
            let _ = y;
            black_box(differ.render(black_box(x), &mut out));
            bytes = out.len();
        }
        let per = start.elapsed().as_secs_f64() / f64::from(iters);
        println!(
            "  {cols}x{rows} {percent:>3}% changed: {:>7.1} us/frame, {bytes:>7} bytes",
            per * 1e6
        );
    }
}
