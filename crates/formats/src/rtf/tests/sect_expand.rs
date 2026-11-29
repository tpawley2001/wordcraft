//! Section document grid character pitch: `\sectexpandN` (RTF 1.9.1 section formatting) is the RTF form of
//! DOCX `w:docGrid w:charSpace` (ECMA-376 Part 1 §17.6.5), the same number in 4096ths of a point.
//! Checked in Word 16 (M365) on 2026-11-29: `\sectspecifycl\sectlinegrid312\sectexpandN` saved as DOCX gives
//! `w:charSpace="N"` for N = 20, 100, 210, -40 and 4096, none for 0; at N = 4096 a 10.5 pt SimSun line in a
//! 415.3 pt column holds 36 characters (39 without it).

use super::*;
use wordcraft_doc::SectionProps;
use wordcraft_doc::section::{DocGrid, DocGridType, MAX_CHAR_SPACE};

fn grid(words: &str) -> Option<DocGrid> {
    let rtf = format!("{{\\rtf1\\ansi\\sectd{words} a\\par}}");
    import(rtf.as_bytes()).unwrap().last_section.doc_grid
}

#[test]
fn sectexpand_is_the_grid_char_space() {
    for n in [20, 100, 210, -40, 4096] {
        let g = grid(&format!("\\sectspecifycl\\sectlinegrid312\\sectexpand{n}")).expect("grid");
        assert_eq!((g.kind, g.line_pitch, g.char_space), (DocGridType::LinesAndChars, 15.6, n), "N = {n}");
    }
}

#[test]
fn no_or_zero_sectexpand_is_no_char_space() {
    assert_eq!(grid("\\sectspecifycl\\sectlinegrid312").map(|g| g.char_space), Some(0));
    assert_eq!(grid("\\sectspecifycl\\sectlinegrid312\\sectexpand0").map(|g| g.char_space), Some(0));
}

#[test]
fn sectexpand_word_order_does_not_matter() {
    assert_eq!(grid("\\sectexpand4096\\sectlinegrid312\\sectspecifycl").map(|g| g.char_space), Some(4096));
}

#[test]
fn sectexpand_alone_turns_no_grid_on() {
    assert_eq!(grid("\\sectexpand4096"), None);
    assert_eq!(grid("\\sectlinegrid312\\sectexpand4096"), None);
}

#[test]
fn an_out_of_range_sectexpand_is_clamped() {
    assert_eq!(grid("\\sectspecifycl\\sectexpand9999999").map(|g| g.char_space), Some(MAX_CHAR_SPACE));
    assert_eq!(grid("\\sectspecifycl\\sectexpand-9999999").map(|g| g.char_space), Some(-MAX_CHAR_SPACE));
}

#[test]
fn sectd_resets_the_char_space() {
    let rtf = "{\\rtf1\\ansi\\sectd\\sectspecifycl\\sectlinegrid312\\sectexpand4096 a\\par\\sect\\sectd\\sectspecifycl\\sectlinegrid312 b\\par}";
    let d = import(rtf.as_bytes()).unwrap();
    assert_eq!(d.last_section.doc_grid.map(|g| g.char_space), Some(0));
}

#[test]
fn the_pitch_widens_by_char_space_over_4096_points() {
    // 10.5 pt default font + 4096/4096 pt = 11.5 pt: 415.3 pt / 11.5 = 36 whole characters, as Word drew.
    let g = grid("\\sectspecifycl\\sectlinegrid312\\sectexpand4096").expect("grid");
    assert!((g.char_pitch(10.5) - 11.5).abs() < 1e-4, "{}", g.char_pitch(10.5));
    assert_eq!((415.3 / g.char_pitch(10.5)).floor() as i32, 36);
}

#[test]
fn export_writes_sectexpand_and_it_round_trips() {
    for n in [4096, -40, 210] {
        let mut d = Document::from_text("one");
        let g = DocGrid { kind: DocGridType::LinesAndChars, line_pitch: 15.6, char_space: n };
        d.last_section = SectionProps { doc_grid: Some(g), ..Default::default() };
        let rtf = export(&d);
        assert!(rtf.contains(&format!("\\sectspecifycl\\sectlinegrid312\\sectexpand{n}")), "{rtf}");
        let back = import(rtf.as_bytes()).unwrap();
        assert_eq!(back.last_section.doc_grid.map(|g| g.char_space), Some(n));
    }
}

#[test]
fn export_writes_no_sectexpand_for_zero() {
    let mut d = Document::from_text("one");
    let g = DocGrid { kind: DocGridType::LinesAndChars, line_pitch: 15.6, char_space: 0 };
    d.last_section = SectionProps { doc_grid: Some(g), ..Default::default() };
    let rtf = export(&d);
    assert!(rtf.contains("\\sectlinegrid312"), "{rtf}");
    assert!(!rtf.contains("\\sectexpand"), "{rtf}");
}

#[test]
fn sectspecifygen_changes_neither_kind_nor_char_space() {
    // Word 16, 2026-11-29: `\sectspecifygen` (bare, 0 or 1, before or after) leaves linesAndChars / lines as they are.
    let g = grid("\\sectspecifycl\\sectspecifygen\\sectlinegrid312\\sectexpand4096").expect("grid");
    assert_eq!((g.kind, g.char_space), (DocGridType::LinesAndChars, 4096));
    let g = grid("\\sectspecifyl\\sectspecifygen\\sectlinegrid312").expect("grid");
    assert_eq!((g.kind, g.char_space), (DocGridType::Lines, 0));
}
