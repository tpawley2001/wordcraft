//! A line of text above an object wrapped top and bottom (`wp:wrapTopAndBottom`, ECMA-376 Part 1
//! §20.4.2.20; RTF `\shpwr1`) placed on the page near the foot of a column: the line stays in
//! that column when its line box ends at or above the object's top, and only moves to the next
//! column when it would run into the object.
//!
//! Measured in Microsoft 365 Word's PDF output (A4, two columns 14.4 pt apart, Times New Roman
//! 10 pt with 11.5 pt lines, no paragraph spacing, a 234 x 45 pt text box positioned from the page
//! at 0 from its column, no distance from text): the anchor paragraph's first line box spans
//! 727.54..739.04 pt from the page top. Word keeps that line in column 1 with the box top at
//! 739.0 pt (and at every lower position tried), and moves it to the top of column 2 with the box
//! top at 738.75 pt or higher. These tests use the test fonts, so they place the object relative
//! to the measured line box, not at Word's point values.

use super::*;
use wordcraft_doc::para::{Anchor, Float, ShapeKind, Wrap};
use wordcraft_doc::para_block;
use wordcraft_doc::section::Columns;

const PARAS: usize = 200;

fn chr() -> CharProps {
    CharProps { font: Some("Times New Roman".into()), size: Some(10.0), ..Default::default() }
}

fn para(text: &str) -> Paragraph {
    let mut p = Paragraph::with_text(text, chr());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.widow_control = Some(false);
    p.mark = chr();
    p
}

fn object(y: f32) -> InlineObject {
    let float = Float {
        wrap: Wrap::TopAndBottom,
        h_rel: Anchor::Column,
        v_rel: Anchor::Page,
        x: 0.0,
        y,
        dist: 0.0,
        dist_top: 0.0,
        dist_bottom: 0.0,
        ..Default::default()
    };
    InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w: 150.0,
        h: 20.0,
        fill: None,
        stroke: None,
        stroke_width: 0.0,
        float,
        story: None,
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    }
}

fn doc() -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = 14;
    d.body = (0..PARAS).map(|i| para(&format!("Line {i}"))).map(para_block).collect();
    d.last_section = SectionProps { columns: Columns { count: 2, space: 14.4, ..Columns::default() }, ..SectionProps::default() };
    d
}

fn lay_out(d: &Document) -> DocLayout {
    crate::test_fonts();
    lay(d)
}

/// (page, x, top) of the first line of body paragraph `block`.
fn first_line(l: &DocLayout, block: usize) -> (usize, f32, f32) {
    for (pi, pg) in l.pages.iter().enumerate() {
        for it in &pg.items {
            let Placed::Lines { story: StoryRef::Body, path, l0, y, x, .. } = it else { continue };
            if path.0 == [block as u32] && *l0 == 0 {
                return (pi, *x, *y);
            }
        }
    }
    panic!("paragraph {block} is laid out")
}

/// Without the object: the paragraph that is second to last in column 1 of page 1, its first
/// line's top and bottom (the next paragraph's top), and column 1's x.
fn setup() -> (usize, f32, f32, f32) {
    let l = lay_out(&doc());
    let (_, col1_x, _) = first_line(&l, 0);
    let last = (0..PARAS)
        .take_while(|&i| {
            let (p, x, _) = first_line(&l, i);
            p == 0 && (x - col1_x).abs() < 1.0
        })
        .last()
        .expect("column 1 holds lines");
    let anchor = last - 1;
    let (_, _, top) = first_line(&l, anchor);
    let (_, _, bottom) = first_line(&l, last);
    assert!(bottom > top, "one line per paragraph");
    (anchor, top, bottom, col1_x)
}

/// The anchor paragraph's first line (page, x) with the object anchored in it, its top at the
/// line box's bottom plus `delta` points.
fn place(delta: f32) -> (usize, f32, f32) {
    let (anchor, _top, bottom, col1_x) = setup();
    let mut d = doc();
    d.insert_object(&Pos::body(anchor, 0), object(bottom + delta), &chr()).unwrap();
    let l = lay_out(&d);
    let (p, x, _) = first_line(&l, anchor);
    (p, x, col1_x)
}

#[test]
fn a_line_ending_exactly_at_the_objects_top_stays_in_its_column() {
    let (p, x, col1_x) = place(0.0);
    assert_eq!(p, 0);
    assert!((x - col1_x).abs() < 1.0, "the line stays in column 1 (x {x}, column 1 at {col1_x})");
}

#[test]
fn a_line_ending_a_little_above_the_objects_top_stays_in_its_column() {
    for delta in [0.5, 1.0, 2.0] {
        let (p, x, col1_x) = place(delta);
        assert_eq!(p, 0, "delta {delta}");
        assert!((x - col1_x).abs() < 1.0, "delta {delta}: the line stays in column 1 (x {x}, column 1 at {col1_x})");
    }
}

#[test]
fn a_line_that_would_run_into_the_object_moves_to_the_next_column() {
    let (p, x, col1_x) = place(-1.0);
    assert_eq!(p, 0);
    assert!(x > col1_x + 50.0, "the line moves to column 2 (x {x}, column 1 at {col1_x})");
}
