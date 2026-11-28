//! MT Extra (the font MathType and Equation Editor set their ellipses in, shipped with Office) maps
//! its four ellipses to Unicode when it isn't installed: 0x4C ⋯, 0x4D ⋮, 0x4E ⋰, 0x4F ⋱.

use wordcraft_doc::symbol_fonts::symbol_char;

const ELLIPSES: [(u32, char); 4] = [(0x4C, '\u{22EF}'), (0x4D, '\u{22EE}'), (0x4E, '\u{22F0}'), (0x4F, '\u{22F1}')];

#[test]
fn ellipses_map_from_private_use_codes() {
    for (code, want) in ELLIPSES {
        let c = char::from_u32(0xF000 + code).unwrap();
        assert_eq!(symbol_char("MT Extra", c), Some(want), "MT Extra {code:#X}");
    }
}

#[test]
fn ellipses_map_from_plain_codes() {
    for (code, want) in ELLIPSES {
        let c = char::from_u32(code).unwrap();
        assert_eq!(symbol_char("MT Extra", c), Some(want), "MT Extra {code:#X}");
    }
}

#[test]
fn family_name_matches_case_insensitively_and_in_a_list() {
    for family in ["mt extra", "MT EXTRA", "Foo;MT Extra"] {
        assert_eq!(symbol_char(family, '\u{F04C}'), Some('\u{22EF}'), "{family}");
    }
}

#[test]
fn other_mt_extra_codes_stay_unmapped() {
    for c in ['\u{F041}', '\u{F0FC}', 'A'] {
        assert_eq!(symbol_char("MT Extra", c), None, "{c:?}");
    }
}
