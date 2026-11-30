//! Synthetic character-indent regressions based on the Word measurements in P1171.
use crate::*;
use std::sync::Arc;
use wordcraft_doc::props::{Align, LineSpacing};
use wordcraft_doc::section::{DocGrid, DocGridType};

const PITCH: f32 = 16.0 - 849.0 / 4096.0;

fn document(kind: DocGridType, snap: bool, left: f32, right: f32, first: f32) -> Document {
    crate::test_fonts();
    let mut d = Document::from_text(&"水".repeat(100));
    Arc::make_mut(&mut d.styles).default_chr.size = Some(16.0);
    for block in &mut d.body {
        if let Block::Para(p) = Arc::make_mut(block) {
            p.mark.size = Some(22.0);
            p.props.align = Some(Align::Left);
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
            p.props.snap_to_grid = Some(snap);
            p.props.indent_left_chars = Some(left);
            p.props.indent_right_chars = Some(right);
            p.props.indent_first_chars = Some(first);
        }
    }
    d.last_section.doc_grid = Some(DocGrid { kind, line_pitch: 579.0 / 20.0, char_space: -849 });
    d.last_section.page_w = d.last_section.margin_left + 28.0 * PITCH + d.last_section.margin_right;
    d
}

/// First cluster's page offset from the margin, and available width, for every line.
fn lines(d: &Document) -> Vec<(f32, f32)> {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let out: Vec<_> = l
        .pages
        .iter()
        .flat_map(|page| &page.items)
        .flat_map(|item| match item {
            Placed::Lines { para, x, l0, l1, .. } => {
                para.lines[*l0..*l1].iter().map(|line| (x + line.xs[0] - d.last_section.margin_left, line.right - line.left)).collect()
            }
            _ => Vec::new(),
        })
        .collect();
    assert!(out.len() >= 3, "need three lines: {out:?}");
    out
}

fn near(got: f32, want: f32) {
    assert!((got - want).abs() < 0.05, "got {got}, want {want}");
}

#[test]
fn first_line_indent_uses_the_measured_pitch() {
    let l = lines(&document(DocGridType::LinesAndChars, true, 0.0, 0.0, 2.0));
    near(l[0].0, 2.0 * PITCH);
    for line in &l[1..] {
        near(line.0, 0.0);
    }
}

#[test]
fn left_indent_uses_the_measured_pitch_on_every_line() {
    for line in lines(&document(DocGridType::LinesAndChars, true, 2.0, 0.0, 0.0)) {
        near(line.0, 2.0 * PITCH);
    }
}

#[test]
fn right_indent_removes_two_pitches_from_each_lines_room() {
    let plain = lines(&document(DocGridType::LinesAndChars, true, 0.0, 0.0, 0.0));
    for line in lines(&document(DocGridType::LinesAndChars, true, 0.0, 2.0, 0.0)) {
        near(line.0, 0.0);
        near(plain[0].1 - line.1, 2.0 * PITCH);
    }
}

#[test]
fn the_mark_size_never_sets_the_indent() {
    // Word-measured 11-29: one character is the text's size (16 pt default here, not the 22 pt mark)
    // plus the grid's character space on a linesAndChars grid, with snapToGrid on or off.
    for (kind, snap, want) in [(DocGridType::Lines, true, 32.0), (DocGridType::LinesAndChars, false, 2.0 * PITCH)] {
        let l = lines(&document(kind, snap, 0.0, 0.0, 2.0));
        near(l[0].0, want);
        for line in &l[1..] {
            near(line.0, 0.0);
        }
    }
}

#[test]
fn hanging_indent_counts_pitches_on_both_character_grid_types() {
    for kind in [DocGridType::LinesAndChars, DocGridType::SnapToChars] {
        let l = lines(&document(kind, true, 2.0, 0.0, -2.0));
        near(l[0].0, 0.0);
        for line in &l[1..] {
            near(line.0, 2.0 * PITCH);
        }
    }
}
