//! File › Options › Advanced › Cut, copy, and paste: what a plain Paste does within the same
//! document, between documents and from other programs (Keep Source Formatting, Merge Formatting,
//! Keep Text Only), as in Word. Paste Special and the explicit paste commands are not affected.

use serde_json::{Value, json};
use wordcraft_doc::{Document, Pos};

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id} {v}: {e}"))
}

/// "Alpha beta" with "Alpha" bold in Courier New, copied; the caret then at the end of the paragraph.
fn copied() -> Session {
    let mut s = Session::new(Document::from_text("Alpha beta"));
    s.view.proofing = false;
    run(&mut s, "select.range", json!({"anchor": Pos::body(0, 0), "focus": Pos::body(0, 5)}));
    run(&mut s, "format.bold", json!({}));
    run(&mut s, "format.set", json!({"props": {"font": "Courier New"}}));
    run(&mut s, "edit.copy", json!({}));
    run(&mut s, "caret.docEnd", json!({}));
    s
}

/// (bold, font) of the last character of the first paragraph: the pasted text's look.
fn last_char_look(s: &Session) -> (bool, Option<String>) {
    let p = s.doc.body.iter().find_map(|b| b.as_para()).unwrap();
    let r = p.runs.last().expect("runs");
    (r.props.bold == Some(true), r.props.font.clone())
}

fn set(s: &mut Session, key: &str, value: &str) {
    run(s, "file.options", json!({ key: value }));
}

const COURIER: Option<&str> = Some("Courier New");

#[test]
fn defaults_keep_source_formatting_everywhere() {
    let mut s = copied();
    let r = run(&mut s, "file.options", json!({"pane": "advanced", "author": "Ann"}));
    for k in ["pasteWithin", "pasteBetween", "pasteOther"] {
        assert_eq!(r[k], "keepSource", "{k} in {r}");
    }
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(s.doc.plain_text(wordcraft_doc::StoryRef::Body), "Alpha beta Alpha", "smart cut and paste adds the space, as in Word");
    let (bold, font) = last_char_look(&s);
    assert!(bold);
    assert_eq!(font.as_deref(), COURIER);
}

#[test]
fn within_the_same_document_follows_paste_within() {
    let mut s = copied();
    set(&mut s, "pasteWithin", "textOnly");
    set(&mut s, "pasteBetween", "keepSource");
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(last_char_look(&s), (false, None), "Keep Text Only drops bold and the font");

    let mut s = copied();
    set(&mut s, "pasteWithin", "merge");
    run(&mut s, "edit.paste", json!({}));
    let (bold, font) = last_char_look(&s);
    assert!(bold, "Merge Formatting keeps emphasis");
    assert_ne!(font.as_deref(), COURIER, "and takes the destination's font");
}

#[test]
fn between_documents_follows_paste_between() {
    let mut s = copied();
    set(&mut s, "pasteWithin", "keepSource");
    set(&mut s, "pasteBetween", "textOnly");
    s.add_document(Document::from_text("Target "));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(s.doc.plain_text(wordcraft_doc::StoryRef::Body), "Target Alpha");
    assert_eq!(last_char_look(&s), (false, None));
}

#[test]
fn from_other_programs_follows_paste_other() {
    let mut s = copied();
    set(&mut s, "pasteWithin", "keepSource");
    set(&mut s, "pasteOther", "textOnly");
    let html = r#"<p><b><span style="font-family:'Courier New'">Gamma</span></b></p>"#;
    run(&mut s, "edit.paste", json!({"text": "Gamma", "html": html}));
    assert!(s.doc.plain_text(wordcraft_doc::StoryRef::Body).ends_with("Gamma"));
    assert_eq!(last_char_look(&s), (false, None), "another program's bold and font are dropped");
}

#[test]
fn explicit_paste_commands_ignore_the_defaults() {
    let mut s = copied();
    set(&mut s, "pasteWithin", "textOnly");
    run(&mut s, "edit.pasteSpecial", json!({"as": "formatted"}));
    let (bold, font) = last_char_look(&s);
    assert!(bold, "Paste Special › Formatted Text keeps the formatting");
    assert_eq!(font.as_deref(), COURIER);
}

#[test]
fn an_unknown_value_is_refused_and_changes_nothing() {
    let mut s = copied();
    assert!(s.run("file.options", &json!({"pasteWithin": "pictureOnly"})).is_err());
    let r = run(&mut s, "file.options", json!({"author": "Ann"}));
    assert_eq!(r["pasteWithin"], "keepSource");
}
