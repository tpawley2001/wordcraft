//! A page image written by Save As (`file.save` with a `.png` path) shows header and footer
//! FILENAME fields with the document's file name, as a PDF does; the document keeps its stored
//! results.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use wordcraft_doc::{Block, CharProps, Document, InlineObject, Paragraph, PartKind};

use crate::Session;

const NAME: &str = "quarterly-report.docx";

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("wordcraft-save-png-fields-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A session on `<dir>/quarterly-report.docx` whose default footer holds `FILENAME`, stored as
/// `result`.
fn session(result: &str) -> Session {
    let mut doc = Document::from_text("Body text");
    let mut p = Paragraph::new();
    let f = InlineObject::Field { instr: "FILENAME".into(), result: result.into(), locked: false, dirty: false, code: false, form: String::new(), code_paras: None };
    p.insert_object(0, f, &CharProps::default()).unwrap();
    let id = doc.add_part(PartKind::Footer, vec![Arc::new(Block::Para(p))]);
    doc.last_section.footers.default = Some(id);
    let mut s = Session::new(doc);
    s.path = Some(dir().join(NAME));
    s
}

fn saved_png(s: &mut Session, name: &str) -> Vec<u8> {
    let out = dir().join(name);
    s.run("file.save", &json!({"path": out.to_string_lossy()})).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    bytes
}

#[test]
fn save_as_png_shows_the_file_name_in_the_footer() {
    let stale_text = "J:\\Old Share\\Questionnaire\\P3 Questions by Topic.wpd";
    let mut stale = session(stale_text);
    let mut fresh = session(NAME);
    let shown = saved_png(&mut stale, "stale.png");
    assert!(shown == saved_png(&mut fresh, "fresh.png"), "file.save to .png prints the stale stored FILENAME result");
    // Without a session (a library caller) the stored result shows.
    let stored = crate::io_ext::render_png(&stale.doc, 0, 2.0, &Default::default()).unwrap();
    assert!(stored != shown, "the page image without a session should keep the stored result");
    // The document keeps its stored result, and Save As PNG doesn't rename it.
    assert!(serde_json::to_string(&stale.doc).unwrap().contains("Old Share"), "the stored result changed");
    assert_eq!(stale.path.as_deref(), Some(dir().join(NAME).as_path()));
}
