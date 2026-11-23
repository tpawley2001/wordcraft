//! A master document's subdocument anchor is no text to edit: Backspace after it or Delete
//! before it removes the whole anchor at once, and Undo brings it back.

use serde_json::json;
use std::sync::Arc;
use wordcraft_doc::{Block, Document, Paragraph, Pos, SubDocument, para_block};

use crate::Session;
use crate::session::Selection;

fn master() -> Session {
    let mut d = Document::new();
    d.body = vec![
        para_block(Paragraph::with_text("Before", Default::default())),
        Arc::new(Block::SubDocument(SubDocument { target: "Chapter1.docx".into(), external: true })),
        para_block(Paragraph::with_text("After", Default::default())),
    ];
    Session::new(d)
}

fn anchors(s: &Session) -> usize {
    s.doc.body.iter().filter(|b| matches!(***b, Block::SubDocument(_))).count()
}

fn texts(s: &Session) -> Vec<String> {
    s.doc.body.iter().filter_map(|b| b.as_para()).map(|p| p.text.clone()).collect()
}

#[test]
fn backspace_after_the_anchor_removes_it_whole() {
    let mut s = master();
    s.set_selection(Selection::caret(Pos::body(2, 0)));
    s.run("text.backspace", &json!({})).unwrap();
    assert_eq!(anchors(&s), 0);
    assert_eq!(texts(&s), ["Before", "After"], "the text on either side is untouched");
    assert_eq!(s.doc.para_at(&s.sel.focus).map(|p| p.text.as_str()), Some("After"));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(anchors(&s), 1);
}

#[test]
fn delete_before_the_anchor_removes_it_whole() {
    let mut s = master();
    s.set_selection(Selection::caret(Pos::body(0, "Before".len())));
    s.run("text.delete", &json!({})).unwrap();
    assert_eq!(anchors(&s), 0);
    assert_eq!(texts(&s), ["Before", "After"]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(anchors(&s), 1);
}

#[test]
fn arrow_keys_step_over_the_anchor() {
    let mut s = master();
    s.set_selection(Selection::caret(Pos::body(0, "Before".len())));
    s.run("caret.right", &json!({})).unwrap();
    assert_eq!(s.sel.focus.path.0, [2]);
    s.run("caret.left", &json!({})).unwrap();
    assert_eq!(s.sel.focus.path.0, [0]);
}
