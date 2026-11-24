//! Acceptance: Styles › Clear Formatting of N Instance(s) (`styles.clearInstances`) clears every
//! use of a style in one step: a paragraph style's paragraphs as Clear All Formatting does, a
//! character style's stretches as Reset Character Formatting does.

use super::run;
use crate::Session;
use serde_json::json;
use wordcraft_doc::{Document, Pos};

/// "zero one two three": paragraphs 1 and 3 in Heading 1; 1's text bold, 3 centred.
fn headings() -> Session {
    let mut s = Session::new(Document::from_text("zero\none\ntwo\nthree"));
    for path in [1, 3] {
        run(&mut s, "caret.set", json!({"pos": Pos::body(path, 0)}));
        run(&mut s, "para.style", json!({"style": "Heading1"}));
    }
    run(&mut s, "select.range", json!({"anchor": Pos::body(1, 0), "focus": Pos::body(1, 3)}));
    run(&mut s, "format.bold", json!({"value": true}));
    run(&mut s, "caret.set", json!({"pos": Pos::body(3, 0)}));
    run(&mut s, "para.align", json!({"value": "center"}));
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 1)}));
    s
}

fn style(s: &Session, path: usize) -> Option<String> {
    s.doc.para_at(&Pos::body(path, 0)).unwrap().props.style.clone()
}

fn is_normal(st: Option<String>) -> bool {
    st.is_none() || st.as_deref() == Some("Normal")
}

#[test]
fn a_paragraph_style_s_paragraphs_are_cleared_to_normal() {
    let mut s = headings();
    let r = run(&mut s, "styles.clearInstances", json!({"style": "Heading1"}));
    assert_eq!(r["count"], 2);
    for path in [1, 3] {
        assert!(is_normal(style(&s, path)), "paragraph {path} is Normal");
    }
    let p1 = s.doc.para_at(&Pos::body(1, 0)).unwrap();
    assert_ne!(p1.props_of_char(1).bold, Some(true), "direct bold is cleared");
    let p3 = s.doc.para_at(&Pos::body(3, 0)).unwrap();
    assert!(p3.props.align.is_none(), "direct alignment is cleared");
    // A style's name works as well as its id; nothing left to clear afterwards.
    assert!(s.run("styles.clearInstances", &json!({"style": "Heading 1"})).is_err());
}

#[test]
fn other_paragraphs_are_untouched() {
    let mut s = headings();
    run(&mut s, "caret.set", json!({"pos": Pos::body(2, 0)}));
    run(&mut s, "para.style", json!({"style": "Heading2"}));
    run(&mut s, "styles.clearInstances", json!({"style": "Heading1"}));
    assert_eq!(style(&s, 2).as_deref(), Some("Heading2"));
    assert!(is_normal(style(&s, 0)));
}

#[test]
fn a_character_style_loses_its_style_but_the_paragraph_keeps_its_own() {
    let mut s = Session::new(Document::from_text("alpha beta gamma"));
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 0)}));
    run(&mut s, "para.style", json!({"style": "Heading2"}));
    run(&mut s, "select.range", json!({"anchor": Pos::body(0, 6), "focus": Pos::body(0, 10)}));
    run(&mut s, "format.charStyle", json!({"style": "Strong"}));
    run(&mut s, "format.italic", json!({"value": true}));
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 0)}));
    let r = run(&mut s, "styles.clearInstances", json!({"style": "Strong"}));
    assert_eq!(r["count"], 1);
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    let c = p.props_of_char(7);
    assert_ne!(c.style.as_deref(), Some("Strong"), "the character style is gone");
    assert_ne!(c.italic, Some(true), "direct italic is gone");
    assert_eq!(p.props.style.as_deref(), Some("Heading2"), "the paragraph keeps its style");
}

#[test]
fn an_unused_or_unknown_style_is_refused() {
    let mut s = headings();
    let before = s.doc.clone();
    assert!(s.run("styles.clearInstances", &json!({"style": "Heading3"})).is_err());
    assert!(s.run("styles.clearInstances", &json!({"style": "No Such Style"})).is_err());
    assert!(s.doc.same_content(&before));
}

#[test]
fn one_undo_step() {
    let mut s = headings();
    let before = s.doc.clone();
    run(&mut s, "styles.clearInstances", json!({"style": "Heading1"}));
    assert!(!s.doc.same_content(&before));
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc.same_content(&before), "one undo step");
}

#[test]
fn the_command_is_registered() {
    assert!(crate::cmd::registry().get("styles.clearInstances").is_some());
}
