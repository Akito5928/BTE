use bte::render::braille::BrailleMask;
use bte::render::color::{ColorDepth, Rgb};
use bte::render::frame::{Cell, CellFrame};
use bte::terminal::diff::{DiffConfig, DiffMode, FrameDiffer, cells_equal};

fn lit(r: u8) -> Cell {
    Cell::from_mask(BrailleMask::FULL, Rgb::new(r, 0, 0), None)
}

fn frame(cols: usize, rows: usize, fill: impl Fn(usize, usize) -> Cell) -> CellFrame {
    let mut f = CellFrame::new(cols, rows);
    for r in 0..rows {
        for c in 0..cols {
            f.set(c, r, fill(c, r));
        }
    }
    f
}

fn differ() -> FrameDiffer {
    FrameDiffer::new(ColorDepth::TrueColor, DiffConfig::default())
}

#[test]
fn first_frame_clears_and_draws_everything() {
    let mut d = differ();
    let f = frame(4, 2, |_, _| lit(255));
    let mut out = String::new();
    let r = d.render(&f, &mut out);
    assert_eq!(r.mode, DiffMode::Full);
    assert_eq!(r.changed_cells, 8);
    assert!(out.starts_with("\x1b[2J"));
    assert_eq!(out.matches('⣿').count(), 8);
    assert!(out.ends_with("\x1b[0m"));
}

#[test]
fn identical_frames_produce_no_output() {
    let mut d = differ();
    let f = frame(4, 2, |c, _| lit(c as u8 * 10));
    let mut out = String::new();
    d.render(&f, &mut out);
    out.clear();
    let r = d.render(&f, &mut out);
    assert_eq!(r.mode, DiffMode::None);
    assert_eq!(r.changed_cells, 0);
    assert!(out.is_empty());
}

#[test]
fn few_changes_use_cell_updates_with_cursor_moves() {
    let mut d = differ();
    let a = frame(10, 10, |_, _| lit(100));
    let mut b = a.clone();
    b.set(3, 4, lit(200));
    b.set(4, 4, lit(200));
    b.set(7, 8, lit(50));
    let mut out = String::new();
    d.render(&a, &mut out);
    out.clear();
    let r = d.render(&b, &mut out);
    assert_eq!(r.mode, DiffMode::Cells);
    assert_eq!(r.changed_cells, 3);
    assert_eq!(out.matches('⣿').count(), 3);
    // Row 4 col 3 -> "\x1b[5;4H"; adjacent cell needs no second move.
    assert!(out.contains("\x1b[5;4H"));
    assert!(!out.contains("\x1b[5;5H"));
    assert!(out.contains("\x1b[9;8H"));
    assert!(!out.contains("\x1b[2J"));
}

#[test]
fn medium_changes_rewrite_whole_changed_rows() {
    let mut d = differ();
    let a = frame(10, 10, |_, _| lit(100));
    // Change half of the cells (the left 5 columns): 50% -> row mode.
    let b = frame(10, 10, |c, _| if c < 5 { lit(200) } else { lit(100) });
    let mut out = String::new();
    d.render(&a, &mut out);
    out.clear();
    let r = d.render(&b, &mut out);
    assert_eq!(r.mode, DiffMode::Rows);
    assert_eq!(r.changed_cells, 50);
    assert_eq!(
        out.matches('⣿').count(),
        100,
        "every cell of every changed row"
    );
}

#[test]
fn large_changes_redraw_everything_without_clearing() {
    let mut d = differ();
    let a = frame(10, 10, |_, _| lit(100));
    let b = frame(10, 10, |_, _| lit(200));
    let mut out = String::new();
    d.render(&a, &mut out);
    out.clear();
    let r = d.render(&b, &mut out);
    assert_eq!(r.mode, DiffMode::Full);
    assert!(!out.contains("\x1b[2J"));
    assert_eq!(out.matches('⣿').count(), 100);
}

