//! A `linesAndChars` document grid (`w:docGrid w:type="linesAndChars"`, ECMA-376 §17.6.5,
//! §17.18.14) does not put East Asian characters in whole cells of its character pitch: each
//! character keeps its own advance, plus the grid's pitch over the default font size
//! (`w:charSpace` / 4096 pt). Only `snapToChars` places characters in whole cells.
//!
//! Measured in Microsoft 365 Word (16.0.20625, PDF output, 2026-11-23), Normal 10.5 pt, SimSun,
//! line pitch 15.6 pt, compatibility mode 12 and 15 alike, body text and table cells alike:
//!
//! | grid                         | 9 pt | 10.5 pt | 12 pt |
//! |------------------------------|------|---------|-------|
//! | linesAndChars, no charSpace  | 9.0  | 10.5    | 12.0  |
//! | linesAndChars, charSpace 0   | 9.0  | 10.5    | 12.0  |
//! | linesAndChars, charSpace 4096| 10.0 | 11.5    | 13.0  |
//! | snapToChars, no charSpace    | 10.5 | 10.5    | 21.0  |
//!
//! (advance of each ideograph, points). Assertions compare with a `lines` grid's layout of the
//! same text, never font metrics, so they hold whatever East Asian font the machine has.

#[allow(unused_imports)]
use crate::*;
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::section::{DocGrid, DocGridType};
use wordcraft_doc::{CharProps, Paragraph, para_block};

const TEXT: &str = "本表须由考生本人如实填写";

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// The grid's default font size (the Normal style's) in a test document.
fn base() -> f32 {
    let lines = wordcraft_doc::SectionProps { doc_grid: Some(DocGrid { kind: DocGridType::Lines, ..Default::default() }), ..Default::default() };
    para::Grid::of(&Document::from_text(""), &lines).font_size
}

/// One paragraph of `TEXT` at `size` points on a grid of `kind` with `char_space`.
fn doc(kind: DocGridType, char_space: i32, size: f32) -> Document {
    crate::test_fonts();
    let mut p = Paragraph::with_text(TEXT, CharProps { size: Some(size), ..Default::default() });
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    d.last_section.doc_grid = Some(DocGrid { kind, line_pitch: 18.0, char_space });
    d
}

/// The advance of every cluster of the first paragraph laid out.
fn advances(d: &Document) -> Vec<f32> {
    let l = lay(d);
    let para =
        l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).expect("a paragraph");
    para.clusters.iter().map(|c| c.adv).collect()
}

fn assert_shifted(got: &[f32], plain: &[f32], by: f32, what: &str) {
    assert_eq!(got.len(), plain.len(), "{what}: same clusters");
    for (k, (g, p)) in got.iter().zip(plain).enumerate() {
        assert!((g - (p + by)).abs() < 0.01, "{what}: cluster {k} advances {g}, want its own {p} + {by}");
    }
}

#[test]
fn lines_and_chars_with_no_char_space_keeps_each_characters_own_advance() {
    let b = base();
    for size in [9.0, b, 12.0, 16.0] {
        let plain = advances(&doc(DocGridType::Lines, 0, size));
        assert_shifted(&advances(&doc(DocGridType::LinesAndChars, 0, size)), &plain, 0.0, &format!("{size} pt"));
    }
}

#[test]
fn lines_and_chars_adds_the_pitch_over_the_default_size_to_each_character() {
    let b = base();
    for delta in [1.0, 2.5, -0.5] {
        let cs = DocGrid::char_space_for(b + delta, b);
        for size in [9.0, b, 12.0] {
            let plain = advances(&doc(DocGridType::Lines, cs, size));
            let got = advances(&doc(DocGridType::LinesAndChars, cs, size));
            assert_shifted(&got, &plain, delta, &format!("{size} pt, pitch {} pt", b + delta));
        }
    }
}

#[test]
fn lines_and_chars_fits_as_many_small_characters_as_their_own_widths_allow() {
    // 0.75 x default-size text: the line holds the characters at their own width, so a paragraph
    // that whole cells of the pitch would wrap stays on one line.
    let b = base();
    let size = b * 0.75;
    let own: f32 = advances(&doc(DocGridType::Lines, 0, size)).iter().sum();
    let cells = TEXT.chars().count() as f32 * b;
    assert!(own < cells - 1.0, "the characters are narrower than their cells: {own} against {cells}");
    let mut d = doc(DocGridType::LinesAndChars, 0, size);
    let s = &mut d.last_section;
    s.page_w = s.margin_left + s.margin_right + s.gutter + (own + cells) / 2.0;
    let l = lay(&d);
    let lines: usize = l.pages[0].items.iter().map(|it| if let Placed::Lines { l0, l1, .. } = it { l1 - l0 } else { 0 }).sum();
    assert_eq!(lines, 1, "one line at the characters' own width");
}

#[test]
fn snap_to_chars_still_puts_small_characters_in_whole_cells() {
    // Word: 9 pt text on snapToChars takes one 10.5 pt cell per character.
    let b = base();
    let pitch = doc(DocGridType::SnapToChars, 0, 9.0).last_section.grid_char_pitch(b).expect("a character pitch");
    for (k, a) in advances(&doc(DocGridType::SnapToChars, 0, b * 0.75)).iter().enumerate() {
        assert!((a - pitch).abs() < 0.01, "cluster {k} advances {a}, want one cell {pitch}");
    }
}
