//! A paragraph anchoring an object wrapped top and bottom near the foot of a column: Word keeps the
//! paragraph's first line in the column above the object (where it would be without the object),
//! leaves the object in that column at its page position, and runs the paragraph's next lines on in
//! the next column (Microsoft 365 Word's PDF output of a two-column Word 97-2003 file: a 45 pt text
//! box at the column foot, its anchor paragraph's first line ending just above it). This holds with
//! widow/orphan control on (the file's document-wide setting): the lone first line is not an orphan
//! Word moves on, since what stops the next line is the paragraph's own object.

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
    let float = Float { wrap: Wrap::TopAndBottom, h_rel: Anchor::Column, v_rel: Anchor::Page, x: 0.0, y, ..Default::default() };
    InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w: 150.0,
        h: 80.0,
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
    d.settings.compat_mode = 11;
    d.body = (0..PARAS).map(|i| para(&format!("Line {i} of text"))).map(para_block).collect();
    d.last_section = SectionProps { columns: Columns { count: 2, space: 14.4, ..Columns::default() }, ..SectionProps::default() };
    d
}

/// (page, x, top) of line `line` of body paragraph `block`.
fn line_at(l: &DocLayout, block: usize, line: usize) -> (usize, f32, f32) {
    for (pi, pg) in l.pages.iter().enumerate() {
        for it in &pg.items {
            let Placed::Lines { story: StoryRef::Body, path, l0, l1, y, x, .. } = it else { continue };
            if path.0 == [block as u32] && *l0 <= line && line < *l1 {
                return (pi, *x, *y);
            }
        }
    }
    panic!("line {line} of paragraph {block} is laid out")
}

#[test]
fn an_anchor_paragraph_keeps_its_first_line_above_a_column_foot_object() {
    crate::test_fonts();
    let l = lay(&doc());
    let (_, col1_x, y0) = line_at(&l, 0, 0);
    let (_, _, y1) = line_at(&l, 1, 0);
    let line_h = y1 - y0;
    let last = (0..PARAS)
        .take_while(|&i| {
            let (p, x, _) = line_at(&l, i, 0);
            p == 0 && (x - col1_x).abs() < 1.0
        })
        .last()
        .expect("column 1 holds lines");
    // Start the long paragraph five lines above the column foot, so without the object several of
    // its lines fit in column 1 (no orphan), as in Word's file.
    let last = last - 4;

    // A paragraph near the foot of column 1 becomes a long one: its first lines stay put, the rest runs on.
    let mut d = doc();
    let mut long = para(&"several words of running text ".repeat(12));
    long.props.widow_control = Some(true);
    d.body[last] = para_block(long);
    let l = lay(&d);
    let (p, x, top) = line_at(&l, last, 0);
    assert!(p == 0 && (x - col1_x).abs() < 1.0, "without the object the first line is in column 1");
    let (p2, x2, _) = line_at(&l, last, 1);
    assert!(p2 == 0 && (x2 - col1_x).abs() < 1.0, "without the object the second line is in column 1 too");

    // Now anchor a top-and-bottom object in it, its top 1 pt below the first line's box, reaching past
    // the column foot: only the first line fits above it, and Word still keeps that line there.
    d.insert_object(&Pos::body(last, 0), object(top + line_h + 1.0), &chr()).unwrap();
    let l = lay(&d);
    let (p, x, y) = line_at(&l, last, 0);
    assert_eq!(p, 0, "the first line stays on page 1");
    assert!((x - col1_x).abs() < 1.0 && (y - top).abs() < 0.01, "the first line stays where it was in column 1 (x {x}, y {y}; was {col1_x}, {top})");
    let (p2, x2, _) = line_at(&l, last, 1);
    assert!(p2 == 0 && x2 > col1_x + 100.0, "the second line runs on in column 2 of page 1 (page {p2}, x {x2})");
}