#[test]
fn thresholds_are_configurable() {
    let cfg = DiffConfig {
        cell_threshold: 0.9,
        row_threshold: 0.95,
    };
    let mut d = FrameDiffer::new(ColorDepth::TrueColor, cfg);
    let a = frame(10, 10, |_, _| lit(100));
    let b = frame(10, 10, |c, _| if c < 5 { lit(200) } else { lit(100) });
    let mut out = String::new();
    d.render(&a, &mut out);
    out.clear();
    assert_eq!(d.render(&b, &mut out).mode, DiffMode::Cells);
}

#[test]
fn invalidate_forces_a_clear_and_full_redraw() {
    let mut d = differ();
    let f = frame(3, 3, |_, _| lit(1));
    let mut out = String::new();
    d.render(&f, &mut out);
    d.invalidate();
    out.clear();
    let r = d.render(&f, &mut out);
    assert_eq!(r.mode, DiffMode::Full);
    assert!(out.starts_with("\x1b[2J"));
}

#[test]
fn size_changes_redraw_everything() {
    let mut d = differ();
    let mut out = String::new();
    d.render(&frame(3, 3, |_, _| lit(1)), &mut out);
    out.clear();
    let r = d.render(&frame(4, 3, |_, _| lit(1)), &mut out);
    assert_eq!(r.mode, DiffMode::Full);
}

#[test]
fn origin_offsets_cursor_positions_and_change_invalidates() {
    let mut d = differ();
    d.set_origin((10, 5));
    let a = frame(3, 3, |_, _| lit(1));
    let mut out = String::new();
    d.render(&a, &mut out);
    assert!(
        out.contains("\x1b[6;11H"),
        "first row starts at row 6, col 11: {out:?}"
    );
    let mut b = a.clone();
    b.set(1, 1, lit(9));
    out.clear();
    d.render(&b, &mut out);
    assert!(out.contains("\x1b[7;12H"));
    d.set_origin((10, 5)); // unchanged: no invalidation
    out.clear();
    assert_eq!(d.render(&b, &mut out).mode, DiffMode::None);
    d.set_origin((0, 0));
    out.clear();
    assert!(d.render(&b, &mut out).mode == DiffMode::Full);
}

#[test]
fn colour_is_not_resent_for_runs_of_the_same_colour() {
    let mut d = differ();
    let f = frame(5, 1, |_, _| lit(77));
    let mut out = String::new();
    d.render(&f, &mut out);
    assert_eq!(out.matches("38;2;77;0;0").count(), 1);
}

#[test]
fn differences_below_the_colour_resolution_are_ignored() {
    // 256-colour mode cannot tell these apart, so nothing is rewritten.
    let mut d = FrameDiffer::new(ColorDepth::Ansi256, DiffConfig::default());
    let a = frame(2, 1, |_, _| lit(255));
    let mut b = a.clone();
    b.set(
        0,
        0,
        Cell::from_mask(BrailleMask::FULL, Rgb::new(254, 1, 0), None),
    );
    let mut out = String::new();
    d.render(&a, &mut out);
    out.clear();
    assert_eq!(d.render(&b, &mut out).mode, DiffMode::None);
    assert!(cells_equal(
        &a.get(0, 0).copied().unwrap(),
        &b.get(0, 0).copied().unwrap(),
        ColorDepth::Ansi256
    ));
    assert!(!cells_equal(
        &a.get(0, 0).copied().unwrap(),
        &b.get(0, 0).copied().unwrap(),
        ColorDepth::TrueColor
    ));
}

#[test]
fn mono_output_has_no_colour_codes() {
    let mut d = FrameDiffer::new(ColorDepth::Mono, DiffConfig::default());
    let mut out = String::new();
    d.render(&frame(2, 2, |_, _| lit(255)), &mut out);
    assert!(!out.contains("\x1b[3"), "{out:?}");
    assert!(!out.contains("\x1b[0m"));
}

#[test]
fn blank_cells_change_to_spaces() {
    let mut d = differ();
    let a = frame(3, 1, |_, _| lit(5));
    let mut b = a.clone();
    b.set(1, 0, Cell::EMPTY);
    let mut out = String::new();
    d.render(&a, &mut out);
    out.clear();
    d.render(&b, &mut out);
    assert!(out.contains("\x1b[1;2H "), "{out:?}");
}
