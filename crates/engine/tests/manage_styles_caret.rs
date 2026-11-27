//! Home › Styles › Manage Styles opens with the style at the caret selected, as in Word
//! (storytold/wordcraft#7950). `styles.manage` names the style in the UI request it pushes.

use serde_json::{Value, json};
use wordcraft_doc::{Document, Path, Pos, StoryRef};
use wordcraft_engine::{Selection, Session};

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.run(id, &params).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// Two paragraphs; the first is Heading 1. The caret is placed in paragraph `caret`.
fn doc(caret: usize) -> Session {
    let mut s = Session::new(Document::from_text("Heading text\nBody text"));
    s.view.proofing = false;
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(0), off: 1 });
    run(&mut s, "styles.apply", json!({"style": "Heading1"}));
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(caret), off: 1 });
    s.ui_requests.clear();
    s
}

fn opened_style(s: &mut Session, params: Value) -> Option<String> {
    run(s, "styles.manage", params);
    let req = s.ui_requests.last().expect("styles.manage asks the front end to open the dialog");
    assert_eq!(req["open"], "manageStyles");
    req.get("style").and_then(Value::as_str).map(str::to_string)
}

#[test]
fn opens_on_the_caret_paragraph_style() {
    assert_eq!(opened_style(&mut doc(0), json!({})).as_deref(), Some("Heading1"));
    assert_eq!(opened_style(&mut doc(1), json!({})).as_deref(), Some("Normal"));
}

#[test]
fn an_explicit_style_wins_by_id_or_name() {
    assert_eq!(opened_style(&mut doc(0), json!({"style": "Heading3"})).as_deref(), Some("Heading3"));
    assert_eq!(opened_style(&mut doc(0), json!({"style": "Heading 2"})).as_deref(), Some("Heading2"));
}

#[test]
fn an_unknown_style_falls_back_to_the_caret() {
    assert_eq!(opened_style(&mut doc(0), json!({"style": "NoSuchStyle"})).as_deref(), Some("Heading1"));
}
