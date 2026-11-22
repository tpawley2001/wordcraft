//! References › Add Text: Level n gives the paragraph Word's built-in Heading n style (its own
//! outline level goes), Do Not Show in Table of Contents keeps the style and makes the paragraph
//! body text (`w:outlineLvl` 9, ECMA-376 Part 1 §17.3.1.20); `toc_level` reads the level the menu checks.

use serde_json::{Value, json};

use crate::Session;
use crate::cmd::references::toc_level;

fn run(s: &mut Session, id: &str, v: Value) {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"));
}

/// The caret paragraph's own properties.
fn own(s: &Session) -> wordcraft_doc::props::ParaProps {
    s.doc.para_at(&s.sel.focus).expect("caret paragraph").props.clone()
}

fn s(text: &str) -> Session {
    Session::new(wordcraft_doc::Document::from_text(text))
}

#[test]
fn level_two_applies_heading_2_and_drops_the_own_outline_level() {
    let mut s = s("Intro");
    run(&mut s, "references.addText", json!({"level": 2}));
    let p = own(&s);
    assert_eq!(p.style.as_deref(), Some("Heading2"));
    assert_eq!(p.outline_level, None);
    assert!(s.doc.styles.get("Heading2").is_some(), "the built-in style is added to the document");
    assert_eq!(toc_level(&s), 2);
}

#[test]
fn level_one_on_every_selected_paragraph() {
    let mut s = s("one\ntwo");
    run(&mut s, "select.all", json!({}));
    run(&mut s, "references.addText", json!({"level": 1}));
    for at in ["caret.docStart", "caret.docEnd"] {
        run(&mut s, at, json!({}));
        assert_eq!(own(&s).style.as_deref(), Some("Heading1"), "at {at}");
        assert_eq!(toc_level(&s), 1, "at {at}");
    }
}

#[test]
fn do_not_show_keeps_the_heading_style_and_makes_body_text() {
    let mut s = s("Title");
    run(&mut s, "styles.apply", json!({"style": "Heading 1"}));
    assert_eq!(toc_level(&s), 1);
    run(&mut s, "references.addText", json!({"level": 0}));
    let p = own(&s);
    assert_eq!(p.style.as_deref(), Some("Heading1"));
    assert_eq!(p.outline_level, Some(9));
    assert_eq!(toc_level(&s), 0);
}

#[test]
fn level_after_do_not_show_brings_the_heading_back() {
    let mut s = s("Title");
    run(&mut s, "styles.apply", json!({"style": "Heading 1"}));
    run(&mut s, "references.addText", json!({"level": 0}));
    run(&mut s, "references.addText", json!({"level": 3}));
    let p = own(&s);
    assert_eq!(p.style.as_deref(), Some("Heading3"));
    assert_eq!(p.outline_level, None);
    assert_eq!(toc_level(&s), 3);
}

#[test]
fn body_text_and_heading_4_levels() {
    let mut s = s("Body");
    assert_eq!(toc_level(&s), 0);
    run(&mut s, "styles.apply", json!({"style": "Heading 4"}));
    assert_eq!(toc_level(&s), 4);
}

#[test]
fn add_text_is_one_undo_step() {
    let mut s = s("Body");
    run(&mut s, "references.addText", json!({"level": 2}));
    run(&mut s, "edit.undo", json!({}));
    let p = own(&s);
    assert_ne!(p.style.as_deref(), Some("Heading2"));
    assert_eq!(p.outline_level, None);
    assert_eq!(toc_level(&s), 0);
}
