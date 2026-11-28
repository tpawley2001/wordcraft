//! Symbol's bracket pieces and line extensions (the codes Equation Editor 3.0 builds tall brackets
//! from) map to the pieces Unicode 3.2 encoded for them, both as U+F000 + code and as the plain code.

use wordcraft_doc::symbol_fonts::symbol_char;

const PIECES: [(u32, char); 22] = [
    (0xBD, '\u{23D0}'),
    (0xBE, '\u{23AF}'),
    (0xE6, '\u{239B}'),
    (0xE7, '\u{239C}'),
    (0xE8, '\u{239D}'),
    (0xE9, '\u{23A1}'),
    (0xEA, '\u{23A2}'),
    (0xEB, '\u{23A3}'),
    (0xEC, '\u{23A7}'),
    (0xED, '\u{23A8}'),
    (0xEE, '\u{23A9}'),
    (0xEF, '\u{23AA}'),
    (0xF4, '\u{23AE}'),
    (0xF6, '\u{239E}'),
    (0xF7, '\u{239F}'),
    (0xF8, '\u{23A0}'),
    (0xF9, '\u{23A4}'),
    (0xFA, '\u{23A5}'),
    (0xFB, '\u{23A6}'),
    (0xFC, '\u{23AB}'),
    (0xFD, '\u{23AC}'),
    (0xFE, '\u{23AD}'),
];

#[test]
fn bracket_pieces_map_from_private_use_codes() {
    for (code, want) in PIECES {
        let c = char::from_u32(0xF000 + code).unwrap();
        assert_eq!(symbol_char("Symbol", c), Some(want), "Symbol {code:#X}");
    }
}

#[test]
fn bracket_pieces_map_from_plain_codes() {
    for (code, want) in PIECES {
        let c = char::from_u32(code).unwrap();
        assert_eq!(symbol_char("Symbol", c), Some(want), "Symbol {code:#X}");
    }
}

#[test]
fn neighbours_are_unchanged() {
    // Already mapped from the Adobe table: integral top and bottom, angle bracket, summation.
    for (code, want) in [(0xF3, '\u{2320}'), (0xF5, '\u{2321}'), (0xF1, '\u{232A}'), (0xE5, '\u{2211}'), (0xF2, '\u{222B}')] {
        assert_eq!(symbol_char("Symbol", char::from_u32(0xF000 + code).unwrap()), Some(want), "Symbol {code:#X}");
    }
    // The Apple logo has no Unicode equivalent.
    assert_eq!(symbol_char("Symbol", '\u{F0F0}'), None);
}
