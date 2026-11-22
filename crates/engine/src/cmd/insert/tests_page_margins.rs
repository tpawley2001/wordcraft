//! Insert › Page Number › Page Margins: the page number in a floating text box anchored in the
//! section's header, in the left or right margin and centred on the page; another margin insert
//! replaces it and Remove Page Numbers takes it away, as in Word.
use serde_json::{Value, json};
use wordcraft_doc::para::{Anchor, Float, FloatAlign, ShapeKind, Wrap};
use wordcraft_doc::{Align, Block, Document, InlineObject, StoryRef};

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn session() -> Session {
    Session::new(Document::from_text("Body text"))
}

/// Every text box shape at the top level of `story`'s paragraphs: (float, box story id).
fn text_boxes(s: &Session, story: StoryRef) -> Vec<(Float, u32)> {
    let mut out = Vec::new();
    for b in s.doc.story(story).expect("story") {
        if let Block::Para(p) = &**b {
            for o in &p.objects {
                if let InlineObject::Shape { kind: ShapeKind::TextBox, float, story: Some(id), .. } = o {
                    out.push((float.clone(), *id));
                }
            }
        }
    }
    out
}

fn header(id: &Value) -> StoryRef {
    StoryRef::Part(u32::try_from(id["story"].as_u64().expect("story id")).unwrap())
}

/// The PAGE field instructions in `story`'s paragraphs and whether every paragraph is centred.
fn page_fields(s: &Session, story: StoryRef) -> (Vec<String>, bool) {
    let mut codes = Vec::new();
    let mut centred = true;
    for b in s.doc.story(story).expect("box story") {
        if let Block::Para(p) = &**b {
            centred &= p.props.align == Some(Align::Center);
            for o in &p.objects {
                if let InlineObject::Field { instr, .. } = o {
                    codes.push(instr.trim().to_string());
                }
            }
        }
    }
    (codes, centred)
}

fn margin_shape(s: &Session, story: StoryRef) -> (InlineObject, Float) {
    let shapes: Vec<InlineObject> = s
        .doc
        .story(story)
        .unwrap()
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p.objects.clone()) } else { None })
        .flatten()
        .filter(|o| matches!(o, InlineObject::Shape { kind: ShapeKind::TextBox, .. }))
        .collect();
    assert_eq!(shapes.len(), 1, "exactly one margin text box in the header");
    let InlineObject::Shape { float, .. } = &shapes[0] else { panic!("a shape") };
    let f = float.clone();
    (shapes[0].clone(), f)
}

#[test]
fn page_margins_puts_a_centred_page_number_box_in_the_chosen_margin() {
    for (side, anchor) in [("left", Anchor::LeftMargin), ("right", Anchor::RightMargin)] {
        let mut s = session();
        let out = run(&mut s, "insert.pageNumber", json!({"position": "margins", "align": side}));
        let hdr = header(&out);
        let (shape, f) = margin_shape(&s, hdr);
        assert_eq!(f.wrap, Wrap::InFrontOfText, "{side}: in front of text");
        assert_eq!((f.h_rel, f.h_align), (anchor, Some(FloatAlign::Center)), "{side}: centred in the margin area");
        assert_eq!((f.v_rel, f.v_align), (Anchor::Page, Some(FloatAlign::Center)), "{side}: centred on the page");
        let InlineObject::Shape { fill, stroke, story: Some(id), .. } = shape else { panic!("{side}: a text box with a story") };
        assert!(fill.is_none() && stroke.is_none(), "{side}: no fill, no outline");
        let (codes, centred) = page_fields(&s, StoryRef::Part(id));
        assert_eq!(codes, vec!["PAGE".to_string()], "{side}: one PAGE field");
        assert!(centred, "{side}: the number is centred in its box");
    }
}

