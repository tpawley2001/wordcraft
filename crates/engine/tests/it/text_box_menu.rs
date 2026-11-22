//! Insert › Text Box menu (`insert.textBox`): Simple Text Box (`preset: "simple"`), the document's
//! Text Boxes gallery entries (`entry`, building-block gallery `txtBox`, ECMA-376 Part 1 §17.12.6),
//! and Draw Text Box (no params, unchanged).

use serde_json::{Value, json};
use wordcraft_doc::para::{Anchor, FloatAlign, InlineObject, ShapeKind, Wrap};
use wordcraft_doc::{Block, BuildingBlock, Document, Path, Pos, StoryRef};
use wordcraft_engine::{Selection, Session};

const PLACEHOLDER: &str = "[Type the text of your text box here.]";

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.run(id, &params).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn session(text: &str) -> Session {
    let mut s = Session::new(Document::from_text(text));
    s.view.proofing = false;
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(0), off: 0 });
    s
}

fn entry(name: &str, gallery: &str, text: &str) -> BuildingBlock {
    let src = Document::from_text(text);
    BuildingBlock { name: name.into(), gallery: gallery.into(), category: "General".into(), blocks: src.body.to_vec(), ..Default::default() }
}

/// Every text box shape in the body's paragraphs.
fn text_boxes(s: &Session) -> Vec<InlineObject> {
    s.doc
        .body
        .iter()
        .filter_map(|b| match &**b {
            Block::Para(p) => Some(p.objects.clone()),
            _ => None,
        })
        .flatten()
        .filter(|o| matches!(o, InlineObject::Shape { kind: ShapeKind::TextBox, .. }))
        .collect()
}

#[test]
fn simple_text_box_floats_square_centred_with_its_placeholder_selected() {
    let mut s = session("Body text");
    let depth = s.undo_depth();
    run(&mut s, "insert.textBox", json!({"preset": "simple"}));
    assert_eq!(s.undo_depth(), depth + 1, "one undo step");
    let boxes = text_boxes(&s);
    assert_eq!(boxes.len(), 1);
    let InlineObject::Shape { w, h, float, story: Some(id), .. } = &boxes[0] else { panic!("a text box with a story") };
    assert_eq!((*w, *h), (252.0, 72.0));
    assert_eq!(float.wrap, Wrap::Square);
    assert_eq!(float.h_rel, Anchor::Column);
    assert_eq!(float.h_align, Some(FloatAlign::Center));
    assert_eq!(float.v_rel, Anchor::Paragraph);
    assert_eq!(float.v_align, None);
    assert_eq!(float.y, 0.0);
    let story = StoryRef::Part(*id);
    assert_eq!(s.doc.plain_text(story).trim_end_matches(['\r', '\n']), PLACEHOLDER);
    // The whole placeholder is selected, so typing replaces it.
    assert_eq!(s.sel.anchor.story, story);
    assert_eq!(s.sel.focus.story, story);
    let (lo, hi) = (s.sel.anchor.off.min(s.sel.focus.off), s.sel.anchor.off.max(s.sel.focus.off));
    assert_eq!((lo, hi), (0, PLACEHOLDER.chars().count()));
    run(&mut s, "text.insert", json!({"text": "Hi"}));
    assert_eq!(s.doc.plain_text(story).trim_end_matches(['\r', '\n']), "Hi");
}

#[test]
fn simple_text_box_takes_text_and_size() {
    let mut s = session("Body text");
    run(&mut s, "insert.textBox", json!({"preset": "simple", "text": "Quote", "width": 200, "height": 50}));
    let boxes = text_boxes(&s);
    let InlineObject::Shape { w, h, story: Some(id), .. } = &boxes[0] else { panic!("a text box") };
    assert_eq!((*w, *h), (200.0, 50.0));
    assert_eq!(s.doc.plain_text(StoryRef::Part(*id)).trim_end_matches(['\r', '\n']), "Quote");
}

#[test]
fn an_unknown_preset_is_refused() {
    let mut s = session("Body text");
    assert!(s.run("insert.textBox", &json!({"preset": "austin"})).is_err());
    assert!(text_boxes(&s).is_empty());
}

#[test]
fn draw_text_box_is_unchanged() {
    let mut s = session("Body text");
    run(&mut s, "insert.textBox", json!({}));
    let boxes = text_boxes(&s);
    assert_eq!(boxes.len(), 1);
    let InlineObject::Shape { w, h, float, story: Some(id), .. } = &boxes[0] else { panic!("a text box") };
    assert_eq!((*w, *h), (144.0, 72.0));
    assert_eq!(float.wrap, Wrap::Inline);
    assert_eq!(s.doc.plain_text(StoryRef::Part(*id)).trim_end_matches(['\r', '\n']), "");
    assert!(s.sel.is_collapsed());
}

#[test]
fn a_text_boxes_gallery_entry_is_inserted_in_one_step() {
    let mut s = session("Body text");
    s.doc.glossary = vec![entry("Pull quote", "docParts", "wrong gallery"), entry("Pull quote", "txtBox", "From the gallery")];
    let depth = s.undo_depth();
    run(&mut s, "insert.textBox", json!({"entry": "Pull quote"}));
    assert_eq!(s.undo_depth(), depth + 1, "one undo step");
    let body = s.doc.plain_text(StoryRef::Body);
    assert!(body.contains("From the gallery"), "body: {body:?}");
    assert!(!body.contains("wrong gallery"), "only the txtBox entry: {body:?}");
    run(&mut s, "edit.undo", json!({}));
    assert!(!s.doc.plain_text(StoryRef::Body).contains("From the gallery"));
}

#[test]
fn an_entry_only_in_another_gallery_is_refused() {
    let mut s = session("Body text");
    s.doc.glossary = vec![entry("Pull quote", "docParts", "wrong gallery")];
    let before = s.doc.plain_text(StoryRef::Body);
    let depth = s.undo_depth();
    let err = s.run("insert.textBox", &json!({"entry": "Pull quote"})).expect_err("no txtBox entry");
    assert!(err.to_string().contains("Pull quote"), "{err}");
    assert_eq!(s.doc.plain_text(StoryRef::Body), before);
    assert_eq!(s.undo_depth(), depth);
}
