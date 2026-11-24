//! Insert › Object › Text from File (Insert as Link): the desktop picker carries `link`, so the
//! picked file goes in as an INCLUDETEXT field, as Word's Insert as Link does.

use super::*;
use wordcraft_doc::{Document, InlineObject, Pos, StoryRef};

fn scratch_file(name: &str, text: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("wordcraft-tff-link-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("note.txt");
    std::fs::write(&src, text).unwrap();
    src
}

/// One paragraph "Here: " with the caret at its end.
fn app_with_caret() -> (WordApp, Shown) {
    let (mut a, shown) = async_app();
    a.session = Session::new(Document::from_text("Here: "));
    a.session.sel = wordcraft_engine::Selection::caret(Pos::body(0, "Here: ".len()));
    (a, shown)
}

/// Every field code in the body.
fn field_codes(a: &WordApp) -> Vec<String> {
    let mut out = Vec::new();
    for path in a.session.doc.para_paths(StoryRef::Body) {
        for o in &a.session.doc.para(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { instr, .. } = o {
                out.push(instr.trim().to_string());
            }
        }
    }
    out
}

/// What the engine does with the same path and parameters.
fn engine_result(a: &WordApp, params: Value) -> (String, usize) {
    let mut s = Session::new(a.session.doc.clone());
    s.sel = a.session.sel.clone();
    s.run("insert.textFromFile", &params).unwrap();
    let mut fields = 0;
    for path in s.doc.para_paths(StoryRef::Body) {
        fields += s.doc.para(StoryRef::Body, &path).unwrap().objects.iter().filter(|o| matches!(o, InlineObject::Field { .. })).count();
    }
    (s.doc.plain_text(StoryRef::Body), fields)
}

#[test]
fn insert_as_link_without_a_path_asks_for_a_file_and_inserts_an_includetext_field() {
    let src = scratch_file("pick", "Hello include");
    let (mut a, shown) = app_with_caret();
    let before = a.session.doc.clone();
    let (want_text, want_fields) = engine_result(&a, json!({"path": src.display().to_string(), "link": true}));
    assert_eq!(want_fields, 1, "the engine inserts one field");

    let r = a.run("insert.textFromFile", json!({"link": true})).expect("Insert as Link asks for a file");
    assert_eq!(r["pending"], "textFromFile");
    assert_eq!(shown.borrow().len(), 1, "one picker");
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "document".into() });
    assert_eq!(a.session.doc, before, "nothing changes while the picker is open");

    answer(&shown, Some(&src.to_string_lossy()));
    a.poll_file_dialog().unwrap().unwrap();
    let codes = field_codes(&a);
    assert_eq!(codes.len(), 1, "one INCLUDETEXT field: {codes:?}");
    assert!(codes[0].starts_with("INCLUDETEXT "), "{codes:?}");
    assert_eq!(body_text(&a), want_text, "same result as the engine's Insert as Link");

    a.run("edit.undo", json!({})).unwrap();
    assert_eq!(a.session.doc, before, "one undo step");
}

#[test]
fn link_false_inserts_the_text_as_before() {
    let src = scratch_file("plain", "Plain text");
    let (mut a, shown) = app_with_caret();
    let (want_text, want_fields) = engine_result(&a, json!({"path": src.display().to_string()}));
    assert_eq!(a.run("insert.textFromFile", json!({"link": false})).unwrap()["pending"], "textFromFile");
    answer(&shown, Some(&src.to_string_lossy()));
    a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(body_text(&a), want_text);
    assert_eq!(field_codes(&a).len(), want_fields);
    assert!(field_codes(&a).is_empty(), "a plain insert has no field");
}

#[test]
fn insert_as_link_cancelled_changes_nothing() {
    let (mut a, shown) = app_with_caret();
    let before = a.session.doc.clone();
    a.run("insert.textFromFile", json!({"link": true})).unwrap();
    answer(&shown, None);
    a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(a.session.doc, before);
    assert!(!a.session.can_undo());
}

#[test]
fn a_non_boolean_link_goes_to_the_engine_and_fails() {
    let (mut a, shown) = app_with_caret();
    assert!(a.run("insert.textFromFile", json!({"link": "yes"})).is_err());
    assert!(shown.borrow().is_empty(), "no picker for parameters the picker can't carry");
}

#[test]
fn ribbon_insert_as_link_asks_for_a_file() {
    let (mut a, shown) = app_with_caret();
    crate::widgets::run_from_ribbon(&mut a, "insert.textFromFile", json!({"link": true}));
    assert!(a.file_dialog_open());
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "document".into() });
}
