//! Text and HTML export of a [`CellFrame`].
//!
//! Both formats are produced from the very same cells that the terminal and
//! the web canvas draw, so what is copied or saved always matches what is on
//! screen.

use super::braille::mask_to_char;
use super::color::Rgb;
use super::frame::CellFrame;

/// Options for [`CellFrame::to_plain_text`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextOptions {
    /// Write empty cells as the blank Braille pattern U+2800 instead of a
    /// space. Keeps columns aligned where trailing spaces are stripped or
    /// the font gives spaces a different width, and keeps every row the same
    /// length.
    pub blank_braille: bool,
}

/// Options for [`to_html`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlOptions {
    /// Page title.
    pub title: String,
    /// Page background colour.
    pub background: Rgb,
    /// Draw everything in this colour instead of the per-cell colours.
    pub mono: Option<Rgb>,
    /// Font size in CSS pixels.
    pub font_size_px: u32,
}

impl Default for HtmlOptions {
    fn default() -> Self {
        Self {
            title: "BTE".to_owned(),
            background: Rgb::BLACK,
            mono: None,
            font_size_px: 12,
        }
    }
}

impl CellFrame {
    /// The frame as plain Braille text, one line per row, without colour.
    ///
    /// Empty cells are spaces (trailing ones are dropped, as in terminal
    /// output) unless `blank_braille` is set, in which case every row is
    /// padded to the full width with U+2800.
    pub fn to_plain_text(&self, options: TextOptions) -> String {
        let blank = if options.blank_braille {
            mask_to_char(0)
        } else {
            ' '
        };
        let mut out = String::with_capacity(self.cols() * self.rows() * 3 + self.rows());
        for row in 0..self.rows() {
            let cells: Vec<char> = (0..self.cols())
                .map(|col| match self.get(col, row) {
                    Some(c) if c.braille != ' ' => c.braille,
                    _ => blank,
                })
                .collect();
            let used = if options.blank_braille {
                cells.len()
            } else {
                cells.iter().rposition(|&c| c != ' ').map_or(0, |i| i + 1)
            };
            out.extend(&cells[..used]);
            out.push('\n');
        }
        out
    }
}

fn css_color(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// A complete, self-contained HTML document showing the frame in colour.
///
/// Consecutive cells of the same colour share one `<span>`; empty cells never
/// start a new span.
pub fn to_html(frame: &CellFrame, options: &HtmlOptions) -> String {
    let mut body = String::with_capacity(frame.cols() * frame.rows() * 4);
    for row in 0..frame.rows() {
        let used = (0..frame.cols())
            .rposition(|c| frame.get(c, row).is_some_and(|cell| cell.braille != ' '))
            .map_or(0, |i| i + 1);
        let mut open: Option<Rgb> = None;
        for col in 0..used {
            let Some(cell) = frame.get(col, row) else {
                continue;
            };
            if cell.braille == ' ' {
                body.push(' ');
                continue;
            }
            let color = options.mono.unwrap_or(cell.foreground);
            if open != Some(color) {
                if open.is_some() {
                    body.push_str("</span>");
                }
                body.push_str("<span style=\"color:");
                body.push_str(&css_color(color));
                body.push_str("\">");
                open = Some(color);
            }
            body.push(cell.braille);
        }
        if open.is_some() {
            body.push_str("</span>");
        }
        body.push('\n');
    }
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<style>\n\
         html,body{{margin:0;background:{bg}}}\n\
         pre{{margin:0;padding:16px;color:#ffffff;font-family:\"DejaVu Sans Mono\",\"Cascadia Mono\",\
         \"Noto Sans Symbols 2\",\"Segoe UI Symbol\",Menlo,Consolas,monospace;\
         font-size:{size}px;line-height:1.15;letter-spacing:0;overflow:auto}}\n\
         </style>\n</head>\n<body>\n<pre>{body}</pre>\n</body>\n</html>\n",
        title = escape_html(&options.title),
        bg = css_color(options.background),
        size = options.font_size_px,
        body = body,
    )
}
