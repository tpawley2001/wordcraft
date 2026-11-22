//! Edit Citation: pages and the Suppress Author, Year and Title switches (`\p`, `\n`, `\y`,
//! `\t`) of a CITATION field.

use super::*;
use crate::Session;

fn smith() -> Source {
    serde_json::from_value(json!({"tag": "Smi06", "kind": "book", "author": "Smith, John", "title": "Rivers", "year": "2006"})).unwrap()
}

fn sup(author: bool, year: bool, title: bool) -> Suppress {
    Suppress { author, year, title }
}

#[test]
fn cite_suppress_table() {
    let src = smith();
    let rows = [
        ("APA", "", sup(false, false, false), "(Smith, 2006)"),
        ("APA", "5", sup(false, false, false), "(Smith, 2006, p. 5)"),
        ("APA", "", sup(true, false, false), "(Rivers, 2006)"),
        ("APA", "", sup(true, false, true), "(2006)"),
        ("APA", "5", sup(true, false, true), "(2006, p. 5)"),
        ("APA", "", sup(false, true, false), "(Smith)"),
        ("APA", "5", sup(false, true, false), "(Smith, p. 5)"),
        ("APA", "", sup(false, false, true), "(Smith, 2006)"),
        ("Chicago", "5", sup(false, true, false), "(Smith, 5)"),
        ("MLA", "5", sup(true, false, false), "(Rivers 5)"),
        ("MLA", "5", sup(true, false, true), "(5)"),
        ("IEEE", "", sup(true, true, true), "[1]"),
    ];
    for (style, pages, flags, want) in rows {
        assert_eq!(cite_with(&src, style, 1, pages, flags), want, "{style} {pages:?} {flags:?}");
    }
    // Everything suppressed: no name, no year, and never the tag.
    assert!(!cite_with(&src, "APA", 1, "", sup(true, true, true)).contains("Smi06"));
}

fn with_citation(pages: &str) -> Session {
    let mut s = Session::new(Document::new());
    s.run("references.sources", &json!({"add": smith()})).unwrap();
    s.run("references.citation", &json!({"tag": "Smi06", "pages": pages})).unwrap();
    s
}

fn field(s: &Session) -> (String, String) {
    let para = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    let InlineObject::Field { instr, result, .. } = &para.objects[0] else { panic!("citation field") };
    (instr.clone(), result.clone())
}

#[test]
fn edit_citation_rewrites_switches() {
    let mut s = with_citation("5");
    s.run("references.editCitation", &json!({"author": true, "title": true})).unwrap();
    assert_eq!(field(&s), (r#"CITATION Smi06 \p "5" \n \t"#.to_string(), "(2006, p. 5)".to_string()));
    s.run("references.editCitation", &json!({"pages": ""})).unwrap();
    assert_eq!(field(&s), (r"CITATION Smi06 \n \t".to_string(), "(2006)".to_string()));
    // Refreshing keeps the suppressed parts out.
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "(2006)");
    s.run("references.citationStyle", &json!({"style": "MLA"})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "()");
    s.run("references.citationStyle", &json!({"style": "APA"})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "(2006)");
}

#[test]
fn edit_citation_keeps_other_switches() {
    let mut s = with_citation("");
    let p = s.doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    if let Some(InlineObject::Field { instr, .. }) = p.objects.get_mut(0) {
        *instr = r"CITATION Smi06 \l 1033 \m Jon07 \p 3".into();
    }
    p.touch();
    s.run("references.editCitation", &json!({"year": true})).unwrap();
    assert_eq!(field(&s).0, r#"CITATION Smi06 \l 1033 \m Jon07 \p "3" \y"#);
}

#[test]
fn edit_citation_one_undo() {
    let mut s = with_citation("5");
    let before = field(&s);
    s.run("references.editCitation", &json!({"year": true, "pages": "7"})).unwrap();
    assert_ne!(field(&s), before);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(field(&s), before);
}

#[test]
fn edit_citation_needs_a_citation() {
    let mut s = Session::new(Document::from_text("Plain text"));
    s.run("caret.docStart", &json!({})).unwrap();
    assert!(matches!(s.run("references.editCitation", &json!({"year": true})), Err(CmdError::Params(_))));
    assert!(s.run("references.citationInfo", &json!({})).is_err());
}

#[test]
fn citation_info_reads_flags() {
    let mut s = with_citation("12");
    assert_eq!(
        s.run("references.citationInfo", &json!({})).unwrap(),
        json!({"tag": "Smi06", "pages": "12", "author": false, "year": false, "title": false})
    );
    s.run("references.editCitation", &json!({"year": true, "title": true})).unwrap();
    assert_eq!(
        s.run("references.citationInfo", &json!({})).unwrap(),
        json!({"tag": "Smi06", "pages": "12", "author": false, "year": true, "title": true})
    );
}

#[test]
fn suppress_switches_survive_docx_save_and_open() {
    let mut s = with_citation("");
    s.run("references.editCitation", &json!({"author": true, "year": true, "title": true})).unwrap();
    let instr = field(&s).0;
    assert!(instr.ends_with(r"\n \y \t"), "{instr}");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    let found = back.para(StoryRef::Body, &Path::top(0)).unwrap().objects.iter().any(|o| match o {
        InlineObject::Field { instr: i, .. } | InlineObject::FieldStart { instr: i, .. } => *i == instr,
        _ => false,
    });
    assert!(found, "the instruction comes back unchanged");
}
