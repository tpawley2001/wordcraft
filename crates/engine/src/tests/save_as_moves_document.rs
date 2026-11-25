//! Save As plain text or a web page makes that file the document, as in Word (#7772): the session's
//! path moves there, the document is saved, and the next Save writes that file. PDF stays a copy.

#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use wordcraft_doc::Document;

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A fresh, empty directory of this test's own.
fn dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("wordcraft-engine-saveas-moves-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn typed(text: &str) -> Session {
    let mut s = Session::new(Document::new());
    run(&mut s, "text.insert", json!({"text": text}));
    assert!(s.dirty);
    s
}

fn save_as(s: &mut Session, path: &Path) {
    assert_eq!(run(s, "file.saveAs", json!({"path": path.to_string_lossy()}))["saved"], true, "{}", path.display());
    assert!(path.exists(), "{} written", path.display());
}

#[test]
fn a_new_document_saved_as_plain_text_is_that_file() {
    let d = dir("txt");
    let a = d.join("a.txt");
    let mut s = typed("Hello");
    save_as(&mut s, &a);
    assert_eq!(s.path.as_deref(), Some(a.as_path()), "the window is a.txt now, not Document1");
    assert!(!s.dirty, "saved");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn web_pages_and_any_case_of_txt_are_that_file_too() {
    let d = dir("web");
    for name in ["b.htm", "b.html", "b.mht", "B.TXT"] {
        let p = d.join(name);
        let mut s = typed("Hello");
        save_as(&mut s, &p);
        assert_eq!(s.path.as_deref(), Some(p.as_path()), "{name}");
        assert!(!s.dirty, "{name}: saved");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn pdf_stays_a_copy() {
    let d = dir("pdf");
    let p = d.join("c.pdf");
    let mut s = typed("Hello");
    save_as(&mut s, &p);
    assert_eq!(s.path, None, "Save As PDF leaves the document where it was");
    assert!(s.dirty, "and still unsaved");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_saved_docx_saved_as_plain_text_moves_there() {
    let d = dir("docx");
    let docx = d.join("doc.docx");
    let mut s = typed("Hello");
    save_as(&mut s, &docx);
    run(&mut s, "text.insert", json!({"text": " more"}));
    let t = d.join("d.txt");
    save_as(&mut s, &t);
    assert_eq!(s.path.as_deref(), Some(t.as_path()));
    assert!(!s.dirty);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_next_save_writes_the_text_file_again() {
    let d = dir("next");
    let a = d.join("a.txt");
    let mut s = typed("Hello");
    save_as(&mut s, &a);
    run(&mut s, "text.insert", json!({"text": " Later"}));
    assert!(s.dirty);
    assert_eq!(run(&mut s, "file.save", json!({}))["saved"], true);
    assert_eq!(s.path.as_deref(), Some(a.as_path()));
    assert!(!s.dirty);
    assert!(std::fs::read_to_string(&a).unwrap().contains("Later"), "the plain save went to a.txt");
    let _ = std::fs::remove_dir_all(&d);
}
