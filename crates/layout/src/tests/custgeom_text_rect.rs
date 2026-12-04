//! A custom shape's text rectangle (`a:rect`, ECMA-376 §20.1.9.22): its text is set inside it,
//! and a custom shape without one shows no text, as in Word (#6819).

#[allow(unused_imports)]
use crate::*;
use wordcraft_doc::connector::{ShapeExtra, TextRect};
use wordcraft_doc::freeform::{FreePath, Freeform};
use wordcraft_doc::para::{Anchor, Float, ShapeKind, Wrap};
use wordcraft_doc::{PartKind, Pos, TextBody, para_block};

/// A 200 x 100 pt freeform placed on the page at (100, 200), its text "Text" with no margins.
fn doc(text_rect: Option<TextRect>) -> (Document, u32) {
    let mut d = Document::from_text("Body.");
    let id = d.add_part(PartKind::TextBox, vec![para_block(Paragraph::with_text("Text", Default::default()))]);
    if let Some(p) = d.parts.get_mut(&id) {
        p.body = TextBody { inset: Some([0; 4]), ..Default::default() };
    }
    let (w, h) = (200.0, 100.0);
    let freeform =
        Freeform { w, h, paths: vec![FreePath { pts: vec![[100.0, 0.0], [200.0, 100.0], [0.0, 100.0]], closed: true }], ..Default::default() };
    let shape = InlineObject::Shape {
        kind: ShapeKind::Freeform,
        w,
        h,
        fill: None,
        stroke: None,
        stroke_width: 0.0,
        float: Float { wrap: Wrap::InFrontOfText, h_rel: Anchor::Page, v_rel: Anchor::Page, x: 100.0, y: 200.0, dist: 0.0, ..Default::default() },
        story: Some(id),
        effects: Default::default(),
        freeform: Some(std::sync::Arc::new(freeform)),
        extra: ShapeExtra { text_rect, ..Default::default() },
    };
    d.insert_object(&Pos::body(0, 0), shape, &Default::default()).unwrap();
    (d, id)
}

/// The shape's frame and the first line of its text: (left, top, wrap width).
fn first_line(text_rect: Option<TextRect>) -> (Rect, Option<(f32, f32, f32)>) {
    crate::test_fonts();
    let (d, id) = doc(text_rect);
    let l = super::textbox::lay(&d);
    let frame = l.pages[0].items.iter().find_map(|it| match it {
        Placed::Object { rect, story: StoryRef::Body, .. } => Some(*rect),
        _ => None,
    });
    let line = l.pages[0].items.iter().find_map(|it| match it {
        Placed::Lines { story: StoryRef::Part(s), para, l0, x, y, .. } if *s == id => para.lines.get(*l0).map(|ln| (*x, *y + ln.top, para.col_width)),
        _ => None,
    });
    (frame.expect("the shape is placed"), line)
}

#[test]
fn text_without_a_text_rectangle_uses_the_whole_frame() {
    let (frame, line) = first_line(None);
    let (x, y, width) = line.expect("the text is laid out");
    assert!((x - frame.x).abs() < 0.5, "starts at the frame's left: {x} vs {}", frame.x);
    assert!((y - frame.y).abs() < 0.5, "starts at the frame's top: {y} vs {}", frame.y);
    assert!((width - frame.w).abs() < 0.5, "wraps to the frame: {width} vs {}", frame.w);
}

#[test]
fn text_is_set_in_a_smaller_text_rectangle() {
    let (frame, line) = first_line(Some(TextRect::Frac { l: 0.25, t: 0.25, r: 0.75, b: 0.75 }));
    let (x, y, width) = line.expect("the text is laid out");
    assert!((x - (frame.x + frame.w / 4.0)).abs() < 0.5, "starts a quarter in: {x} vs {}", frame.x);
    assert!((y - (frame.y + frame.h / 4.0)).abs() < 0.5, "starts a quarter down: {y} vs {}", frame.y);
    assert!((width - frame.w / 2.0).abs() < 0.5, "wraps to half the frame: {width} vs {}", frame.w);
}

#[test]
fn a_custom_shape_without_a_text_rectangle_shows_no_text() {
    let (_, line) = first_line(Some(TextRect::Hidden));
    assert_eq!(line, None, "no line of the shape's text");
}
