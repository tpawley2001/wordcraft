//! Review › Comments › Delete › Delete All Comments Shown (`review.deleteComment` with `all` and
//! `shown`): deletes the comments the reader sees. With Display for Review = No Markup no comment
//! shows, so nothing is deleted and no undo step is added.

use serde_json::{Value, json};
use wordcraft_doc::{Document, Path, Pos, StoryRef};
use wordcraft_engine::{Selection, Session};

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.run(id, &params).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// Two paragraphs, a comment on the first word of each.
fn two_comments() -> Session {
    let mut s = Session::new(Document::from_text("First paragraph\nSecond paragraph"));
    s.view.proofing = false;
    for para in 0..2 {
        s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(para), off: 1 });
        run(&mut s, "review.newComment", json!({"text": format!("note {para}")}));
    }
    assert_eq!(s.doc.comments.len(), 2);
    s
}

#[test]
fn delete_all_comments_shown_deletes_every_shown_comment() {
    let mut s = two_comments();
    run(&mut s, "review.markup", json!({"value": "all"}));
    let depth = s.undo_depth();
    let out = run(&mut s, "review.deleteComment", json!({"all": true, "shown": true}));
    assert!(s.doc.comments.is_empty(), "both comments are shown, so both go");
    assert_eq!(out["deleted"].as_array().map(Vec::len), Some(2));
    assert_eq!(s.undo_depth(), depth + 1, "one undo step");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc.comments.len(), 2, "Undo brings both back");
}

#[test]
fn delete_all_comments_shown_deletes_nothing_under_no_markup() {
    let mut s = two_comments();
    run(&mut s, "review.markup", json!({"value": "noMarkup"}));
    let depth = s.undo_depth();
    let out = run(&mut s, "review.deleteComment", json!({"all": true, "shown": true}));
    assert_eq!(s.doc.comments.len(), 2, "No Markup shows no comment");
    assert_eq!(out["deleted"], json!([]));
    assert_eq!(s.undo_depth(), depth, "no undo step for nothing");
}

#[test]
fn delete_all_comments_in_document_ignores_the_view() {
    let mut s = two_comments();
    run(&mut s, "review.markup", json!({"value": "noMarkup"}));
    run(&mut s, "review.deleteComment", json!({"all": true}));
    assert!(s.doc.comments.is_empty());
}
