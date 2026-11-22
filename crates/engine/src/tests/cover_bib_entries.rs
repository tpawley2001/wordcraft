//! Cover Pages and Bibliographies gallery entries (ECMA-376 §17.12 building blocks; gallery names
//! from ST_DocPartGallery): Insert › Cover Page puts the document's own cover at the start of the
//! body, replacing the cover there, and References › Bibliography inserts a Bibliographies entry at
//! the caret, as in Word.

use serde_json::{Value, json};
use wordcraft_doc::{BuildingBlock, Document, StoryRef};

use crate::Session;

fn run(s: &mut Session, cmd: &str, v: Value) -> Value {
    s.run(cmd, &v).unwrap_or_else(|e| panic!("{cmd} {v}: {e:?}"))
}

/// A document building block holding one paragraph of `text`.
fn entry(name: &str, gallery: &str, text: &str) -> BuildingBlock {
    let src = Document::from_text(text);
    BuildingBlock { name: name.into(), gallery: gallery.into(), category: "General".into(), blocks: src.body.to_vec(), ..Default::default() }
}

fn session(entries: Vec<BuildingBlock>) -> Session {
    let mut doc = Document::from_text("Alpha");
    doc.glossary = entries;
    let mut s = Session::new(doc);
    run(&mut s, "caret.docEnd", json!({}));
    s
}

fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

#[test]
fn a_cover_entry_goes_to_the_start_of_the_document_wherever_the_caret_is() {
    let mut s = session(vec![entry("Mine", "coverPg", "Our cover")]);
    run(&mut s, "insert.coverPage", json!({"entry": "Mine"}));
    let text = body(&s);
    assert!(text.starts_with("Our cover"), "the cover comes first: {text:?}");
    assert!(text.contains("Alpha"), "the body text stays: {text:?}");
}

#[test]
fn a_second_cover_entry_replaces_the_first() {
    let mut s = session(vec![entry("Mine", "coverPg", "Our cover"), entry("Two", "coverPg", "Second cover")]);
    run(&mut s, "insert.coverPage", json!({"entry": "Mine"}));
    run(&mut s, "insert.coverPage", json!({"entry": "Two"}));
    let text = body(&s);
    assert!(text.starts_with("Second cover"), "the new cover comes first: {text:?}");
    assert!(!text.contains("Our cover"), "the old cover is gone: {text:?}");
    assert_eq!(text.matches("Alpha").count(), 1, "the body text stays once: {text:?}");
}

#[test]
fn remove_current_cover_page_removes_an_inserted_entry() {
    let mut s = session(vec![entry("Mine", "coverPg", "Our cover")]);
    run(&mut s, "insert.coverPage", json!({"entry": "Mine"}));
    let v = run(&mut s, "insert.removeCoverPage", json!({}));
    assert_eq!(v["removed"], true);
    assert_eq!(body(&s).trim_end(), "Alpha");
}

#[test]
fn an_unknown_cover_entry_changes_nothing() {
    // An entry of another gallery doesn't count either.
    let mut s = session(vec![entry("Mine", "bib", "Not a cover")]);
    for name in ["Nope", "Mine"] {
        assert!(s.run("insert.coverPage", &json!({"entry": name})).is_err(), "{name}");
    }
    assert_eq!(body(&s), "Alpha");
}

#[test]
fn a_bibliography_entry_is_inserted_at_the_caret() {
    let mut s = session(vec![entry("Sources", "bib", "My sources")]);
    run(&mut s, "references.bibliography", json!({"entry": "Sources"}));
    let text = body(&s);
    let (a, m) = (text.find("Alpha"), text.find("My sources"));
    assert!(a.is_some() && m.is_some() && a < m, "the entry follows the text at the caret: {text:?}");
}

#[test]
fn an_unknown_bibliography_entry_changes_nothing() {
    let mut s = session(vec![entry("Mine", "coverPg", "Our cover")]);
    for name in ["Nope", "Mine"] {
        assert!(s.run("references.bibliography", &json!({"entry": name})).is_err(), "{name}");
    }
    assert_eq!(body(&s), "Alpha");
}
