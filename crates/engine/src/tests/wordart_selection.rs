//! Insert WordArt with text selected turns that text into the WordArt (as in Word).

use serde_json::json;
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Document, Paragraph, StoryRef, para_block};

use crate::Session;

fn run(s: &mut Session, id: &str, v: serde_json::Value) -> serde_json::Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn session(paras: &[&str]) -> Session {
    let mut d = Document::new();
    d.body = paras.iter().map(|t| para_block(Paragraph::with_text(t, CharProps::default()))).collect();
    Session::new(d)
}

fn body_text(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body).chars().filter(|c| *c != '\u{FFFC}').collect()
}

#[test]
fn selected_text_becomes_the_wordart_text() {
    let mut s = session(&["Title here"]);
    run(&mut s, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 5}}));
    let r = run(&mut s, "insert.wordArt", json!({"style": "solid"}));
    let id = r["story"].as_u64().unwrap() as u32;
    assert_eq!(s.doc.plain_text(StoryRef::Part(id)).trim_end(), "Title");
    assert_eq!(body_text(&s).trim_end(), " here");
    // One undo step brings the paragraph back as it was.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(body_text(&s).trim_end(), "Title here");
}

#[test]
fn a_caret_or_blank_selection_keeps_the_placeholder() {
    let mut s = session(&["Title here"]);
    let r = run(&mut s, "insert.wordArt", json!({"style": "solid"}));
    let id = r["story"].as_u64().unwrap() as u32;
    assert_eq!(s.doc.plain_text(StoryRef::Part(id)).trim_end(), "Your text here");
    assert_eq!(body_text(&s).trim_end(), "Title here");

    let mut s = session(&["A   B"]);
    run(&mut s, "select.range", json!({"anchor": {"block": 0, "off": 1}, "focus": {"block": 0, "off": 4}}));
    let r = run(&mut s, "insert.wordArt", json!({"style": "solid"}));
    let id = r["story"].as_u64().unwrap() as u32;
    assert_eq!(s.doc.plain_text(StoryRef::Part(id)).trim_end(), "Your text here");
}

#[test]
fn explicit_text_wins_over_the_selection() {
    let mut s = session(&["Title here"]);
    run(&mut s, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 5}}));
    let r = run(&mut s, "insert.wordArt", json!({"text": "Other", "style": "solid"}));
    let id = r["story"].as_u64().unwrap() as u32;
    assert_eq!(s.doc.plain_text(StoryRef::Part(id)).trim_end(), "Other");
}

#[test]
fn a_selection_over_two_paragraphs_keeps_both_in_the_box() {
    let mut s = session(&["One", "Two", "Rest"]);
    run(&mut s, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 1, "off": 3}}));
    let r = run(&mut s, "insert.wordArt", json!({"style": "solid"}));
    let id = r["story"].as_u64().unwrap() as u32;
    let part = &s.doc.parts[&id];
    assert_eq!(part.blocks.len(), 2, "one paragraph per selected paragraph");
    let words: Vec<String> = part
        .blocks
        .iter()
        .map(|b| match b.as_ref() {
            wordcraft_doc::Block::Para(p) => p.plain_text(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(words, ["One", "Two"]);
    assert!(!body_text(&s).contains("One") && !body_text(&s).contains("Two"));
    assert!(body_text(&s).contains("Rest"));
}

#[test]
fn the_selected_text_is_capped_at_1000_characters() {
    let long = "x".repeat(1500);
    let mut s = session(&[&long]);
    run(&mut s, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 1500}}));
    let r = run(&mut s, "insert.wordArt", json!({"style": "solid"}));
    let id = r["story"].as_u64().unwrap() as u32;
    assert_eq!(s.doc.plain_text(StoryRef::Part(id)).trim_end().chars().count(), 1000);
}
