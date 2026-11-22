//! Cell frames: the terminal-sized result of rendering one image.

use super::braille::BrailleMask;
use super::color::{
    ColorDepth, Rgb, color_key, default_background_sequence, push_background, push_foreground,
    reset_sequence,
};

/// One terminal cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// Character to print (a space for an empty cell, else a Braille pattern).
    pub braille: char,
    /// Colour of the lit dots.
    pub foreground: Rgb,
    /// Cell background; `None` keeps the terminal's own background.
    pub background: Option<Rgb>,
}

impl Cell {
    /// An empty cell: a plain space with no colour.
    pub const EMPTY: Cell = Cell {
        braille: ' ',
        foreground: Rgb::BLACK,
        background: None,
    };

    /// Builds a cell from a mask; an empty mask yields [`Cell::EMPTY`].
    pub fn from_mask(mask: BrailleMask, foreground: Rgb, background: Option<Rgb>) -> Self {
        if mask.is_empty() && background.is_none() {
            return Cell::EMPTY;
        }
        Cell {
            braille: mask.to_display_char(),
            foreground,
            background,
        }
    }

    fn is_blank(&self) -> bool {
        self.braille == ' ' && self.background.is_none()
    }
}

/// A grid of cells in row-major order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellFrame {
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
}

impl CellFrame {
    /// Creates a frame filled with empty cells.
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols,
            rows,
            cells: vec![Cell::EMPTY; cols * rows],
        }
    }

    /// Number of columns.
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Number of rows.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Cell at `(col, row)`, if inside the frame.
    pub fn get(&self, col: usize, row: usize) -> Option<&Cell> {
        (col < self.cols && row < self.rows).then(|| &self.cells[row * self.cols + col])
    }

    /// Replaces the cell at `(col, row)`; ignored when outside the frame.
    pub fn set(&mut self, col: usize, row: usize, cell: Cell) {
        if col < self.cols && row < self.rows {
            self.cells[row * self.cols + col] = cell;
        }
    }

    /// Serialises the frame to text with ANSI True Color sequences.
    ///
    /// Colour codes are only sent when they change, every row ends with a
    /// reset and a newline, and trailing blank cells are dropped. `left_pad`
    /// spaces are inserted before every row (used for centring).
    pub fn to_ansi(&self, left_pad: usize) -> String {
        self.to_ansi_with_depth(left_pad, ColorDepth::TrueColor)
    }

    /// Like [`CellFrame::to_ansi`] for an explicit colour depth.
    pub fn to_ansi_with_depth(&self, left_pad: usize, depth: ColorDepth) -> String {
        let mut out = String::with_capacity(self.cols * self.rows * 8);
        for row in 0..self.rows {
            let cells = &self.cells[row * self.cols..(row + 1) * self.cols];
            let used = cells
                .iter()
                .rposition(|c| !c.is_blank())
                .map_or(0, |i| i + 1);
            if used > 0 {
                out.extend(std::iter::repeat_n(' ', left_pad));
            }
            let mut fg: Option<u32> = None;
            let mut bg: Option<Option<u32>> = None;
            let mut touched = false;
            for cell in &cells[..used] {
                let want_bg = cell.background.map(|c| color_key(depth, c));
                if want_bg != bg.unwrap_or(None) {
                    match cell.background {
                        Some(color) => push_background(&mut out, depth, color),
                        None => out.push_str(default_background_sequence()),
                    }
                    bg = Some(want_bg);
                    touched = true;
                }
                if cell.braille != ' ' {
                    let key = color_key(depth, cell.foreground);
                    if fg != Some(key) {
                        push_foreground(&mut out, depth, cell.foreground);
                        fg = Some(key);
                        touched = true;
                    }
                }
                out.push(cell.braille);
            }
            if touched && depth != ColorDepth::Mono {
                out.push_str(reset_sequence());
            }
            out.push('\n');
        }
        out
    }
}
