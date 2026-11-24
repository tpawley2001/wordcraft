//! Restrict Editing › Filling in forms › Select sections (Word's Section Protection dialog): a
//! section whose `w:formProt` is off (ECMA-376 Part 1 §17.6.6) stays editable while the rest of
//! the document only takes form entries.

use serde_json::json;
use wordcraft_doc::{Document, Path, SectionProps, StoryRef};

use crate::Session;

/// Two sections: "Locked." ends section 1, "Free text." is section 2 (the last section).
fn two_sections() -> Session {
    let mut s = Session::new(Document::from_text("Locked.\nFree text."));
    let p = s.doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.section = Some(Box::new(SectionProps::default()));
    p.touch();
    s
}

fn select(s: &mut Session, text: &str) {
    s.run("select.text", &json!({"text": text})).unwrap();
}

fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

fn flags(s: &Session) -> Vec<Option<bool>> {
    s.doc.sections().iter().map(|(_, x)| x.form_prot).collect()
}

/// Section 2 unchecked, then Filling in forms enforced.
fn protected_but_section_two() -> Session {
    let mut s = two_sections();
    s.run("review.restrict", &json!({"sections": [true, false]})).unwrap();
    s.run("review.restrict", &json!({"mode": "forms"})).unwrap();
    s
}

#[test]
fn the_flag_is_written_per_section() {
    let mut s = two_sections();
    let st = s.run("review.restrict", &json!({"sections": [true, false]})).unwrap();
    assert_eq!(flags(&s), vec![None, Some(false)]);
    assert_eq!(st["sections"], json!([true, false]));
    s.run("review.restrict", &json!({"sections": [true, true]})).unwrap();
    assert_eq!(flags(&s), vec![None, None]);
}

#[test]
fn an_unprotected_section_takes_typing_and_formatting() {
    let mut s = protected_but_section_two();
    select(&mut s, "Free");
    s.run("text.insert", &json!({"text": "Open"})).unwrap();
    assert_eq!(body(&s), "Locked.\nOpen text.");
    select(&mut s, "Open");
    s.run("format.bold", &json!({})).unwrap();
    // Enter adds a paragraph inside the section.
    select(&mut s, "text.");
    s.run("caret.end", &json!({})).unwrap();
    s.run("text.newParagraph", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "More"})).unwrap();
    assert_eq!(body(&s), "Locked.\nOpen text.\nMore");
}

#[test]
fn a_protected_section_still_refuses_edits() {
    let mut s = protected_but_section_two();
    let before = body(&s);
    select(&mut s, "Locked");
    assert!(s.run("text.insert", &json!({"text": "x"})).is_err());
    assert!(s.run("format.bold", &json!({})).is_err());
    assert_eq!(body(&s), before);
}

#[test]
fn by_default_every_section_is_protected() {
    let mut s = two_sections();
    let st = s.run("review.restrict", &json!({"mode": "forms"})).unwrap();
    assert_eq!(st["sections"], json!([true, true]));
    let before = body(&s);
    select(&mut s, "Free");
    assert!(s.run("text.insert", &json!({"text": "x"})).is_err());
    assert_eq!(body(&s), before);
}

#[test]
fn the_list_must_name_every_section() {
    let mut s = two_sections();
    assert!(s.run("review.restrict", &json!({"sections": [true]})).is_err());
    assert!(s.run("review.restrict", &json!({"sections": [true, false, true]})).is_err());
    assert_eq!(flags(&s), vec![None, None]);
}

#[test]
fn sections_cannot_change_while_protection_is_on() {
    let mut s = two_sections();
    s.run("review.restrict", &json!({"mode": "forms"})).unwrap();
    assert!(s.run("review.restrict", &json!({"sections": [true, false]})).is_err());
    assert_eq!(flags(&s), vec![None, None]);
}

#[test]
fn the_flag_only_matters_for_filling_in_forms() {
    let mut s = two_sections();
    s.run("review.restrict", &json!({"sections": [true, false]})).unwrap();
    s.run("review.restrict", &json!({"mode": "readOnly"})).unwrap();
    let before = body(&s);
    select(&mut s, "Free");
    assert!(s.run("text.insert", &json!({"text": "x"})).is_err());
    assert_eq!(body(&s), before);
}

#[test]
fn undo_restores_the_flags() {
    let mut s = two_sections();
    s.run("review.restrict", &json!({"sections": [false, false]})).unwrap();
    assert_eq!(flags(&s), vec![Some(false), Some(false)]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(flags(&s), vec![None, None]);
}

#[test]
fn a_section_break_stays_refused_in_an_unprotected_section() {
    let mut s = protected_but_section_two();
    let n = s.doc.sections().len();
    select(&mut s, "Free");
    let _ = s.run("layout.break", &json!({"kind": "nextPage"}));
    assert_eq!(s.doc.sections().len(), n, "no new section under forms protection");
}
