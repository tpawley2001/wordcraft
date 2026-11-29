//! At-least line spacing on a document line grid (`w:docGrid w:type="lines"`, ECMA-376 §17.6.5):
//! the line is as tall as the at-least value when that is more than the whole pitches its text
//! needs, and all the extra height goes ABOVE the text, which sits in its grid box at the line's
//! bottom exactly as on a single-spaced grid line (measured in Word: pitch 18, at least 30 puts the
//! text 12 pt lower than on a single-spaced line, not 6). Assertions compare with a single-spaced
//! line on the same grid, so they hold whatever the font's metrics.

#[allow(unused_imports)]
use crate::*;
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::section::{DocGrid, DocGridType};

/// (height, baseline below the line's top) of the first line of a one-paragraph document with
/// `spacing`, on a line grid of `pitch` (none if `None`).
fn first_line(spacing: LineSpacing, pitch: Option<f32>) -> (f32, f32) {
    crate::test_fonts();
    let mut d = Document::from_text("Grid line");
    for b in d.body.iter_mut() {
        if let Block::Para(p) = std::sync::Arc::make_mut(b) {
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(spacing);
        }
    }
    d.last_section.doc_grid = pitch.map(|line_pitch| DocGrid { kind: DocGridType::Lines, line_pitch, char_space: 0 });
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    for p in &l.pages {
        for it in &p.items {
            if let Placed::Lines { para, l0, .. } = it {
                let line = &para.lines[*l0];
                return (line.height, line.baseline - line.top);
            }
        }
    }
    panic!("no line laid out");
}

fn close(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < 0.05, "{what}: {a} vs expected {b}");
}

#[test]
fn at_least_above_the_grid_box_puts_the_extra_above_the_text() {
    let (h, off) = first_line(LineSpacing::Multiple(1.0), Some(18.0));
    assert!(h < 30.0, "the reference line fits under 30 pt: {h}");
    let (h30, off30) = first_line(LineSpacing::AtLeast(30.0), Some(18.0));
    close(h30, 30.0, "the at-least line is 30 pt tall");
    close(off30, (30.0 - h) + off, "the text keeps its grid-box place at the line's bottom (Word: 14.2 pt down, not centred)");
}

#[test]
fn at_least_a_little_above_the_grid_box() {
    let (h, off) = first_line(LineSpacing::Multiple(1.0), Some(18.0));
    let v = h + 2.0;
    let (hv, offv) = first_line(LineSpacing::AtLeast(v), Some(18.0));
    close(hv, v, "the at-least line is its value tall");
    close(offv, 2.0 + off, "the 2 pt extra is all above the text");
}

#[test]
fn at_least_on_a_pitch_smaller_than_the_text() {
    // Pitch 12.5: the text takes two pitches (25 pt) and sits centred in them.
    let (h, off) = first_line(LineSpacing::Multiple(1.0), Some(12.5));
    let v = h + 5.0;
    let (hv, offv) = first_line(LineSpacing::AtLeast(v), Some(12.5));
    close(hv, v, "the at-least line is its value tall");
    close(offv, 5.0 + off, "the extra is above the grid box");
}

#[test]
fn at_least_below_the_grid_box_is_a_single_grid_line() {
    let (h, off) = first_line(LineSpacing::Multiple(1.0), Some(18.0));
    let (hl, offl) = first_line(LineSpacing::AtLeast(h - 4.0), Some(18.0));
    close(hl, h, "the grid box wins");
    close(offl, off, "the text sits as on a single-spaced grid line");
}

#[test]
fn at_least_off_the_grid_keeps_the_text_at_the_bottom() {
    let (h, off) = first_line(LineSpacing::Multiple(1.0), None);
    let (h30, off30) = first_line(LineSpacing::AtLeast(30.0), None);
    close(h30, 30.0, "the at-least line is 30 pt tall");
    close(off30, (30.0 - h) + off, "off the grid the extra is above the text too (unchanged)");
}
