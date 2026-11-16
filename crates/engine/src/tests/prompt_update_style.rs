//! File › Options › Advanced › Prompt to update style (off by default, as in Word): with it on,
//! applying a paragraph style to paragraphs that already have it and carry direct formatting asks
//! whether to update the style or reapply it. `styles.reapplyPrompt` answers whether to ask;
//! `styles.modify` `autoUpdate` is Modify Style's Automatically update checkbox.

use serde_json::{Value, json};
use wordcraft_doc::styles::{Style, StyleKind};
use wordcraft_doc::{Document, Pos, StoryRef};

use crate::{Selection, Session};

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// One paragraph "Alpha beta gamma" in `style` (None = Normal), with a direct left indent of
/// 36 pt when `indent`; the prompt option set to `on`; caret at offset 3.
fn doc(style: Option<&str>, indent: bool, on: bool) -> Session {
    let mut s = Session::new(Document::new());
    run(&mut s, "text.insert", json!({"text": "Alpha beta gamma"}));
    let p = s.doc.para_mut(StoryRef::Body, &Pos::body(0, 0).path).unwrap();
    p.props.style = style.map(str::to_string);
    if indent {
        p.props.indent_left = Some(36.0);
    }
    if on {
        run(&mut s, "file.options", json!({"promptUpdateStyle": true}));
    }
    s.sel = Selection::caret(Pos::body(0, 3));
    s
}

fn prompt(s: &mut Session, style: &str) -> bool {
    let r = run(s, "styles.reapplyPrompt", json!({"style": style}));
    r["prompt"].as_bool().unwrap_or_else(|| panic!("no `prompt` in {r}"))
}

#[test]
fn off_by_default_and_set_by_file_options() {
    let mut s = Session::new(Document::new());
    assert!(!s.prefs.prompt_update_style);
    let r = run(&mut s, "file.options", json!({"promptUpdateStyle": true}));
    assert_eq!(r["promptUpdateStyle"], json!(true), "{r}");
    assert!(s.prefs.prompt_update_style);
}

#[test]
fn same_style_with_direct_formatting_prompts() {
    let mut s = doc(Some("Heading1"), true, true);
    let r = run(&mut s, "styles.reapplyPrompt", json!({"style": "Heading1"}));
    assert_eq!(r["prompt"], json!(true), "{r}");
    assert_eq!(r["style"], json!("Heading1"), "{r}");
    assert!(r["name"].as_str().is_some_and(|n| !n.is_empty()), "{r}");
    // Asking changes nothing.
    assert_eq!(s.doc.para_at(&Pos::body(0, 0)).unwrap().props.indent_left, Some(36.0));
    assert_eq!(s.doc.para_at(&Pos::body(0, 0)).unwrap().props.style.as_deref(), Some("Heading1"));
}

#[test]
fn option_off_never_prompts() {
    let mut s = doc(Some("Heading1"), true, false);
    assert!(!prompt(&mut s, "Heading1"));
}

#[test]
fn no_direct_formatting_no_prompt() {
    let mut s = doc(Some("Heading1"), false, true);
    assert!(!prompt(&mut s, "Heading1"));
}

#[test]
fn a_different_style_no_prompt() {
    let mut s = doc(None, true, true);
    assert!(!prompt(&mut s, "Heading1"));
    let mut s = doc(Some("Heading2"), true, true);
    assert!(!prompt(&mut s, "Heading1"));
}

#[test]
fn normal_never_prompts() {
    let mut s = doc(None, true, true);
    assert!(!prompt(&mut s, "Normal"));
    let mut s = doc(Some("Normal"), true, true);
    assert!(!prompt(&mut s, "Normal"));
}

#[test]
fn whole_paragraph_character_formatting_prompts_one_word_does_not() {
    let mut s = doc(Some("Heading1"), false, true);
    s.sel = Selection { anchor: Pos::body(0, 0), focus: Pos::body(0, 5) };
    run(&mut s, "format.bold", json!({}));
    s.sel = Selection::caret(Pos::body(0, 3));
    assert!(!prompt(&mut s, "Heading1"), "one bold word");
    s.sel = Selection { anchor: Pos::body(0, 0), focus: Pos::body(0, 16) };
    run(&mut s, "format.italic", json!({}));
    s.sel = Selection::caret(Pos::body(0, 3));
    assert!(prompt(&mut s, "Heading1"), "the whole paragraph italic");
}

#[test]
fn unknown_style_is_an_error() {
    let mut s = doc(Some("Heading1"), true, true);
    assert!(s.run("styles.reapplyPrompt", &json!({"style": "No Such Style 123"})).is_err());
}

#[test]
fn modify_auto_update_sets_the_flag_on_paragraph_styles_only() {
    let mut s = doc(Some("Heading1"), false, true);
    assert!(!s.doc.styles.get("Heading1").unwrap().auto_redefine);
    run(&mut s, "styles.modify", json!({"style": "Heading1", "autoUpdate": true}));
    assert!(s.doc.styles.get("Heading1").unwrap().auto_redefine);
    run(&mut s, "styles.modify", json!({"style": "Heading1", "autoUpdate": false}));
    assert!(!s.doc.styles.get("Heading1").unwrap().auto_redefine);
    std::sync::Arc::make_mut(&mut s.doc.styles).upsert(Style {
        id: "EmphX".into(),
        name: "EmphX".into(),
        kind: StyleKind::Character,
        ..Default::default()
    });
    assert!(s.run("styles.modify", &json!({"style": "EmphX", "autoUpdate": true})).is_err());
    assert!(!s.doc.styles.get("EmphX").unwrap().auto_redefine);
}
