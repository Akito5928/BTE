//! Double-buffered differential rendering.
//!
//! The differ remembers the previous frame and produces the minimal escape
//! sequence string that turns it into the next one. The whole output for a
//! frame is built in one `String`, so the caller writes it in a single
//! operation.

use crate::render::color::{
    ColorDepth, color_key, default_background_sequence, push_background, push_foreground,
    reset_sequence,
};
use crate::render::frame::{Cell, CellFrame};

/// Thresholds (fraction of changed cells) selecting the update strategy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiffConfig {
    /// Below this ratio only changed cells are written.
    pub cell_threshold: f64,
    /// Below this ratio whole changed rows are written; at or above it the
    /// entire frame is rewritten.
    pub row_threshold: f64,
}

impl Default for DiffConfig {
    fn default() -> Self {
        Self {
            cell_threshold: 0.35,
            row_threshold: 0.75,
        }
    }
}

/// Update strategy chosen for a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    /// Nothing changed.
    None,
    /// Individual cells.
    Cells,
    /// Whole rows.
    Rows,
    /// The entire frame.
    Full,
}

/// Outcome of one [`FrameDiffer::render`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffResult {
    /// Strategy used.
    pub mode: DiffMode,
    /// Cells that differ from the previous frame.
    pub changed_cells: usize,
    /// Cells in the frame.
    pub total_cells: usize,
}

/// Tracks the previous frame and builds update sequences.
#[derive(Debug)]
pub struct FrameDiffer {
    previous: Option<CellFrame>,
    origin: (u16, u16),
    depth: ColorDepth,
    config: DiffConfig,
    needs_clear: bool,
}

/// Whether two cells look identical at `depth`.
pub fn cells_equal(a: &Cell, b: &Cell, depth: ColorDepth) -> bool {
    if a.braille != b.braille {
        return false;
    }
    let bg = |c: &Cell| c.background.map(|x| color_key(depth, x));
    if bg(a) != bg(b) {
        return false;
    }
    a.braille == ' ' || color_key(depth, a.foreground) == color_key(depth, b.foreground)
}

impl FrameDiffer {
    /// Creates a differ whose first frame is drawn completely.
    pub fn new(depth: ColorDepth, config: DiffConfig) -> Self {
        Self {
            previous: None,
            origin: (0, 0),
            depth,
            config,
            needs_clear: true,
        }
    }

    /// Forgets the previous frame; the next render clears and redraws all.
    pub fn invalidate(&mut self) {
        self.previous = None;
        self.needs_clear = true;
    }

    /// Sets the screen position (column, row) of the frame's top-left cell.
    pub fn set_origin(&mut self, origin: (u16, u16)) {
        if self.origin != origin {
            self.origin = origin;
            self.invalidate();
        }
    }

    /// Changes the colour depth (forces a full redraw).
    pub fn set_depth(&mut self, depth: ColorDepth) {
        if self.depth != depth {
            self.depth = depth;
            self.invalidate();
        }
    }

    fn changed_rows(&self, frame: &CellFrame) -> Option<(Vec<Vec<usize>>, usize)> {
        let prev = self.previous.as_ref()?;
        if prev.cols() != frame.cols() || prev.rows() != frame.rows() {
            return None;
        }
        let mut total = 0;
        let rows = (0..frame.rows())
            .map(|r| {
                let cols: Vec<usize> = (0..frame.cols())
                    .filter(|&c| match (prev.get(c, r), frame.get(c, r)) {
                        (Some(a), Some(b)) => !cells_equal(a, b, self.depth),
                        _ => true,
                    })
                    .collect();
                total += cols.len();
                cols
            })
            .collect();
        Some((rows, total))
    }

    /// Appends the update for `frame` to `out` and remembers `frame`.
    pub fn render(&mut self, frame: &CellFrame, out: &mut String) -> DiffResult {
        let total_cells = frame.cols() * frame.rows();
        let mut writer = Painter::new(self.depth, self.origin, out);

        let result = match self.changed_rows(frame) {
            None => {
                if self.needs_clear {
                    writer.out.push_str("\x1b[2J");
                    self.needs_clear = false;
                }
                for r in 0..frame.rows() {
                    writer.row(frame, r);
                }
                DiffResult {
                    mode: DiffMode::Full,
                    changed_cells: total_cells,
                    total_cells,
                }
            }
            Some((rows, changed)) => {
                let ratio = if total_cells == 0 {
                    0.0
                } else {
                    changed as f64 / total_cells as f64
                };
                let mode = if changed == 0 {
                    DiffMode::None
                } else if ratio < self.config.cell_threshold {
                    DiffMode::Cells
                } else if ratio < self.config.row_threshold {
                    DiffMode::Rows
                } else {
                    DiffMode::Full
                };
                match mode {
                    DiffMode::None => {}
                    DiffMode::Cells => {
                        for (r, cols) in rows.iter().enumerate() {
                            let mut last: Option<usize> = None;
                            for &c in cols {
                                if last != Some(c.wrapping_sub(1)) || last.is_none() {
                                    writer.move_to(c, r);
                                }
                                if let Some(cell) = frame.get(c, r) {
                                    writer.cell(cell);
                                }
                                last = Some(c);
                            }
                        }
                    }
                    DiffMode::Rows => {
                        for (r, cols) in rows.iter().enumerate() {
                            if !cols.is_empty() {
                                writer.row(frame, r);
                            }
                        }
                    }
                    DiffMode::Full => {
                        for r in 0..frame.rows() {
                            writer.row(frame, r);
                        }
                    }
                }
                DiffResult {
                    mode,
                    changed_cells: changed,
                    total_cells,
                }
            }
        };
        writer.finish();
        self.previous = Some(frame.clone());
        result
    }
}

struct Painter<'a> {
    out: &'a mut String,
    origin: (u16, u16),
    depth: ColorDepth,
    fg: Option<u32>,
    bg: Option<Option<u32>>,
    touched: bool,
}

impl<'a> Painter<'a> {
    fn new(depth: ColorDepth, origin: (u16, u16), out: &'a mut String) -> Self {
        Self {
            out,
            origin,
            depth,
            fg: None,
            bg: None,
            touched: false,
        }
    }

    fn move_to(&mut self, col: usize, row: usize) {
        use std::fmt::Write;
        let _ = write!(
            self.out,
            "\x1b[{};{}H",
            usize::from(self.origin.1) + row + 1,
            usize::from(self.origin.0) + col + 1
        );
    }

    fn row(&mut self, frame: &CellFrame, row: usize) {
        self.move_to(0, row);
        for col in 0..frame.cols() {
            if let Some(cell) = frame.get(col, row) {
                self.cell(cell);
            }
        }
    }

    fn cell(&mut self, cell: &Cell) {
        let want_bg = cell.background.map(|c| color_key(self.depth, c));
        if self.bg.unwrap_or(None) != want_bg || (self.bg.is_none() && want_bg.is_some()) {
            match cell.background {
                Some(c) => push_background(self.out, self.depth, c),
                None => self.out.push_str(default_background_sequence()),
            }
            self.bg = Some(want_bg);
            self.touched = true;
        }
        if cell.braille != ' ' {
            let key = color_key(self.depth, cell.foreground);
            if self.fg != Some(key) {
                push_foreground(self.out, self.depth, cell.foreground);
                self.fg = Some(key);
                self.touched = true;
            }
        }
        self.out.push(cell.braille);
    }

    fn finish(&mut self) {
        if self.touched && self.depth != ColorDepth::Mono {
            self.out.push_str(reset_sequence());
        }
    }
}
