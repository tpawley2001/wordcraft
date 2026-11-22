//! Layout › Position gallery: which of Word's items (In Line with Text, or one of the nine
//! With Text Wrapping places) the selected object matches, so the menu can check it.
use super::*;

const PRESETS: [&str; 9] =
    ["topLeft", "topCenter", "topRight", "middleLeft", "middleCenter", "middleRight", "bottomLeft", "bottomCenter", "bottomRight"];

fn rectangle() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("document.setText", &json!({"text": "one\ntwo"})).unwrap();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    s.run("insert.shape", &json!({"kind": "rectangle", "width": 100, "height": 50})).unwrap();
    s.run("arrange.wrap", &json!({"wrap": "inline"})).unwrap();
    s
}

#[test]
fn an_inline_object_is_in_line_with_text() {
    assert_eq!(position_preset(&rectangle()), Some("inline"));
}

#[test]
fn each_place_is_recognised_after_it_is_applied() {
    for preset in PRESETS {
        let mut s = rectangle();
        s.run("arrange.position", &json!({"preset": preset})).unwrap();
        assert_eq!(position_preset(&s), Some(preset), "{preset}");
        let (_, o) = selected(&s).unwrap();
        assert_eq!(o.frame().unwrap().2.wrap, Wrap::Square, "{preset}");
    }
}

#[test]
fn one_place_then_another() {
    let mut s = rectangle();
    s.run("arrange.position", &json!({"preset": "topLeft"})).unwrap();
    s.run("arrange.position", &json!({"preset": "bottomRight"})).unwrap();
    assert_eq!(position_preset(&s), Some("bottomRight"));
}

#[test]
fn a_moved_object_matches_no_place() {
    let mut s = rectangle();
    s.run("arrange.position", &json!({"preset": "topLeft"})).unwrap();
    s.run("arrange.bounds", &json!({"page": 0, "x": 137, "y": 241})).unwrap();
    assert_eq!(position_preset(&s), None);
}

#[test]
fn another_wrapping_matches_no_place() {
    let mut s = rectangle();
    s.run("arrange.position", &json!({"preset": "middleCenter"})).unwrap();
    s.run("arrange.wrap", &json!({"wrap": "tight"})).unwrap();
    assert_eq!(position_preset(&s), None);
}

#[test]
fn nothing_selected_matches_nothing() {
    let mut s = rectangle();
    s.run("select.collapse", &json!({"end": true})).unwrap();
    assert_eq!(position_preset(&s), None);
}
