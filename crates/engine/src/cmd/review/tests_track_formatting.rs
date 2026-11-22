//! Track formatting is the document's setting (`w:doNotTrackFormatting`), like Track moves:
//! `review.trackingOptions {"trackFormatting"}` changes the document (one undo step, refused under
//! protection), and whether a formatting change is recorded follows the document's value.
//! Read through `review.trackingOptions` and serde JSON so this compiles before the field exists.

use serde_json::{Value, json};
use wordcraft_doc::Document;

use crate::Session;

fn doc_setting(s: &Session) -> Value {
    serde_json::to_value(&s.doc.settings).unwrap()["trackFormatting"].clone()
}

#[test]
fn track_formatting_is_a_document_setting_with_one_undo_step() {
    let mut s = Session::new(Document::new());
    assert_eq!(s.run("review.trackingOptions", &json!({})).unwrap()["trackFormatting"], true);
    assert_eq!(doc_setting(&s), json!(true));
    assert!(!s.can_undo());
    assert_eq!(s.run("review.trackingOptions", &json!({"trackFormatting": true})).unwrap()["trackFormatting"], true);
    assert!(!s.can_undo(), "no change, no undo step");
    assert_eq!(s.run("review.trackingOptions", &json!({"trackFormatting": false})).unwrap()["trackFormatting"], false);
    assert_eq!(doc_setting(&s), json!(false));
    assert!(s.dirty);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(doc_setting(&s), json!(true));
    assert!(!s.can_undo());
    // A refused parameter changes nothing.
    assert!(s.run("review.trackingOptions", &json!({"trackFormatting": false, "moveToMark": "sparkles"})).is_err());
    assert_eq!(doc_setting(&s), json!(true));
}

/// What `format.bold` over the whole text records with Track Changes on and Track formatting `on`.
fn bold_revisions(on: bool) -> (Session, usize) {
    let mut s = Session::new(Document::from_text("Some words here."));
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("review.trackingOptions", &json!({"trackFormatting": on})).unwrap();
    let before = s.doc.revisions.len();
    s.run("select.all", &json!({})).unwrap();
    s.run("format.bold", &json!({})).unwrap();
    let added = s.doc.revisions.len() - before;
    (s, added)
}

#[test]
fn a_document_with_track_formatting_off_records_no_formatting_revision() {
    let (off, added_off) = bold_revisions(false);
    assert_eq!(added_off, 0, "Track formatting off: bold applied without a revision");
    let p = serde_json::to_value(off.doc.para_at(&wordcraft_doc::Pos::body(0, 0)).unwrap()).unwrap();
    assert!(p.to_string().contains("\"bold\":true"), "the text is still bold: {p}");
    let (_, added_on) = bold_revisions(true);
    assert!(added_on > 0, "Track formatting on (Word's default): the bold is a tracked formatting change");
}

#[test]
fn protection_refuses_changing_track_formatting() {
    let mut s = Session::new(Document::from_text("Locked text."));
    for mode in ["readOnly", "comments", "forms"] {
        s.run("review.restrict", &json!({"mode": mode})).unwrap();
        assert!(s.run("review.trackingOptions", &json!({"trackFormatting": false})).is_err(), "{mode}");
        assert_eq!(doc_setting(&s), json!(true), "{mode}");
        s.run("review.restrict", &json!({"stop": true})).unwrap();
    }
}
