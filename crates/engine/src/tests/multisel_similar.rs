//! Select All Text With Similar Formatting and Find In select every match as separate pieces, as in Word.
use super::{run, text};
use serde_json::json;
use wordcraft_doc::{Document, Pos};

use crate::Session;

/// "alpha beta gamma delta" with "beta" (6..10) and "delta" (17..22) bold, caret in "beta".
fn bold_pair() -> Session {
    let mut s = Session::new(Document::from_text("alpha beta gamma delta"));
    for (start, end) in [(6, 10), (17, 22)] {
        run(&mut s, "select.range", json!({"anchor": Pos::body(0, start), "focus": Pos::body(0, end)}));
        run(&mut s, "format.bold", json!({"value": true}));
    }
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 7)}));
    run(&mut s, "file.options", json!({"smartCutPaste": false}));
    s
}

fn italic_at(s: &Session, off: usize) -> bool {
    s.doc.para_at(&Pos::body(0, 0)).unwrap().props_of_char(off).italic == Some(true)
}

fn bold_at(s: &Session, off: usize) -> bool {
    s.doc.para_at(&Pos::body(0, 0)).unwrap().props_of_char(off).bold == Some(true)
}

#[test]
fn similar_formatting_selects_every_match_as_pieces() {
    let mut s = bold_pair();
    let r = run(&mut s, "select.similar", json!({}));
    assert_eq!(r["runs"], 2, "return value unchanged");
    run(&mut s, "format.italic", json!({"value": true}));
    assert!(italic_at(&s, 6) && italic_at(&s, 9), "beta is a piece");
    assert!(italic_at(&s, 17) && italic_at(&s, 21), "delta is a piece too");
    assert!(!italic_at(&s, 5) && !italic_at(&s, 11) && !italic_at(&s, 16), "text between the pieces stays plain");
}

#[test]
fn similar_formatting_delete_removes_every_piece_in_one_undo_step() {
    let mut s = bold_pair();
    run(&mut s, "select.similar", json!({}));
    run(&mut s, "text.delete", json!({}));
    assert_eq!(text(&s), "alpha  gamma ");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "alpha beta gamma delta");
}

#[test]
fn find_select_all_selects_every_match_in_the_main_document() {
    // cat 0..3, dog 4..7, cat 8..11, bird 12..16, cat 17..20
    let mut s = Session::new(Document::from_text("cat dog cat bird cat"));
    run(&mut s, "file.options", json!({"smartCutPaste": false}));
    let r = run(&mut s, "edit.findSelectAll", json!({"text": "cat"}));
    assert_eq!(r["count"], 3);
    run(&mut s, "format.bold", json!({"value": true}));
    for off in [0, 2, 8, 10, 17, 19] {
        assert!(bold_at(&s, off), "match char {off} bold");
    }
    for off in [3, 4, 7, 12, 16] {
        assert!(!bold_at(&s, off), "non-match char {off} stays plain");
    }
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.findSelectAll", json!({"text": "cat"}));
    run(&mut s, "text.delete", json!({}));
    assert_eq!(text(&s), " dog  bird ");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "cat dog cat bird cat");
}

#[test]
fn find_select_all_honours_find_options_and_leaves_selection_when_nothing_matches() {
    let mut s = Session::new(Document::from_text("Cat cat CAT"));
    assert_eq!(run(&mut s, "edit.findSelectAll", json!({"text": "cat", "matchCase": true}))["count"], 1);
    assert_eq!(run(&mut s, "edit.findSelectAll", json!({"text": "cat", "matchCase": false}))["count"], 3);
    run(&mut s, "select.range", json!({"anchor": Pos::body(0, 0), "focus": Pos::body(0, 3)}));
    let before = s.sel.clone();
    assert_eq!(run(&mut s, "edit.findSelectAll", json!({"text": "zebra"}))["count"], 0);
    assert_eq!(s.sel, before, "no match leaves the selection as it was");
}
