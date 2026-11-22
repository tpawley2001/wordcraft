//! Home › Paragraph › Asian Layout: Fit Text, Two Lines in One and Horizontal in Vertical set the
//! run properties Word writes (`w:fitText`, `w:eastAsianLayout`).

use super::run;
use crate::Session;
use serde_json::json;
use wordcraft_doc::props::{CharProps, CombineBrackets};
use wordcraft_doc::{Document, Pos};

/// "alpha beta gamma" with "beta" (6..10) selected.
fn beta() -> Session {
    let mut s = Session::new(Document::from_text("alpha beta gamma"));
    run(&mut s, "select.range", json!({"anchor": Pos::body(0, 6), "focus": Pos::body(0, 10)}));
    s
}

fn props(s: &Session, off: usize) -> CharProps {
    s.doc.para_at(&Pos::body(0, 0)).unwrap().props_of_char(off).clone()
}

#[test]
fn fit_text_sets_width_and_a_new_region_id_on_the_selection_only() {
    let mut s = beta();
    run(&mut s, "format.fitText", json!({"width": 60.0}));
    let f = props(&s, 7).fit_text.expect("beta has fit text");
    assert!((f.width - 60.0).abs() < 0.01);
    assert_eq!(f.id, Some(1), "first region in the document");
    assert!(props(&s, 2).fit_text.is_none(), "alpha untouched");
    assert!(props(&s, 12).fit_text.is_none(), "gamma untouched");
    // A second region gets the next id.
    run(&mut s, "select.range", json!({"anchor": Pos::body(0, 11), "focus": Pos::body(0, 16)}));
    run(&mut s, "format.fitText", json!({"width": 40.0}));
    assert_eq!(props(&s, 12).fit_text.unwrap().id, Some(2));
    assert_eq!(props(&s, 7).fit_text.unwrap().id, Some(1));
}

#[test]
fn fit_text_query_remove_and_undo() {
    let mut s = beta();
    let before = s.doc.clone();
    run(&mut s, "format.fitText", json!({"width": 72.0}));
    let q = run(&mut s, "format.asianLayout", json!({}));
    assert!((q["fitText"]["width"].as_f64().unwrap() - 72.0).abs() < 0.01);
    assert!(q["twoLinesInOne"].is_null() && q["horizontalInVertical"].is_null());
    run(&mut s, "format.fitText", json!({"remove": true}));
    assert!(props(&s, 7).fit_text.is_none());
    assert!(run(&mut s, "format.asianLayout", json!({}))["fitText"].is_null());
    run(&mut s, "edit.undo", json!({}));
    assert!(props(&s, 7).fit_text.is_some(), "undo brings the fit text back");
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc.same_content(&before), "one undo step per command");
}

#[test]
fn fit_text_rejects_bad_widths_and_a_collapsed_caret() {
    let mut s = beta();
    for bad in [json!({}), json!({"width": 0.0}), json!({"width": -5.0}), json!({"width": 1585.0}), json!({"width": "wide"})] {
        assert!(s.run("format.fitText", &bad).is_err(), "{bad} must be refused");
        assert!(props(&s, 7).fit_text.is_none(), "{bad} changed nothing");
    }
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 7)}));
    assert!(s.run("format.fitText", &json!({"width": 50.0})).is_err(), "a caret has no text to fit");
}

#[test]
fn two_lines_in_one_with_and_without_brackets() {
    let cases: [(&str, Option<CombineBrackets>); 5] = [
        ("none", None),
        ("round", Some(CombineBrackets::Round)),
        ("square", Some(CombineBrackets::Square)),
        ("angle", Some(CombineBrackets::Angle)),
        ("curly", Some(CombineBrackets::Curly)),
    ];
    for (name, want) in cases {
        let mut s = beta();
        run(&mut s, "format.twoLinesInOne", json!({"on": true, "brackets": name}));
        let l = props(&s, 7).east_asian_layout.expect("two lines in one set");
        assert_eq!(l.combine, Some(true), "{name}");
        assert_eq!(l.combine_brackets, want, "{name}");
        assert!(l.id.is_some(), "{name}: a region id");
        assert_eq!(run(&mut s, "format.asianLayout", json!({}))["twoLinesInOne"]["brackets"], name);
        assert!(props(&s, 2).east_asian_layout.is_none(), "alpha untouched");
        run(&mut s, "format.twoLinesInOne", json!({"on": false}));
        assert!(props(&s, 7).east_asian_layout.is_none(), "{name}: nothing left once removed");
    }
    let mut s = beta();
    assert!(s.run("format.twoLinesInOne", &json!({"on": true, "brackets": "pointy"})).is_err());
    assert!(s.run("format.twoLinesInOne", &json!({})).is_err(), "`on` is required");
}

#[test]
fn horizontal_in_vertical_fit_in_line_and_exclusive_with_two_lines() {
    let mut s = beta();
    run(&mut s, "format.horizontalInVertical", json!({"on": true}));
    let l = props(&s, 7).east_asian_layout.unwrap();
    assert_eq!((l.vert, l.vert_compress), (Some(true), Some(true)), "fit in line is the default");
    assert_eq!(run(&mut s, "format.asianLayout", json!({}))["horizontalInVertical"]["fitInLine"], true);
    run(&mut s, "format.horizontalInVertical", json!({"on": true, "fitInLine": false}));
    assert_eq!(props(&s, 7).east_asian_layout.unwrap().vert_compress, Some(false));
    // Two lines in one replaces horizontal in vertical, and back.
    run(&mut s, "format.twoLinesInOne", json!({"on": true}));
    let l = props(&s, 7).east_asian_layout.unwrap();
    assert_eq!((l.combine, l.vert), (Some(true), None));
    run(&mut s, "format.horizontalInVertical", json!({"on": true}));
    let l = props(&s, 7).east_asian_layout.unwrap();
    assert_eq!((l.combine, l.combine_brackets, l.vert), (None, None, Some(true)));
    run(&mut s, "format.horizontalInVertical", json!({"on": false}));
    assert!(props(&s, 7).east_asian_layout.is_none());
}
