//! Acceptance: Styles › Select All n Instance(s) (`select.styleInstances`) selects every paragraph
//! in a paragraph style, or every stretch of text in a character style, as separate pieces; `count`
//! only reports how many; nothing in the document changes.

use super::run;
use crate::Session;
use serde_json::json;
use wordcraft_doc::{Document, Pos};

fn headings() -> Session {
    let mut s = Session::new(Document::from_text("one\ntwo\nthree\nfour"));
    for path in [1, 3] {
        run(&mut s, "caret.set", json!({"pos": Pos::body(path, 0)}));
        run(&mut s, "para.style", json!({"style": "Heading1"}));
    }
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 1)}));
    s
}

#[test]
fn a_paragraph_style_selects_each_of_its_paragraphs_whole() {
    let mut s = headings();
    let before = s.doc.clone();
    let r = run(&mut s, "select.styleInstances", json!({"style": "Heading1"}));
    assert_eq!(r["count"], 2);
    assert_eq!(
        r["ranges"],
        json!([
            {"anchor": Pos::body(1, 0), "focus": Pos::body(1, 3)},
            {"anchor": Pos::body(3, 0), "focus": Pos::body(3, 4)}
        ])
    );
    assert!(s.doc.same_content(&before), "selecting changes nothing");
    run(&mut s, "format.italic", json!({"value": true}));
    let italic = |s: &Session, path: usize| s.doc.para_at(&Pos::body(path, 0)).unwrap().props_of_char(1).italic == Some(true);
    assert!(italic(&s, 1) && italic(&s, 3), "every instance is formatted");
    assert!(!italic(&s, 0) && !italic(&s, 2), "other paragraphs stay plain");
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc.same_content(&before), "one undo step");
}

#[test]
fn count_only_leaves_the_selection_alone() {
    let mut s = headings();
    let sel = s.sel.clone();
    let r = run(&mut s, "select.styleInstances", json!({"style": "Heading 1", "count": true}));
    assert_eq!(r["count"], 2, "a style's name works as well as its id");
    assert_eq!(s.sel, sel);
}

#[test]
fn unstyled_paragraphs_are_normal() {
    let mut s = Session::new(Document::from_text("a\nb\nc\nd"));
    let r = run(&mut s, "select.styleInstances", json!({"style": "Normal", "count": true}));
    assert_eq!(r["count"], 4);
}

#[test]
fn a_character_style_selects_each_stretch_of_its_text() {
    let mut s = Session::new(Document::from_text("alpha beta gamma delta"));
    for (start, end) in [(6, 10), (17, 22)] {
        run(&mut s, "select.range", json!({"anchor": Pos::body(0, start), "focus": Pos::body(0, end)}));
        run(&mut s, "format.charStyle", json!({"style": "Strong"}));
    }
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 0)}));
    let r = run(&mut s, "select.styleInstances", json!({"style": "Strong"}));
    assert_eq!(r["count"], 2);
    assert_eq!(
        r["ranges"],
        json!([
            {"anchor": Pos::body(0, 6), "focus": Pos::body(0, 10)},
            {"anchor": Pos::body(0, 17), "focus": Pos::body(0, 22)}
        ])
    );
}

#[test]
fn an_unused_style_selects_nothing_and_an_unknown_one_is_an_error() {
    let mut s = headings();
    let sel = s.sel.clone();
    let r = run(&mut s, "select.styleInstances", json!({"style": "Title"}));
    assert_eq!(r["count"], 0);
    assert_eq!(r["ranges"], json!([]));
    assert_eq!(s.sel, sel, "selection unchanged when there is nothing to select");
    assert!(s.run("select.styleInstances", &json!({"style": "No Such Style"})).is_err());
}
