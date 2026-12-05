//! Accept and Reject All keep the caret at its place in the text that stays (#8910).
use super::*;
use wordcraft_doc::Document;

fn body_para(s: &Session) -> &wordcraft_doc::Paragraph {
    match s.doc.body.first().map(|b| &**b) {
        Some(wordcraft_doc::Block::Para(p)) => p,
        _ => panic!("the body starts with a paragraph"),
    }
}

/// #8910: a tracked "€" before "a", with the caret between them, resolved by `command`.
fn caret_after_resolving(inserted: bool, command: &str) -> (String, usize, usize) {
    let mut s = Session::new(Document::new());
    if inserted {
        s.run("document.setText", &json!({"text": "a"})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}})).unwrap();
        s.run("text.insert", &json!({"text": "\u{20ac}"})).unwrap();
    } else {
        s.run("document.setText", &json!({"text": "\u{20ac}a"})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 3}})).unwrap();
        s.run("text.delete", &json!({})).unwrap();
    }
    s.run("select.range", &json!({"anchor": {"block": 0, "off": 3}, "focus": {"block": 0, "off": 3}})).unwrap();
    s.run(command, &json!({})).unwrap();
    (body_para(&s).text.clone(), s.sel.anchor.off, s.sel.focus.off)
}

/// #8910: the caret stays between the "€" and the "a" whenever both stay, and before the "a"
/// when the "€" goes.
#[test]
fn resolve_all_keeps_the_caret_in_surviving_text() {
    let (text, a, f) = caret_after_resolving(false, "review.rejectAll");
    assert_eq!(text, "\u{20ac}a");
    assert_eq!((a, f), (3, 3), "nothing removed before the caret");
    let (text, a, f) = caret_after_resolving(true, "review.rejectAll");
    assert_eq!(text, "a");
    assert_eq!((a, f), (0, 0), "the caret stays before the a");
    let (text, a, f) = caret_after_resolving(true, "review.acceptAll");
    assert_eq!(text, "\u{20ac}a");
    assert_eq!((a, f), (3, 3), "nothing removed before the caret");
}

/// #8910: with only Insertions and Deletions shown, resolving the shown changes keeps the caret
/// before the "a" too.
#[test]
fn reject_shown_text_changes_keeps_the_caret_before_surviving_text() {
    let mut s = Session::new(Document::new());
    s.prefs.markup.formatting = false;
    s.run("document.setText", &json!({"text": "a"})).unwrap();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("select.range", &json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}})).unwrap();
    s.run("text.insert", &json!({"text": "\u{20ac}"})).unwrap();
    s.run("select.range", &json!({"anchor": {"block": 0, "off": 3}, "focus": {"block": 0, "off": 3}})).unwrap();
    s.run("review.rejectAll", &json!({"shown": true})).unwrap();
    assert_eq!(body_para(&s).text, "a");
    assert_eq!((s.sel.anchor.off, s.sel.focus.off), (0, 0), "the caret stays before the a");
}

/// #8910: a selection over a tracked deletion maps each end, so neither ends up past the "a".
#[test]
fn accept_all_maps_each_selection_end_into_surviving_text() {
    let mut s = Session::new(Document::new());
    s.run("document.setText", &json!({"text": "x\u{20ac}\u{20ac}a"})).unwrap();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("select.range", &json!({"anchor": {"block": 0, "off": 1}, "focus": {"block": 0, "off": 7}})).unwrap();
    s.run("text.delete", &json!({})).unwrap();
    s.run("select.range", &json!({"anchor": {"block": 0, "off": 1}, "focus": {"block": 0, "off": 7}})).unwrap();
    s.run("review.acceptAll", &json!({})).unwrap();
    assert_eq!(body_para(&s).text, "xa");
    assert!(s.sel.anchor.off <= 1 && s.sel.focus.off <= 1, "both ends stay before the a: {:?}", (s.sel.anchor.off, s.sel.focus.off));
}
