//! Insert › Page Number › Top of Page / Bottom of Page / Page Margins / Current Position insert the
//! document's own page-number building blocks (ECMA-376 §17.12; galleries pgNumT, pgNumB,
//! pgNumMargins and pgNum from ST_DocPartGallery §17.18.15), as in Word.

use serde_json::{Value, json};
use wordcraft_doc::{BuildingBlock, Document, StoryRef};

use crate::Session;

fn run(s: &mut Session, cmd: &str, v: Value) -> Value {
    s.run(cmd, &v).unwrap_or_else(|e| panic!("{cmd} {v}: {e:?}"))
}

/// A document building block holding one paragraph of `text`.
fn entry(name: &str, gallery: &str, text: &str) -> BuildingBlock {
    let src = Document::from_text(text);
    BuildingBlock { name: name.into(), gallery: gallery.into(), category: "General".into(), blocks: src.body.iter().cloned().collect(), ..Default::default() }
}

fn session(entries: Vec<BuildingBlock>) -> Session {
    let mut doc = Document::from_text("Alpha");
    doc.glossary = entries;
    Session::new(doc)
}

fn part_text(s: &Session, id: &Value) -> String {
    s.doc.plain_text(StoryRef::Part(u32::try_from(id.as_u64().expect("a story id")).unwrap()))
}

fn header_id(s: &mut Session) -> Value {
    run(s, "insert.header", json!({"preset": "blank"}))["story"].clone()
}

fn footer_id(s: &mut Session) -> Value {
    run(s, "insert.footer", json!({"preset": "blank"}))["story"].clone()
}

#[test]
fn a_top_of_page_entry_goes_into_the_header() {
    let mut s = session(vec![entry("Top mine", "pgNumT", "Top number"), entry("Bottom mine", "pgNumB", "Bottom number")]);
    let v = run(&mut s, "insert.pageNumber", json!({"position": "top", "entry": "Top mine"}));
    assert_eq!(part_text(&s, &v["story"]), "Top number");
    assert_eq!(v["story"], header_id(&mut s), "it is the section's header");
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha", "the body is untouched");
}

#[test]
fn a_bottom_of_page_entry_goes_into_the_footer() {
    let mut s = session(vec![entry("Bottom mine", "pgNumB", "Bottom number")]);
    let v = run(&mut s, "insert.pageNumber", json!({"position": "bottom", "entry": "Bottom mine"}));
    assert_eq!(part_text(&s, &v["story"]), "Bottom number");
    assert_eq!(v["story"], footer_id(&mut s), "it is the section's footer");
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha");
}

#[test]
fn a_page_margins_entry_goes_into_the_header() {
    let mut s = session(vec![entry("Side", "pgNumMargins", "Side number")]);
    let v = run(&mut s, "insert.pageNumber", json!({"position": "margins", "entry": "Side"}));
    assert_eq!(part_text(&s, &v["story"]), "Side number");
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha");
}

#[test]
fn a_current_position_entry_goes_in_at_the_caret() {
    let mut s = session(vec![entry("Here", "pgNum", "Num")]);
    run(&mut s, "insert.pageNumber", json!({"position": "current", "entry": "Here"}));
    let body = s.doc.plain_text(StoryRef::Body);
    assert!(body.contains("Num") && body.contains("Alpha"), "body now {body:?}");
}

#[test]
fn an_unknown_or_other_gallery_entry_changes_nothing() {
    let mut s = session(vec![entry("Bottom mine", "pgNumB", "Bottom number"), entry("Head", "hdrs", "Header")]);
    let before = s.doc.clone();
    for (position, name) in [("top", "Bottom mine"), ("top", "Head"), ("bottom", "Nope"), ("current", "Bottom mine")] {
        assert!(s.run("insert.pageNumber", &json!({"position": position, "entry": name})).is_err(), "{position} {name}");
    }
    assert!(s.doc == before, "the document is unchanged");
}
