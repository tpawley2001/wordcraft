//! Review › Compare › Show Source Documents: after Compare or Combine the session keeps the two
//! documents it compared, read-only, and the compared document can show them beside itself
//! (Hide Source Documents, Show Original, Show Revised, Show Both), as in Word.

use serde_json::{Value, json};
use wordcraft_doc::Document;
use wordcraft_engine::Session;

fn tmp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("wc-compare-sources-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn info(s: &mut Session) -> Value {
    s.run("review.sourceDocuments", &json!({})).unwrap()
}

#[test]
fn compare_keeps_both_sources_and_shows_both_by_default() {
    let mut s = Session::new(Document::from_text("The cat sat.\nKeep this."));
    s.run("review.compare", &json!({"text": "The dog sat.\nKeep this.\nAdded."})).unwrap();
    let i = info(&mut s);
    assert_eq!(i["available"], true, "{i}");
    assert_eq!(i["show"], "both", "{i}");
    // The sources are the documents as they were, not the compared result.
    assert_eq!(i["original"]["text"], "The cat sat.\nKeep this.", "{i}");
    assert_eq!(i["revised"]["text"], "The dog sat.\nKeep this.\nAdded.", "{i}");
    assert!(i["original"]["pages"].as_u64().unwrap() >= 1, "{i}");
    assert!(i["revised"]["pages"].as_u64().unwrap() >= 1, "{i}");
}

#[test]
fn the_four_choices_and_bad_input() {
    let mut s = Session::new(Document::from_text("One."));
    s.run("review.compare", &json!({"text": "Two."})).unwrap();
    for show in ["none", "original", "revised", "both"] {
        let r = s.run("review.showSourceDocuments", &json!({"show": show})).unwrap();
        assert_eq!(r["show"], show);
        assert_eq!(info(&mut s)["show"], show);
    }
    assert!(s.run("review.showSourceDocuments", &json!({"show": "left"})).is_err());
    assert!(s.run("review.showSourceDocuments", &json!({})).is_err());
}

#[test]
fn choosing_sources_changes_nothing_in_the_document() {
    let mut s = Session::new(Document::from_text("One."));
    s.run("review.compare", &json!({"text": "Two."})).unwrap();
    let text = s.doc.plain_text(wordcraft_doc::StoryRef::Body);
    let dirty = s.dirty;
    s.run("review.showSourceDocuments", &json!({"show": "original"})).unwrap();
    assert_eq!(s.doc.plain_text(wordcraft_doc::StoryRef::Body), text);
    assert_eq!(s.dirty, dirty, "a view choice does not make the document unsaved");
    // Not an editing step: Undo undoes the comparison's last edit, not the view choice.
    assert!(s.run("edit.undo", &json!({})).is_ok());
}

#[test]
fn a_document_that_is_not_a_comparison_has_no_sources() {
    let mut s = Session::new(Document::from_text("Plain."));
    let i = info(&mut s);
    assert_eq!(i["available"], false, "{i}");
    assert!(i.get("original").is_none_or(Value::is_null), "{i}");
    assert!(s.run("review.showSourceDocuments", &json!({"show": "both"})).is_err());
}

#[test]
fn the_choice_carries_to_the_next_comparison() {
    let mut s = Session::new(Document::from_text("A."));
    s.run("review.compare", &json!({"text": "B."})).unwrap();
    s.run("review.showSourceDocuments", &json!({"show": "revised"})).unwrap();
    s.run("review.compare", &json!({"text": "C."})).unwrap();
    let i = info(&mut s);
    assert_eq!(i["show"], "revised", "{i}");
    // The second comparison's sources replace the first's.
    assert_eq!(i["revised"]["text"], "C.", "{i}");
}

#[test]
fn combine_keeps_sources_too_and_names_come_from_the_files() {
    let dir = tmp("names");
    let orig = dir.join("Contract v1.docx");
    let rev = dir.join("Contract v2.docx");
    let mut a = Session::new(Document::from_text("Price is 10."));
    a.run("file.saveAs", &json!({"path": orig.to_str().unwrap()})).unwrap();
    let mut b = Session::new(Document::from_text("Price is 12."));
    b.run("file.saveAs", &json!({"path": rev.to_str().unwrap()})).unwrap();

    let mut s = Session::new(Document::from_text(""));
    s.run("review.combine", &json!({"original": orig.to_str().unwrap(), "path": rev.to_str().unwrap()})).unwrap();
    let i = info(&mut s);
    assert_eq!(i["available"], true, "{i}");
    assert_eq!(i["original"]["name"], "Contract v1.docx", "{i}");
    assert_eq!(i["revised"]["name"], "Contract v2.docx", "{i}");
    assert_eq!(i["original"]["text"], "Price is 10.", "{i}");
    assert_eq!(i["revised"]["text"], "Price is 12.", "{i}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn opening_another_document_drops_the_sources() {
    let dir = tmp("open");
    let other = dir.join("Other.docx");
    let mut o = Session::new(Document::from_text("Other."));
    o.run("file.saveAs", &json!({"path": other.to_str().unwrap()})).unwrap();

    let mut s = Session::new(Document::from_text("A."));
    s.run("review.compare", &json!({"text": "B."})).unwrap();
    s.run("file.open", &json!({"path": other.to_str().unwrap()})).unwrap();
    assert_eq!(info(&mut s)["available"], false);
    s.run("review.compare", &json!({"text": "C."})).unwrap();
    s.run("file.new", &json!({})).unwrap();
    assert_eq!(info(&mut s)["available"], false);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_source_page_renders() {
    let mut s = Session::new(Document::from_text("One."));
    s.run("review.compare", &json!({"text": "Two."})).unwrap();
    for which in ["original", "revised"] {
        let png = s.source_document_png(which, 0, 0.5).unwrap();
        assert_eq!(&png[1..4], b"PNG", "{which}");
    }
    assert!(s.source_document_png("original", 99, 0.5).is_err(), "no such page");
    assert!(s.source_document_png("other", 0, 0.5).is_err());
}
