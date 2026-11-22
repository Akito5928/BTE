use bte::render::braille::BrailleMask;
use bte::render::color::Rgb;
use bte::render::frame::{Cell, CellFrame};

fn lit(color: Rgb) -> Cell {
    Cell::from_mask(BrailleMask::FULL, color, None)
}

#[test]
fn empty_frame_prints_only_newlines() {
    let frame = CellFrame::new(3, 2);
    assert_eq!(frame.to_ansi(0), "\n\n");
}

#[test]
fn rows_end_with_reset_and_newline() {
    let mut frame = CellFrame::new(1, 1);
    frame.set(0, 0, lit(Rgb::new(1, 2, 3)));
    assert_eq!(frame.to_ansi(0), "\x1b[38;2;1;2;3m⣿\x1b[0m\n");
}

#[test]
fn unchanged_colours_are_not_resent() {
    let mut frame = CellFrame::new(3, 1);
    let red = Rgb::new(255, 0, 0);
    let blue = Rgb::new(0, 0, 255);
    frame.set(0, 0, lit(red));
    frame.set(1, 0, lit(red));
    frame.set(2, 0, lit(blue));
    let text = frame.to_ansi(0);
    assert_eq!(text.matches("38;2;255;0;0").count(), 1);
    assert_eq!(text.matches("38;2;0;0;255").count(), 1);
    assert_eq!(text, "\x1b[38;2;255;0;0m⣿⣿\x1b[38;2;0;0;255m⣿\x1b[0m\n");
}

#[test]
fn blank_cells_are_plain_spaces_without_escape_codes() {
    let mut frame = CellFrame::new(4, 1);
    frame.set(1, 0, lit(Rgb::WHITE));
    let text = frame.to_ansi(0);
    assert_eq!(text, " \x1b[38;2;255;255;255m⣿\x1b[0m\n"); // trailing blanks trimmed
}

#[test]
fn left_padding_applies_only_to_non_empty_rows() {
    let mut frame = CellFrame::new(2, 2);
    frame.set(0, 0, lit(Rgb::WHITE));
    let text = frame.to_ansi(3);
    assert_eq!(text, "   \x1b[38;2;255;255;255m⣿\x1b[0m\n\n");
}

#[test]
fn colour_state_resets_between_rows() {
    let mut frame = CellFrame::new(1, 2);
    frame.set(0, 0, lit(Rgb::WHITE));
    frame.set(0, 1, lit(Rgb::WHITE));
    // Each row re-sends the colour because the previous row ended with a reset.
    assert_eq!(frame.to_ansi(0).matches("38;2;255;255;255").count(), 2);
}

#[test]
fn backgrounds_are_emitted_and_restored() {
    let mut frame = CellFrame::new(3, 1);
    let bg = Rgb::new(9, 9, 9);
    frame.set(
        0,
        0,
        Cell {
            braille: ' ',
            foreground: Rgb::BLACK,
            background: Some(bg),
        },
    );
    frame.set(2, 0, lit(Rgb::WHITE));
    let text = frame.to_ansi(0);
    assert!(text.starts_with("\x1b[48;2;9;9;9m "));
    assert!(text.contains("\x1b[49m")); // back to the default background
    assert!(text.ends_with("\x1b[0m\n"));
}

#[test]
fn out_of_range_access_is_ignored() {
    let mut frame = CellFrame::new(2, 2);
    frame.set(5, 5, lit(Rgb::WHITE));
    assert!(frame.get(5, 5).is_none());
    assert_eq!(frame.to_ansi(0), "\n\n");
}
