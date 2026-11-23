//! Insert › Text › Object › Text from File › Insert ▾ › Insert as Link: the file's text goes in
//! as an INCLUDETEXT field (ECMA-376 §17.16.5.30), so F9 reads the file again later.
//
// Note for the implementer (remove when done): this file was written before the feature. If a
// helper name or type here doesn't match the engine, fix only that; never change what an
// assertion checks.

use std::path::PathBuf;

use serde_json::json;
use wordcraft_doc::{InlineObject, Pos, StoryRef};

use crate::{Selection, Session};

/// A fresh folder under the temp dir for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wc-tff-link-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A field code path as Word writes it: backslashes doubled.
fn code_path(p: &std::path::Path) -> String {
    p.display().to_string().replace('\\', "\\\\")
}

/// One paragraph "Here: " with the caret at its end.
fn session() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Here: "));
    s.sel = Selection::caret(Pos::body(0, "Here: ".len()));
    s
}

/// Every field of the body, as (code, result).
fn fields(s: &Session) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        for o in &s.doc.para(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { instr, result, .. } = o {
                out.push((instr.clone(), result.clone()));
            }
        }
    }
    out
}

fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

#[test]
fn insert_as_link_puts_in_an_includetext_field() {
    let dir = scratch("basic");
    let src = dir.join("note.txt");
    std::fs::write(&src, "Hello include").unwrap();
    let mut s = session();
    s.run("insert.textFromFile", &json!({"path": src.display().to_string(), "link": true})).expect("Insert as Link");
    let f = fields(&s);
    assert_eq!(f.len(), 1, "one field: {f:?}");
    assert_eq!(f[0].0.trim(), format!("INCLUDETEXT \"{}\" \\* MERGEFORMAT", code_path(&src)));
    assert_eq!(f[0].1.trim_end(), "Hello include", "the field shows the file's text at once");
    assert_eq!(s.doc.para_paths(StoryRef::Body).len(), 1, "the text is the field's result, not new paragraphs");
    assert!(s.sel.is_collapsed(), "a caret after the field");
    let field = s.doc.para(StoryRef::Body, &s.doc.para_paths(StoryRef::Body)[0]).unwrap().objects.iter().any(|o| {
        matches!(o, InlineObject::Field { locked: false, .. })
    });
    assert!(field, "the field is not locked");

    // The link is live: F9 reads the file again.
    std::fs::write(&src, "Changed text").unwrap();
    s.run("references.updateFields", &json!({"all": true})).expect("F9");
    assert_eq!(fields(&s)[0].1.trim_end(), "Changed text");
}

#[test]
fn insert_as_link_with_a_range_names_the_bookmark() {
    // A plain text file has no bookmarks: as without Link, the range is refused and nothing changes.
    let dir = scratch("range");
    let src = dir.join("note.txt");
    std::fs::write(&src, "Hello include").unwrap();
    let mut s = session();
    let e = s.run("insert.textFromFile", &json!({"path": src.display().to_string(), "range": "Part1", "link": true})).unwrap_err();
    assert!(e.to_string().contains("no bookmark named `Part1`"), "{e}");
    assert_eq!(body(&s), "Here: ");
    assert!(fields(&s).is_empty());
}

#[test]
fn insert_as_link_with_a_range_writes_it_after_the_path() {
    // Source: a document saved by WordCraft with "Keep" bookmarked.
    let dir = scratch("bm");
    let src = dir.join("source.docx");
    let mut doc = Session::new(wordcraft_doc::Document::from_text("Skip Keep Skip"));
    doc.sel = Selection { anchor: Pos::body(0, 5), focus: Pos::body(0, 9) };
    doc.run("insert.bookmark", &json!({"name": "Part1"})).unwrap();
    doc.run("file.saveAs", &json!({"path": src.display().to_string()})).expect("save the source");
    let mut s = session();
    s.run("insert.textFromFile", &json!({"path": src.display().to_string(), "range": "Part1", "link": true})).expect("Insert as Link");
    let f = fields(&s);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].0.trim(), format!("INCLUDETEXT \"{}\" Part1 \\* MERGEFORMAT", code_path(&src)));
    assert_eq!(f[0].1.trim_end(), "Keep");
}

#[test]
fn insert_as_link_errors_and_undo() {
    let dir = scratch("undo");
    let missing = dir.join("missing.txt");
    let mut s = session();
    assert!(s.run("insert.textFromFile", &json!({"path": missing.display().to_string(), "link": true})).is_err());
    assert_eq!(body(&s), "Here: ", "a file that can't be read changes nothing");
    assert!(fields(&s).is_empty());

    let src = dir.join("note.txt");
    std::fs::write(&src, "Hello include").unwrap();
    s.run("insert.textFromFile", &json!({"path": src.display().to_string(), "link": true})).unwrap();
    assert_eq!(fields(&s).len(), 1);
    s.run("edit.undo", &json!({})).unwrap();
    assert!(fields(&s).is_empty(), "one undo step removes the field");
    assert_eq!(body(&s).trim_end(), "Here:");
}

#[test]
fn without_link_the_text_goes_in_as_before() {
    let dir = scratch("plain");
    let src = dir.join("note.txt");
    std::fs::write(&src, "Hello include").unwrap();
    for params in [json!({"path": src.display().to_string()}), json!({"path": src.display().to_string(), "link": false})] {
        let mut s = session();
        s.run("insert.textFromFile", &params).unwrap();
        assert!(fields(&s).is_empty(), "{params}");
        assert!(body(&s).contains("Here: Hello include"), "{params}: {}", body(&s));
    }
}
