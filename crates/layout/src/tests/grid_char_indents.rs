//! Indents in characters (`w:firstLineChars`, `w:leftChars`; ECMA-376 §17.3.1.12) on a character
//! grid (`w:docGrid w:type="linesAndChars"`, §17.6.5) count grid pitches, whatever the paragraph
//! mark's size; without a character grid one character is the text's font size (Word-measured
//! 11-29), and the paragraph's snapToGrid does not matter. Measured in Word 16.0.20625: a 15.79 pt pitch, a 22 pt mark and
//! `firstLineChars="200"` indent the first line 31.56 pt (2 pitches), not 44 pt.

#[allow(unused_imports)]
use crate::*;
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::section::{DocGrid, DocGridType};

const MARK: f32 = 22.0;
const TEXT: &str = "水仙为我国十大名花之一我国民间的请供佳品每过新年人们都喜欢清供水仙点缀做为年花因水仙只用清水供养而不需土壤来培植水仙为我国十大名花之一我国民间的请供佳品";

/// The default font size and a character-grid pitch 2.5 pt over it (unlike any mark size).
fn sizes() -> (f32, i32, f32) {
    let lines = wordcraft_doc::SectionProps { doc_grid: Some(DocGrid { kind: DocGridType::Lines, ..Default::default() }), ..Default::default() };
    let size = para::Grid::of(&Document::from_text(""), &lines).font_size;
    let cs = DocGrid::char_space_for(size + 2.5, size);
    (size, cs, size + 2.5)
}

/// One paragraph of `TEXT` with a 22 pt mark on a grid of `kind`, edited by `edit`.
fn doc(kind: DocGridType, cs: i32, edit: impl Fn(&mut Paragraph)) -> Document {
    let mut d = Document::from_text(TEXT);
    for b in d.body.iter_mut() {
        if let Block::Para(p) = std::sync::Arc::make_mut(b) {
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
            p.mark.size = Some(MARK);
            edit(p);
        }
    }
    d.last_section.doc_grid = Some(DocGrid { kind, line_pitch: 18.0, char_space: cs });
    d
}

/// The page x of the first glyph of each line of the first paragraph.
fn starts(d: &Document) -> Vec<f32> {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let mut out = Vec::new();
    for it in &l.pages[0].items {
        if let Placed::Lines { para, l0, l1, x, .. } = it {
            out.extend(para.lines[*l0..*l1].iter().map(|line| x + line.xs.first().copied().unwrap_or(0.0)));
            break;
        }
    }
    assert!(out.len() >= 2, "want at least two lines, got {out:?}");
    out
}

#[test]
fn first_line_chars_on_a_character_grid_count_pitches() {
    crate::test_fonts();
    let (_, cs, pitch) = sizes();
    let s = starts(&doc(DocGridType::LinesAndChars, cs, |p| p.props.indent_first_chars = Some(2.0)));
    let first = s[0] - s[1];
    assert!((first - 2.0 * pitch).abs() < 0.05, "first-line indent {first}, want {} (2 pitches)", 2.0 * pitch);
}

#[test]
fn left_chars_on_a_character_grid_count_pitches() {
    crate::test_fonts();
    let (_, cs, pitch) = sizes();
    let plain = starts(&doc(DocGridType::LinesAndChars, cs, |_| {}));
    let s = starts(&doc(DocGridType::LinesAndChars, cs, |p| {
        p.props.indent_left_chars = Some(2.0);
        p.props.indent_first_chars = Some(0.0);
    }));
    for (k, x) in s.iter().enumerate() {
        let off = x - plain[0];
        assert!((off - 2.0 * pitch).abs() < 0.05, "line {k} indent {off}, want {}", 2.0 * pitch);
    }
}

#[test]
fn first_line_chars_without_a_character_grid_count_the_text_size() {
    // Word-measured 11-29: the first-line unit is the text's size, not the mark's (22 pt here).
    crate::test_fonts();
    let (size, cs, _) = sizes();
    let s = starts(&doc(DocGridType::Lines, cs, |p| p.props.indent_first_chars = Some(2.0)));
    let first = s[0] - s[1];
    assert!((first - 2.0 * size).abs() < 0.05, "first-line indent {first}, want {}", 2.0 * size);
}

#[test]
fn first_line_chars_with_snap_to_grid_off_still_count_pitches() {
    // Word-measured 11-29: snapToGrid off changes nothing; the grid's character space still counts.
    crate::test_fonts();
    let (_, cs, pitch) = sizes();
    let s = starts(&doc(DocGridType::LinesAndChars, cs, |p| {
        p.props.indent_first_chars = Some(2.0);
        p.props.snap_to_grid = Some(false);
    }));
    let first = s[0] - s[1];
    assert!((first - 2.0 * pitch).abs() < 0.05, "first-line indent {first}, want {}", 2.0 * pitch);
}
