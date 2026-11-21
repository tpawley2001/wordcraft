//! RD (ECMA-376 §17.16.5.50): Update Table reads the documents RD fields name and adds their
//! headings (TOC) and XE entries (INDEX) with the page numbers they have in their own layout.
//! Word's relative-path switch is `\f` ([MS-OI29500] 2.1.494).
#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::Session;
use wordcraft_doc::Document;

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("wordcraft-rd-field-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A document with "Intro" on page 1 and the Heading 1 `heading` on page 2, saved at `path`.
fn save_chapter(path: &Path, heading: &str) {
    let mut s = Session::new(Document::from_text("Intro"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.pageBreak", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": heading})).unwrap();
    s.run("select.text", &json!({"text": heading})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.run("references.markEntry", &json!({"entry": "Alpha"})).unwrap();
    s.run("file.save", &json!({"path": path.to_string_lossy()})).unwrap();
}

/// "Main heading" (Heading 1, marked as index entry "Zeta"), then a paragraph holding the RD
/// field `rd`; saved as main.docx in `dir`; the caret at the end.
fn main_doc(dir: &Path, rd: &str) -> Session {
    let mut s = Session::new(Document::from_text("Main heading\nBody"));
    s.run("select.text", &json!({"text": "Main heading"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.run("references.markEntry", &json!({"entry": "Zeta"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": rd})).unwrap();
    s.run("file.save", &json!({"path": dir.join("main.docx").to_string_lossy()})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s
}

fn styled(s: &Session, style: &str) -> Vec<String> {
    s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some(style)).map(|p| p.plain_text()).collect()
}

fn toc(s: &mut Session) -> Vec<String> {
    s.run("references.toc", &json!({})).unwrap();
    styled(s, "TOC1")
}

#[test]
fn toc_includes_a_relative_rd_documents_headings_with_its_page_numbers() {
    let dir = scratch("rel");
    save_chapter(&dir.join("b.docx"), "Chapter two");
    let mut s = main_doc(&dir, r#"RD "b.docx" \f"#);
    let entries = toc(&mut s);
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert!(entries[0].starts_with("Main heading\t") && entries[0].ends_with('1'), "{entries:?}");
    // Page 2 of b.docx, though the main document has one page.
    assert_eq!(entries[1], "Chapter two\t2", "{entries:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn toc_reads_an_absolute_rd_path_without_switch() {
    let dir = scratch("abs");
    let b = dir.join("b.docx");
    save_chapter(&b, "Chapter two");
    let rd = format!("RD \"{}\"", b.to_string_lossy().replace('\\', "\\\\"));
    let mut s = main_doc(&dir, &rd);
    let entries = toc(&mut s);
    assert_eq!(entries.get(1).map(String::as_str), Some("Chapter two\t2"), "{entries:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_rd_file_is_skipped() {
    let dir = scratch("missing");
    let mut s = main_doc(&dir, r#"RD "nowhere.docx" \f"#);
    let entries = toc(&mut s);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries[0].starts_with("Main heading\t"), "{entries:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn update_table_reads_the_rd_file_again() {
    let dir = scratch("again");
    let b = dir.join("b.docx");
    save_chapter(&b, "Chapter two");
    let mut s = main_doc(&dir, r#"RD "b.docx" \f"#);
    toc(&mut s);
    save_chapter(&b, "Renamed chapter");
    s.run("references.updateToc", &json!({})).unwrap();
    let entries = styled(&s, "TOC1");
    assert_eq!(entries.get(1).map(String::as_str), Some("Renamed chapter\t2"), "{entries:?}");
    assert!(!entries.iter().any(|e| e.starts_with("Chapter two")), "{entries:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn index_merges_the_rd_documents_entries_in_order() {
    let dir = scratch("index");
    save_chapter(&dir.join("b.docx"), "Chapter two");
    let mut s = main_doc(&dir, r#"RD "b.docx" \f"#);
    s.run("references.index", &json!({"columns": 1})).unwrap();
    let text = s.doc.plain_text(wordcraft_doc::StoryRef::Body);
    let alpha = text.find("Alpha").unwrap_or_else(|| panic!("no Alpha entry: {text}"));
    let zeta = text.find("Zeta").unwrap_or_else(|| panic!("no Zeta entry: {text}"));
    assert!(alpha < zeta, "sorted together: {text}");
    // Alpha is on page 2 of b.docx.
    let line = text[alpha..].lines().next().unwrap_or_default();
    assert!(line.ends_with('2'), "{line:?} in {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_rd_field_shows_no_text() {
    let dir = scratch("text");
    save_chapter(&dir.join("b.docx"), "Chapter two");
    let mut s = main_doc(&dir, r#"RD "b.docx" \f"#);
    s.run("references.updateFields", &json!({})).unwrap();
    let text = s.doc.plain_text(wordcraft_doc::StoryRef::Body);
    assert!(!text.contains("b.docx") && !text.contains("Error"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
