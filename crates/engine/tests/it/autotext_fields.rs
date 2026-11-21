//! Update Field (F9) on AUTOTEXT and GLOSSARY (the named AutoText entry, ECMA-376 Part 1
//! §17.16.5.5; GLOSSARY is the same field in Word's binary format), AUTOTEXTLIST (its text,
//! §17.16.5.6), PRIVATE (§17.16.5.48) and PRINT (§17.16.5.46), which show nothing.

use serde_json::{Value, json};
use wordcraft_doc::{BuildingBlock, Document, StoryRef};
use wordcraft_engine::Session;

const MISSING: &str = "Error! AutoText entry not defined.";

fn run(s: &mut Session, id: &str, params: Value) {
    s.run(id, &params).unwrap_or_else(|e| panic!("{id}: {e}"));
}

/// The body text with line breaks as `|` and paragraph marks as `\n`, trailing ones dropped.
fn body(s: &Session) -> String {
    let t = s.doc.plain_text(StoryRef::Body).replace('\u{b}', "|").replace(['\r', '\u{2028}'], "\n");
    t.trim_end_matches('\n').to_string()
}

/// An AutoText entry in the document's own building blocks; `\n` in `text` starts a new paragraph.
fn auto_text(name: &str, text: &str) -> BuildingBlock {
    let src = Document::from_text(text);
    BuildingBlock { name: name.into(), gallery: "autoTxt".into(), category: "General".into(), blocks: src.body.to_vec(), ..Default::default() }
}

/// A document whose glossary holds `entries`, holding just `instr` (stored result `old`), after F9.
fn updated(entries: Vec<BuildingBlock>, instr: &str) -> String {
    let mut doc = Document::new();
    doc.glossary = entries;
    let mut s = Session::new(doc);
    run(&mut s, "insert.field", json!({"instr": instr, "result": "old"}));
    run(&mut s, "references.updateFields", json!({}));
    body(&s)
}

fn sig() -> Vec<BuildingBlock> {
    vec![auto_text("Sig", "Kind regards"), auto_text("Address", "1 Main St")]
}

#[test]
fn autotext_shows_the_named_entry() {
    assert_eq!(updated(sig(), "AUTOTEXT Sig"), "Kind regards");
    assert_eq!(updated(sig(), r#"AUTOTEXT "Sig""#), "Kind regards");
    assert_eq!(updated(sig(), "AUTOTEXT Address"), "1 Main St");
}

#[test]
fn autotext_names_ignore_case() {
    assert_eq!(updated(sig(), "AUTOTEXT sig"), "Kind regards");
    assert_eq!(updated(sig(), "autotext SIG"), "Kind regards");
}

#[test]
fn autotext_without_the_entry_shows_words_error() {
    assert_eq!(updated(sig(), "AUTOTEXT Nope"), MISSING);
    // F3 takes a unique prefix; the field does not.
    assert_eq!(updated(sig(), "AUTOTEXT Si"), MISSING);
    assert_eq!(updated(Vec::new(), "AUTOTEXT Sig"), MISSING);
}

#[test]
fn glossary_is_the_same_field_as_autotext() {
    assert_eq!(updated(sig(), "GLOSSARY Sig"), "Kind regards");
    assert_eq!(updated(sig(), "GLOSSARY Nope"), MISSING);
}

#[test]
fn autotext_follows_its_format_switch() {
    assert_eq!(updated(sig(), r"AUTOTEXT Sig \* Upper"), "KIND REGARDS");
}

#[test]
fn a_two_paragraph_entry_joins_its_paragraphs_with_a_line_break() {
    assert_eq!(updated(vec![auto_text("Sig", "Kind regards\nAda")], "AUTOTEXT Sig"), "Kind regards|Ada");
}

#[test]
fn only_autotext_gallery_entries_count() {
    let mut part = auto_text("Sig", "Quick part text");
    part.gallery = "docParts".into();
    assert_eq!(updated(vec![part], "AUTOTEXT Sig"), MISSING);
}

#[test]
fn autotext_finds_this_sessions_entries_too() {
    let mut s = Session::new(Document::from_text("Best wishes"));
    run(&mut s, "select.all", json!({}));
    run(&mut s, "insert.autoText", json!({"save": "Bye"}));
    run(&mut s, "select.all", json!({}));
    run(&mut s, "text.delete", json!({}));
    run(&mut s, "insert.field", json!({"instr": "AUTOTEXT Bye", "result": "old"}));
    run(&mut s, "references.updateFields", json!({}));
    assert_eq!(body(&s), "Best wishes");
}

#[test]
fn autotextlist_shows_its_text() {
    assert_eq!(updated(Vec::new(), r#"AUTOTEXTLIST "Click here" \s Heading1 \t "Pick one""#), "Click here");
    assert_eq!(updated(Vec::new(), "AUTOTEXTLIST Pick"), "Pick");
    assert_eq!(updated(Vec::new(), "AUTOTEXTLIST"), "");
}

#[test]
fn private_and_print_show_nothing() {
    assert_eq!(updated(Vec::new(), "PRIVATE some converter data"), "");
    assert_eq!(updated(Vec::new(), r#"PRINT \p page "newpath""#), "");
}

#[test]
fn the_field_code_is_kept() {
    let mut doc = Document::new();
    doc.glossary = sig();
    let mut s = Session::new(doc);
    run(&mut s, "insert.field", json!({"instr": "AUTOTEXT Sig", "result": "old"}));
    run(&mut s, "references.updateFields", json!({}));
    let p = s.doc.body.iter().find_map(|b| b.as_para()).expect("a paragraph");
    let codes: Vec<String> = p
        .objects
        .iter()
        .filter_map(|o| match o {
            wordcraft_doc::InlineObject::Field { instr, .. } => Some(instr.trim().to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(codes, ["AUTOTEXT Sig"]);
}
