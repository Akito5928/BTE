use std::collections::HashSet;

use bte::render::braille::{BRAILLE_BASE, BrailleMask, Dot, mask_to_char, mask_to_display_char};

#[test]
fn all_256_masks_map_to_the_braille_block() {
    let mut seen = HashSet::new();
    for mask in 0u16..=0xFF {
        let mask = mask as u8;
        let c = mask_to_char(mask);
        let expected = char::from_u32(0x2800 + u32::from(mask)).expect("valid code point");
        assert_eq!(c, expected, "mask {mask:#04x}");
        assert!(('\u{2800}'..='\u{28FF}').contains(&c), "mask {mask:#04x}");
        assert_ne!(c, char::REPLACEMENT_CHARACTER);
        assert!(seen.insert(c), "duplicate char for mask {mask:#04x}");
    }
    assert_eq!(seen.len(), 256);
}

#[test]
fn empty_mask_is_blank_pattern_but_displays_as_space() {
    assert_eq!(mask_to_char(0x00), '\u{2800}');
    assert_eq!(mask_to_display_char(0x00), ' ');
    assert_eq!(BrailleMask::EMPTY.to_char(), '\u{2800}');
    assert_eq!(BrailleMask::EMPTY.to_display_char(), ' ');
}

#[test]
fn non_empty_masks_display_as_braille() {
    for mask in 1u16..=0xFF {
        let mask = mask as u8;
        assert_eq!(mask_to_display_char(mask), mask_to_char(mask));
    }
}

#[test]
fn single_dot_masks_match_unicode_patterns() {
    // Expected characters are the literal Unicode "BRAILLE PATTERN DOTS-n".
    assert_eq!(mask_to_char(0x01), '⠁'); // dots-1
    assert_eq!(mask_to_char(0x02), '⠂'); // dots-2
    assert_eq!(mask_to_char(0x04), '⠄'); // dots-3
    assert_eq!(mask_to_char(0x08), '⠈'); // dots-4
    assert_eq!(mask_to_char(0x10), '⠐'); // dots-5
    assert_eq!(mask_to_char(0x20), '⠠'); // dots-6
    assert_eq!(mask_to_char(0x40), '⡀'); // dots-7
    assert_eq!(mask_to_char(0x80), '⢀'); // dots-8
}

#[test]
fn full_mask_is_all_dots() {
    assert_eq!(mask_to_char(0xFF), '⣿');
    assert_eq!(BrailleMask::FULL.to_char(), '⣿');
    assert_eq!(BrailleMask::from_dots(Dot::ALL), BrailleMask::FULL);
}

#[test]
fn dot_bits_follow_the_specification() {
    let expected = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];
    for (dot, bit) in Dot::ALL.into_iter().zip(expected) {
        assert_eq!(dot.bit(), bit, "{dot:?}");
    }
}

#[test]
fn dot_positions_follow_the_layout() {
    // (col, row): left column holds 1,2,3,7; right column holds 4,5,6,8.
    let expected = [
        (Dot::D1, (0, 0)),
        (Dot::D2, (0, 1)),
        (Dot::D3, (0, 2)),
        (Dot::D4, (1, 0)),
        (Dot::D5, (1, 1)),
        (Dot::D6, (1, 2)),
        (Dot::D7, (0, 3)),
        (Dot::D8, (1, 3)),
    ];
    for (dot, (col, row)) in expected {
        assert_eq!(dot.position(), (col, row), "{dot:?}");
        assert_eq!(Dot::at(col, row), Some(dot));
    }
    assert_eq!(Dot::at(2, 0), None);
    assert_eq!(Dot::at(0, 4), None);
}

#[test]
fn grid_construction_matches_bits() {
    // Lit: top-left, middle-right, bottom-left, bottom-right.
    let grid = [[true, false], [false, true], [false, false], [true, true]];
    let mask = BrailleMask::from_grid(grid);
    assert_eq!(mask.bits(), 0x01 | 0x10 | 0x40 | 0x80);
    assert!(mask.contains(Dot::D1));
    assert!(mask.contains(Dot::D5));
    assert!(!mask.contains(Dot::D2));
    assert!(!mask.is_empty());
    assert!(BrailleMask::from_grid([[false; 2]; 4]).is_empty());
    assert_eq!(BrailleMask::from_grid([[true; 2]; 4]), BrailleMask::FULL);
}

#[test]
fn building_up_a_mask_dot_by_dot_reaches_every_value() {
    for bits in 0u16..=0xFF {
        let bits = bits as u8;
        let rebuilt = BrailleMask::from_dots(Dot::ALL.into_iter().filter(|d| bits & d.bit() != 0));
        assert_eq!(rebuilt.bits(), bits);
        assert_eq!(rebuilt.to_char() as u32, BRAILLE_BASE + u32::from(bits));
    }
}
