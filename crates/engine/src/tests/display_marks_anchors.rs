//! File › Options › Display › "Always show these formatting marks": Word's list has Optional
//! hyphens and Object anchors between Hidden text and Show all formatting marks. Show/Hide ¶ shows
//! them too, and options saved before they existed read as off.

use serde_json::{Value, json};
use wordcraft_layout::display::FormattingMarks;

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

#[test]
fn optional_hyphens_mark_is_an_option() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    let out = run(&mut s, "file.options", json!({"marks": {"optionalHyphens": true}}));
    assert_eq!(out["marks"]["optionalHyphens"], json!(true), "{out}");
    assert_eq!(out["marks"]["objectAnchors"], json!(false), "{out}");
    assert_eq!(out["marks"]["tabs"], json!(false), "{out}");
    let out = run(&mut s, "file.options", json!({"marks": {"optionalHyphens": false}}));
    assert_eq!(out["marks"]["optionalHyphens"], json!(false), "{out}");
}

#[test]
fn object_anchors_mark_is_an_option() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    let out = run(&mut s, "file.options", json!({"marks": {"objectAnchors": true}}));
    assert_eq!(out["marks"]["objectAnchors"], json!(true), "{out}");
    assert_eq!(out["marks"]["optionalHyphens"], json!(false), "{out}");
    assert!(s.run("file.options", &json!({"marks": {"objectAnchors": 1}})).is_err(), "not a bool");
}

#[test]
fn show_hide_shows_both_new_marks() {
    let all = serde_json::to_value(FormattingMarks::ALL).expect("serializes");
    assert_eq!(all["optionalHyphens"], json!(true), "{all}");
    assert_eq!(all["objectAnchors"], json!(true), "{all}");
    for key in ["optionalHyphens", "objectAnchors"] {
        let one: FormattingMarks = serde_json::from_value(json!({ key: true })).expect("reads");
        assert!(one.any(), "{key} alone counts as a shown mark");
    }
}

#[test]
fn options_saved_before_read_the_new_marks_as_off() {
    let old: FormattingMarks = serde_json::from_value(json!({"tabs": true, "spaces": false, "paragraphs": true, "hidden": false})).expect("reads");
    let v = serde_json::to_value(old).expect("serializes");
    assert_eq!(v["optionalHyphens"], json!(false), "{v}");
    assert_eq!(v["objectAnchors"], json!(false), "{v}");
    assert_eq!(v["tabs"], json!(true), "{v}");
}
