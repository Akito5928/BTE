use bte::render::braille::BrailleMask;
use bte::render::color::Rgb;
use bte::render::export::{HtmlOptions, TextOptions, to_html};
use bte::render::frame::{Cell, CellFrame};

fn lit(mask: u8, c: Rgb) -> Cell {
    Cell::from_mask(BrailleMask::new(mask), c, None)
}

fn sample() -> CellFrame {
    // Row 0: [red][blank][red][green]   Row 1: all blank   Row 2: [blank][blue]
    let red = Rgb::new(255, 0, 0);
    let mut f = CellFrame::new(4, 3);
    f.set(0, 0, lit(0x01, red));
    f.set(2, 0, lit(0xFF, red));
    f.set(3, 0, lit(0x0F, Rgb::new(0, 255, 0)));
    f.set(1, 2, lit(0x80, Rgb::new(0, 0, 255)));
    f
}

#[test]
fn plain_text_uses_spaces_and_trims_trailing_blanks() {
    let text = sample().to_plain_text(TextOptions::default());
    assert_eq!(text, "⠁ ⣿⠏\n\n ⢀\n");
}

#[test]
fn plain_text_can_use_the_blank_braille_pattern() {
    let text = sample().to_plain_text(TextOptions {
        blank_braille: true,
    });
    assert_eq!(
        text,
        "⠁\u{2800}⣿⠏\n\u{2800}\u{2800}\u{2800}\u{2800}\n\u{2800}⢀\u{2800}\u{2800}\n"
    );
    for line in text.lines() {
        assert_eq!(line.chars().count(), 4, "every row has the full width");
    }
}

#[test]
fn plain_text_matches_the_ansi_output_without_escape_codes() {
    let f = sample();
    let ansi = f.to_ansi(0);
    let mut stripped = String::new();
    let mut chars = ansi.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for n in chars.by_ref() {
                if n == 'm' {
                    break;
                }
            }
        } else {
            stripped.push(c);
        }
    }
    assert_eq!(f.to_plain_text(TextOptions::default()), stripped);
}

#[test]
fn html_groups_same_coloured_runs_and_skips_blank_cells() {
    let html = to_html(&sample(), &HtmlOptions::default());
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<meta charset=\"utf-8\">"));
    // Row 0: red run covers the blank between the two red cells, then green.
    assert!(
        html.contains(
            "<span style=\"color:#ff0000\">⠁ ⣿</span><span style=\"color:#00ff00\">⠏</span>\n"
        ),
        "{html}"
    );
    assert!(html.contains("\n\n"), "the empty row stays empty");
    assert!(html.contains(" <span style=\"color:#0000ff\">⢀</span>\n"));
    assert!(html.contains("background:#000000"));
}

#[test]
fn html_mono_and_options() {
    let opts = HtmlOptions {
        title: "a <b> & \"c\"".to_owned(),
        background: Rgb::new(16, 32, 48),
        mono: Some(Rgb::WHITE),
        font_size_px: 9,
    };
    let html = to_html(&sample(), &opts);
    assert!(html.contains("<title>a &lt;b&gt; &amp; &quot;c&quot;</title>"));
    assert!(html.contains("background:#102030"));
    assert!(html.contains("font-size:9px"));
    // One colour only, so each row has at most one span.
    assert_eq!(html.matches("color:#ffffff\"").count(), 2);
    assert!(!html.contains("#ff0000"));
}

#[test]
fn empty_frames_export_cleanly() {
    let f = CellFrame::new(0, 0);
    assert_eq!(f.to_plain_text(TextOptions::default()), "");
    assert!(to_html(&f, &HtmlOptions::default()).contains("<pre></pre>"));
}
