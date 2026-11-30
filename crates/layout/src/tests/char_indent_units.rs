//! Indents in characters (ECMA-376 §17.3.1.12), Word-measured 2026-11-29 (M365, modes 14 and 15):
//! a first-line (or hanging) indent counts the font size of the paragraph's text, never the mark's;
//! a left or right indent counts the paragraph style's size, whatever the runs or the mark say. On a
//! `linesAndChars` grid both add the grid's character space (`w:charSpace` / 4096 pt) per character.
//! The paragraph's snapToGrid changes neither.

use crate::*;
use std::sync::Arc;
use wordcraft_doc::para::Run;
use wordcraft_doc::props::{Align, CharProps, LineSpacing};
use wordcraft_doc::section::{DocGrid, DocGridType};

/// The paragraph style's (Normal's) size.
const STYLE: f32 = 10.5;
/// `w:charSpace="4096"`: one point more per character.
const CS: i32 = 4096;
const TEXT: &str = "在职人员攻读硕士学位报考资格审查表考生所在单位人事部门须对考生本人填写情况进行审查确认后签署意见并在考生照片上加盖人事部门公章在职人员攻读硕士学位报考资格审查表考生所在单位人事部门";

fn doc(kind: DocGridType, cs: i32, mark: f32, text: f32, snap: bool, edit: impl Fn(&mut Paragraph)) -> Document {
    crate::test_fonts();
    let mut d = Document::from_text(TEXT);
    Arc::make_mut(&mut d.styles).default_chr.size = Some(STYLE);
    for b in &mut d.body {
        if let Block::Para(p) = Arc::make_mut(b) {
            p.props.align = Some(Align::Left);
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
            p.props.snap_to_grid = Some(snap);
            p.mark.size = Some(mark);
            p.runs = vec![Run { len: p.text.len(), props: CharProps { size: Some(text), ..Default::default() } }];
            edit(p);
        }
    }
    d.last_section.doc_grid = Some(DocGrid { kind, line_pitch: 15.6, char_space: cs });
    d
}

/// Each line's first glyph, from the left margin.
fn starts(d: &Document) -> Vec<f32> {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let mut out = Vec::new();
    for it in &l.pages[0].items {
        if let Placed::Lines { para, l0, l1, x, .. } = it {
            out.extend(para.lines[*l0..*l1].iter().map(|line| x + line.xs.first().copied().unwrap_or(0.0) - d.last_section.margin_left));
            break;
        }
    }
    assert!(out.len() >= 2, "want at least two lines, got {out:?}");
    out
}

fn near(what: &str, got: f32, want: f32) {
    assert!((got - want).abs() < 0.1, "{what}: got {got}, want {want}");
}

/// (mark, text) pairs Word was measured with.
const SIZES: [(f32, f32); 4] = [(22.0, 10.5), (9.0, 16.0), (10.5, 9.0), (9.0, 9.0)];

#[test]
fn first_line_chars_count_the_text_size_not_the_mark() {
    for kind in [DocGridType::Lines, DocGridType::LinesAndChars] {
        // linesAndChars without a character space adds nothing.
        let cs = 0;
        for (mark, text) in SIZES {
            for snap in [true, false] {
                let s = starts(&doc(kind, cs, mark, text, snap, |p| p.props.indent_first_chars = Some(3.5)));
                let what = format!("{kind:?} mark {mark} text {text} snap {snap}");
                near(&what, s[0], 3.5 * text);
                near(&what, s[1], 0.0);
            }
        }
    }
}

#[test]
fn first_line_chars_on_a_lines_and_chars_grid_add_its_character_space() {
    for (mark, text) in SIZES {
        for snap in [true, false] {
            let s = starts(&doc(DocGridType::LinesAndChars, CS, mark, text, snap, |p| p.props.indent_first_chars = Some(3.5)));
            near(&format!("mark {mark} text {text} snap {snap}"), s[0], 3.5 * (text + 1.0));
        }
    }
}

#[test]
fn left_chars_count_the_style_size_on_every_line() {
    for (mark, text) in SIZES {
        for snap in [true, false] {
            let s = starts(&doc(DocGridType::Lines, 0, mark, text, snap, |p| {
                p.props.indent_left_chars = Some(2.0);
                p.props.indent_first_chars = Some(0.0);
            }));
            for (k, x) in s.iter().enumerate() {
                near(&format!("mark {mark} text {text} snap {snap} line {k}"), *x, 2.0 * STYLE);
            }
        }
    }
}

#[test]
fn left_chars_on_a_lines_and_chars_grid_add_its_character_space() {
    for (mark, text) in SIZES {
        for snap in [true, false] {
            let s = starts(&doc(DocGridType::LinesAndChars, CS, mark, text, snap, |p| {
                p.props.indent_left_chars = Some(2.0);
                p.props.indent_first_chars = Some(0.0);
            }));
            for (k, x) in s.iter().enumerate() {
                near(&format!("mark {mark} text {text} snap {snap} line {k}"), *x, 2.0 * (STYLE + 1.0));
            }
        }
    }
}
