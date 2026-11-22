//! Unicode Braille mask handling.
//!
//! A Braille cell is a 2 (columns) x 4 (rows) grid of dots. Dot numbering and
//! bit values follow the Unicode Braille Patterns block (U+2800..=U+28FF):
//!
//! ```text
//! Dot 1 (0x01)  Dot 4 (0x08)
//! Dot 2 (0x02)  Dot 5 (0x10)
//! Dot 3 (0x04)  Dot 6 (0x20)
//! Dot 7 (0x40)  Dot 8 (0x80)
//! ```

/// Code point of the empty Braille pattern (U+2800).
pub const BRAILLE_BASE: u32 = 0x2800;
/// Number of dot columns in one Braille cell.
pub const CELL_DOT_COLS: usize = 2;
/// Number of dot rows in one Braille cell.
pub const CELL_DOT_ROWS: usize = 4;

/// One of the eight dots of a Braille cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dot {
    /// Left column, row 0.
    D1,
    /// Left column, row 1.
    D2,
    /// Left column, row 2.
    D3,
    /// Right column, row 0.
    D4,
    /// Right column, row 1.
    D5,
    /// Right column, row 2.
    D6,
    /// Left column, row 3.
    D7,
    /// Right column, row 3.
    D8,
}

impl Dot {
    /// All dots in numerical order.
    pub const ALL: [Dot; 8] = [
        Dot::D1,
        Dot::D2,
        Dot::D3,
        Dot::D4,
        Dot::D5,
        Dot::D6,
        Dot::D7,
        Dot::D8,
    ];

    /// Bit value of this dot inside the mask.
    pub const fn bit(self) -> u8 {
        match self {
            Dot::D1 => 0x01,
            Dot::D2 => 0x02,
            Dot::D3 => 0x04,
            Dot::D4 => 0x08,
            Dot::D5 => 0x10,
            Dot::D6 => 0x20,
            Dot::D7 => 0x40,
            Dot::D8 => 0x80,
        }
    }

    /// Position as `(column, row)` with column in `0..2` and row in `0..4`.
    pub const fn position(self) -> (usize, usize) {
        match self {
            Dot::D1 => (0, 0),
            Dot::D2 => (0, 1),
            Dot::D3 => (0, 2),
            Dot::D4 => (1, 0),
            Dot::D5 => (1, 1),
            Dot::D6 => (1, 2),
            Dot::D7 => (0, 3),
            Dot::D8 => (1, 3),
        }
    }

    /// Dot at `(column, row)`, or `None` when the position is outside the cell.
    pub const fn at(col: usize, row: usize) -> Option<Dot> {
        match (col, row) {
            (0, 0) => Some(Dot::D1),
            (0, 1) => Some(Dot::D2),
            (0, 2) => Some(Dot::D3),
            (1, 0) => Some(Dot::D4),
            (1, 1) => Some(Dot::D5),
            (1, 2) => Some(Dot::D6),
            (0, 3) => Some(Dot::D7),
            (1, 3) => Some(Dot::D8),
            _ => None,
        }
    }
}

/// Bit mask describing which dots of a Braille cell are lit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct BrailleMask(u8);

impl BrailleMask {
    /// No dot lit.
    pub const EMPTY: BrailleMask = BrailleMask(0x00);
    /// All eight dots lit.
    pub const FULL: BrailleMask = BrailleMask(0xFF);

    /// Wraps a raw mask value.
    pub const fn new(bits: u8) -> Self {
        BrailleMask(bits)
    }

    /// Raw mask value.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns a copy with `dot` lit.
    pub const fn with(self, dot: Dot) -> Self {
        BrailleMask(self.0 | dot.bit())
    }

    /// Lights `dot`.
    pub fn set(&mut self, dot: Dot) {
        self.0 |= dot.bit();
    }

    /// Whether `dot` is lit.
    pub const fn contains(self, dot: Dot) -> bool {
        self.0 & dot.bit() != 0
    }

    /// Whether no dot is lit.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Builds a mask from a list of lit dots.
    pub fn from_dots<I: IntoIterator<Item = Dot>>(dots: I) -> Self {
        dots.into_iter().fold(Self::EMPTY, Self::with)
    }

    /// Builds a mask from a 4-row x 2-column grid (`grid[row][col]`).
    pub fn from_grid(grid: [[bool; CELL_DOT_COLS]; CELL_DOT_ROWS]) -> Self {
        let mut mask = Self::EMPTY;
        for (row, cols) in grid.iter().enumerate() {
            for (col, &lit) in cols.iter().enumerate() {
                if lit && let Some(dot) = Dot::at(col, row) {
                    mask.set(dot);
                }
            }
        }
        mask
    }

    /// The Unicode Braille character for this mask (U+2800 for an empty mask).
    pub const fn to_char(self) -> char {
        mask_to_char(self.0)
    }

    /// The character to print on screen (a plain space for an empty mask).
    pub const fn to_display_char(self) -> char {
        mask_to_display_char(self.0)
    }
}

impl From<u8> for BrailleMask {
    fn from(bits: u8) -> Self {
        BrailleMask(bits)
    }
}

/// Converts a mask to its Unicode Braille Pattern character.
///
/// Every value from `0x00` to `0xFF` maps to the code point
/// `0x2800 + mask`; mask `0x00` yields the blank pattern U+2800, *not* a
/// space. Use [`mask_to_display_char`] for on-screen output.
pub const fn mask_to_char(mask: u8) -> char {
    // 0x2800..=0x28FF is entirely inside the Braille block, so the fallback
    // is unreachable; it only exists to avoid a panic path.
    match char::from_u32(BRAILLE_BASE + mask as u32) {
        Some(c) => c,
        None => char::REPLACEMENT_CHARACTER,
    }
}

/// Character used when drawing a cell: a regular space for an empty mask,
/// otherwise the Braille pattern from [`mask_to_char`].
pub const fn mask_to_display_char(mask: u8) -> char {
    if mask == 0 { ' ' } else { mask_to_char(mask) }
}
