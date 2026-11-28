//! A line of text above an object wrapped top and bottom meets it by its own height, not the
//! paragraph mark's: Word keeps 10 pt Times New Roman text before a 12 pt mark (an RTF file
//! whose paragraphs end in the default size) in its column when its line box ends at the
//! object's top (Microsoft 365 Word's PDF output; see `tab_fit_line`).

use super::*;
use wordcraft_doc::para::{Anchor, Float, ShapeKind, Wrap};
use wordcraft_doc::para_block;
use wordcraft_doc::section::Columns;

const PARAS: usize = 200;

fn chr(size: f32) -> CharProps {
    CharProps { font: Some("Times New Roman".into()), size: Some(size), ..Default::default() }
}

fn para(text: &str) -> Paragraph {
    let mut p = Paragraph::with_text(text, chr(10.0));
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.widow_control = Some(false);
    p.mark = chr(16.0);
    p
}

fn object(y: f32) -> InlineObject {
    let float = Float { wrap: Wrap::TopAndBottom, h_rel: Anchor::Column, v_rel: Anchor::Page, x: 0.0, y, ..Default::default() };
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
    d.body = (0..PARAS).map(|i| para(&format!("Line {i} of text"))).map(para_block).collect();
    d.last_section = SectionProps { columns: Columns { count: 2, space: 14.4, ..Columns::default() }, ..SectionProps::default() };
    d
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

#[test]
fn a_text_line_before_a_larger_mark_stays_above_the_object_its_box_clears() {
    crate::test_fonts();
    let l = lay(&doc());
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
    assert!(bottom - top < 16.0, "the text's line is shorter than the mark's");

    let mut d = doc();
    d.insert_object(&Pos::body(anchor, 0), object(bottom + 0.5), &chr(10.0)).unwrap();
    let l = lay(&d);
    let (p, x, y) = first_line(&l, anchor);
    assert_eq!(p, 0);
    assert!((x - col1_x).abs() < 1.0 && (y - top).abs() < 0.01, "the line stays where it was in column 1 (x {x}, y {y})");
}
