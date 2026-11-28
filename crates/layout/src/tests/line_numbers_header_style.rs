//! Line numbering (ECMA-376 Part 1 §17.6.8) numbers every body paragraph whatever its style is
//! called: Word's PDF of a report whose body bullets use the "Header" style numbers each of their
//! lines and counts on after them. Only `w:suppressLineNumbers` (§17.3.1.34), frames and the other
//! existing rules leave a body line unnumbered, and header/footer stories are never numbered.

use super::*;
use wordcraft_doc::PartKind;
use wordcraft_doc::section::{LineNumberRestart, LineNumbering};

fn para(text: &str, style: Option<&str>, suppress: bool) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps::default());
    p.props.style = style.map(Into::into);
    if suppress {
        p.props.suppress_line_numbers = Some(true);
    }
    p
}

fn numbered(d: &mut Document) {
    d.last_section.line_numbers = Some(LineNumbering { restart: LineNumberRestart::Continuous, ..LineNumbering::default() });
}

/// Line numbers drawn in `items`, top to bottom: (y, glyph ids).
fn numbers_in(items: &[Placed]) -> Vec<(f32, Vec<u32>)> {
    let mut v: Vec<(f32, Vec<u32>)> = items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story, para, y, .. } if *story == DECOR_STORY => Some((*y, para.glyphs.iter().map(|g| g.gid).collect())),
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

/// The glyphs of the numbers 1..=n, from a plain document with n numbered lines.
fn reference(n: usize) -> Vec<Vec<u32>> {
    let mut d = Document::new();
    d.body = (1..=n).map(|i| wordcraft_doc::para_block(para(&format!("L{i}"), None, false))).collect();
    numbered(&mut d);
    let nums = numbers_in(&lay(&d).pages[0].items);
    assert_eq!(nums.len(), n, "reference document numbers every line");
    nums.into_iter().map(|(_, g)| g).collect()
}

/// Which numbers (1-based) were drawn beside the body of page 1.
fn drawn(d: &Document) -> Vec<usize> {
    crate::test_fonts();
    let refs = reference(6);
    numbers_in(&lay(d).pages[0].items).iter().map(|(_, g)| refs.iter().position(|r| r == g).map_or(0, |i| i + 1)).collect()
}

fn body(h_suppressed: bool) -> Document {
    let mut d = Document::new();
    d.body = vec![para("B1", None, false), para("H2", Some("Header"), h_suppressed), para("B3", None, false)]
        .into_iter()
        .map(wordcraft_doc::para_block)
        .collect();
    numbered(&mut d);
    d
}

#[test]
fn a_body_paragraph_in_the_header_style_is_numbered() {
    assert_eq!(drawn(&body(false)), vec![1, 2, 3]);
}

#[test]
fn a_header_style_that_suppresses_line_numbers_is_not_numbered() {
    assert_eq!(drawn(&body(true)), vec![1, 2]);
}

#[test]
fn header_story_lines_are_not_numbered() {
    crate::test_fonts();
    let mut d = Document::new();
    d.body = vec![wordcraft_doc::para_block(para("Body", None, false))];
    let h = d.add_part(PartKind::Header, vec![wordcraft_doc::para_block(para("Running head", Some("Header"), false))]);
    d.last_section.headers.default = Some(h);
    numbered(&mut d);
    let l = lay(&d);
    assert_eq!(numbers_in(&l.pages[0].items).len(), 1, "only the body line is numbered");
    assert!(numbers_in(&l.pages[0].header).is_empty(), "the header story has no line numbers");
}