#[test]
fn another_margin_insert_replaces_the_menu_box() {
    let mut s = session();
    let first = run(&mut s, "insert.pageNumber", json!({"position": "margins", "align": "left"}));
    let hdr = header(&first);
    let old_box = text_boxes(&s, hdr)[0].1;
    let second = run(&mut s, "insert.pageNumber", json!({"position": "margins", "align": "right"}));
    assert_eq!(header(&second), hdr, "same header");
    let boxes = text_boxes(&s, hdr);
    assert_eq!(boxes.len(), 1, "one margin box after left then right");
    assert_eq!(boxes[0].0.h_rel, Anchor::RightMargin);
    assert!(!s.doc.parts.contains_key(&old_box) || old_box == boxes[0].1, "the replaced box's part is removed");

    let before = s.doc.story(hdr).unwrap().clone();
    run(&mut s, "insert.pageNumber", json!({"position": "margins", "align": "right"}));
    assert_eq!(text_boxes(&s, hdr).len(), 1, "right twice: still one box");
    assert_eq!(s.doc.story(hdr).unwrap().len(), before.len(), "the header keeps its paragraphs");
}

#[test]
fn remove_page_numbers_takes_the_margin_box_away() {
    let mut s = session();
    let out = run(&mut s, "insert.pageNumber", json!({"position": "margins", "align": "right"}));
    let hdr = header(&out);
    let box_id = text_boxes(&s, hdr)[0].1;
    let removed = run(&mut s, "insert.removePageNumbers", json!({}));
    assert_eq!(removed["removed"], 1);
    assert!(text_boxes(&s, hdr).is_empty(), "no box left");
    assert!(!s.doc.parts.contains_key(&box_id), "the box's part is gone");
    assert_eq!(s.doc.story(hdr).unwrap().len(), 1, "the emptied header keeps one paragraph");
}

#[test]
fn top_of_page_and_page_margins_both_stay() {
    let mut s = session();
    let top = run(&mut s, "insert.pageNumber", json!({"position": "top", "align": "right"}));
    let margins = run(&mut s, "insert.pageNumber", json!({"position": "margins", "align": "left"}));
    let hdr = header(&top);
    assert_eq!(header(&margins), hdr);
    assert_eq!(text_boxes(&s, hdr).len(), 1, "the margin box is there");
    let top_fields: usize = s
        .doc
        .story(hdr)
        .unwrap()
        .iter()
        .filter_map(|b| {
            if let Block::Para(p) = &**b {
                Some(p.objects.iter().filter(|o| matches!(o, InlineObject::Field { instr, .. } if instr.trim() == "PAGE")).count())
            } else {
                None
            }
        })
        .sum();
    assert_eq!(top_fields, 1, "Top of Page's PAGE field stays in the header");
}

#[test]
fn a_users_own_text_box_with_a_page_field_is_left_alone() {
    let mut s = session();
    let out = run(&mut s, "insert.pageNumber", json!({"position": "top", "align": "right"}));
    let hdr = header(&out);
    // The user's own box in the header: a text box with a PAGE field and other text.
    s.sel = crate::Selection::caret(s.doc.end_of(hdr));
    let made = run(&mut s, "insert.textBox", json!({"text": "Page "}));
    let user_box = StoryRef::Part(u32::try_from(made["story"].as_u64().unwrap()).unwrap());
    s.sel = crate::Selection::caret(s.doc.end_of(user_box));
    run(&mut s, "insert.pageNumber", json!({"position": "current"}));
    run(&mut s, "insert.pageNumber", json!({"position": "margins", "align": "left"}));
    assert_eq!(text_boxes(&s, hdr).len(), 2, "the user's box and the menu's box");
    run(&mut s, "insert.removePageNumbers", json!({}));
    let left = text_boxes(&s, hdr);
    assert_eq!(left.len(), 1, "only the user's box stays");
    assert_eq!(StoryRef::Part(left[0].1), user_box);
    assert_eq!(page_fields(&s, user_box).0, vec!["PAGE".to_string()], "its PAGE field stays");
}
