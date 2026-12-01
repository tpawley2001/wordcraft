//! Left/Right and Ctrl+Left/Right step over tracked text that Display for Review hides (No
//! Markup and Simple Markup hide deletions, Original hides insertions), as in Word (#8268).
use super::*;

/// "one two three" with "two " (offsets 4..8) deleted, tracked.
fn deleted() -> Session {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "one two three"}));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    run(&mut s, "select.text", json!({"text": "two "}));
    run(&mut s, "text.delete", json!({}));
    s
}

/// "one three" with "XY" inserted at offset 4 (4..6), tracked.
fn inserted() -> Session {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "one three"}));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    run(&mut s, "caret.docStart", json!({}));
    for _ in 0..4 {
        run(&mut s, "caret.right", json!({}));
    }
    run(&mut s, "text.insert", json!({"text": "XY"}));
    s
}

/// Puts the caret at `off` in the first paragraph (All Markup, where every offset is a step).
fn caret_at(s: &mut Session, off: usize) {
    run(s, "review.markup", json!({"value": "all"}));
    run(s, "caret.docStart", json!({}));
    for _ in 0..off {
        run(s, "caret.right", json!({}));
    }
    assert_eq!(s.sel.focus.off, off, "setup");
}

fn press(s: &mut Session, id: &str, n: usize, v: serde_json::Value) {
    for _ in 0..n {
        run(s, id, v.clone());
    }
}

#[test]
fn right_crosses_a_hidden_deletion_and_the_next_visible_character() {
    for mode in ["noMarkup", "simple"] {
        let mut s = deleted();
        caret_at(&mut s, 3);
        run(&mut s, "review.markup", json!({"value": mode}));
        press(&mut s, "caret.right", 2, json!({}));
        assert_eq!(s.sel.focus.off, 9, "{mode}: past ' ' and 't' of 'three'");
    }
}

#[test]
fn all_markup_still_steps_through_deleted_text() {
    let mut s = deleted();
    caret_at(&mut s, 3);
    press(&mut s, "caret.right", 2, json!({}));
    assert_eq!(s.sel.focus.off, 5);
}

#[test]
fn left_crosses_a_hidden_deletion() {
    let mut s = deleted();
    caret_at(&mut s, 9);
    run(&mut s, "review.markup", json!({"value": "noMarkup"}));
    press(&mut s, "caret.left", 2, json!({}));
    assert_eq!(s.sel.focus.off, 3);
}

#[test]
fn word_right_skips_a_hidden_word() {
    let mut s = deleted();
    caret_at(&mut s, 0);
    run(&mut s, "review.markup", json!({"value": "noMarkup"}));
    press(&mut s, "caret.wordRight", 2, json!({}));
    assert_eq!(s.sel.focus.off, 13, "one -> three -> end");

    let mut s = deleted();
    caret_at(&mut s, 0);
    press(&mut s, "caret.wordRight", 2, json!({}));
    assert_eq!(s.sel.focus.off, 8, "All Markup: one -> two -> three");
}

#[test]
fn shift_right_extends_over_a_hidden_deletion() {
    let mut s = deleted();
    caret_at(&mut s, 3);
    run(&mut s, "review.markup", json!({"value": "noMarkup"}));
    press(&mut s, "caret.right", 2, json!({"extend": true}));
    assert_eq!((s.sel.anchor.off, s.sel.focus.off), (3, 9));
}

#[test]
fn original_crosses_a_hidden_insertion() {
    let mut s = inserted();
    caret_at(&mut s, 3);
    run(&mut s, "review.markup", json!({"value": "original"}));
    press(&mut s, "caret.right", 2, json!({}));
    assert_eq!(s.sel.focus.off, 7, "past ' ' and 't' of 'three'");
}
