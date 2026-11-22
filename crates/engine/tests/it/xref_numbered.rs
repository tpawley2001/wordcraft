//! Cross-reference to numbered items and heading numbers (`insert.crossReference` `show`:
//! `number` = `\r`, `numberNoContext` = `\n`, `numberFullContext` = `\w`) and Include above/below
//! (`aboveBelow: true` = `\p`), as Word's Cross-reference dialog inserts them. Switches: ECMA-376
//! Part 1 §17.16.5.51 (REF), §17.16.5.44 (PAGEREF).

use serde_json::json;
use wordcraft_doc::{InlineObject, StoryRef};
use wordcraft_engine::Session;

/// Headings numbered 1, 2 and 2.1 (`Scope`, `Terms`, `Detail`), then a body paragraph `See `
/// with the caret at its end.
fn doc() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Scope\nTerms\nDetail\nSee "));
    for (text, style) in [("Scope", "Heading 1"), ("Terms", "Heading 1"), ("Detail", "Heading 2")] {
        s.run("select.text", &json!({"text": text})).unwrap();
        s.run("styles.apply", &json!({"style": style})).unwrap();
    }
    s.run("select.text", &json!({"text": "Scope"})).unwrap();
    s.run("list.multilevelPreset", &json!({"preset": "headings"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s
}

/// Every body field, as (code, result), in document order.
fn fields(s: &Session) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        let Some(p) = s.doc.para(StoryRef::Body, &path) else { continue };
        for o in &p.objects {
            if let InlineObject::Field { instr, result, .. } = o {
                out.push((instr.trim().to_string(), result.clone()));
            }
        }
    }
    out
}

fn ref_name(s: &Session) -> String {
    let marks = s.doc.bookmarks();
    assert_eq!(marks.len(), 1, "{marks:?}");
    let name = marks[0].0.clone();
    assert!(name.starts_with("_Ref"), "{name}");
    name
}

#[test]
fn numbered_items_are_listed_with_their_labels() {
    let mut s = doc();
    let listed = s.run("insert.crossReference", &json!({"to": "numbered"})).unwrap();
    assert_eq!(listed, json!(["1 Scope", "2 Terms", "2.1 Detail"]));
}

#[test]
fn numbered_item_paragraph_number_full_context() {
    let mut s = doc();
    s.run("insert.crossReference", &json!({"to": "numbered", "target": "2.1 Detail", "show": "numberFullContext"})).unwrap();
    let name = ref_name(&s);
    assert_eq!(fields(&s), vec![(format!("REF {name} \\w \\h"), "2.1".to_string())]);
}

#[test]
fn heading_number_switches() {
    let mut s = doc();
    for show in ["number", "numberNoContext", "numberFullContext"] {
        s.run("insert.crossReference", &json!({"to": "heading", "target": "Detail", "show": show})).unwrap();
    }
    let name = ref_name(&s);
    let instrs: Vec<String> = fields(&s).into_iter().map(|f| f.0).collect();
    assert_eq!(instrs, vec![format!("REF {name} \\r \\h"), format!("REF {name} \\n \\h"), format!("REF {name} \\w \\h")]);
    // Full context from outside the list is the whole number.
    assert_eq!(fields(&s)[2].1, "2.1");
}

#[test]
fn heading_number_without_hyperlink() {
    let mut s = doc();
    s.run("insert.crossReference", &json!({"to": "heading", "target": "Terms", "show": "numberFullContext", "hyperlink": false})).unwrap();
    let name = ref_name(&s);
    assert_eq!(fields(&s), vec![(format!("REF {name} \\w"), "2".to_string())]);
}

#[test]
fn include_above_below_adds_p_before_h() {
    let mut s = doc();
    s.run("insert.crossReference", &json!({"to": "heading", "target": "Detail", "show": "numberFullContext", "aboveBelow": true})).unwrap();
    let name = ref_name(&s);
    // The target is before the reference: "above".
    assert_eq!(fields(&s), vec![(format!("REF {name} \\w \\p \\h"), "2.1 above".to_string())]);
    s.run("insert.crossReference", &json!({"to": "heading", "target": "Detail", "show": "page", "aboveBelow": true})).unwrap();
    assert_eq!(fields(&s)[1].0, format!("PAGEREF {name} \\p \\h"));
}

#[test]
fn include_above_below_is_ignored_for_text() {
    let mut s = doc();
    s.run("insert.crossReference", &json!({"to": "heading", "target": "Detail", "aboveBelow": true})).unwrap();
    let name = ref_name(&s);
    assert_eq!(fields(&s), vec![(format!("REF {name} \\h"), "Detail".to_string())]);
}

#[test]
fn caption_number_is_unchanged_and_bad_show_is_refused() {
    let mut s = doc();
    let err = s.run("insert.crossReference", &json!({"to": "numbered", "target": "2 Terms", "show": "formattedNumber"}));
    assert!(err.is_err());
    let err = s.run("insert.crossReference", &json!({"to": "heading", "target": "Terms", "show": "bogus"}));
    assert!(err.is_err());
    assert!(fields(&s).is_empty());
}
