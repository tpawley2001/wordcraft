//! FILLIN (ECMA-376 Part 1 §17.16.5.20) and ASK (§17.16.5.4) on Update Field: each takes the
//! user's answer (`answers`, in document order), the `\d` default without one, and Cancel (`null`)
//! leaves things as they were. ASK assigns its bookmark name the way SET does.

use serde_json::{Value, json};
use wordcraft_doc::{Document, InlineObject, StoryRef};

use crate::Session;

const REF_ERROR: &str = "Error! Reference source not found.";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e:?}"))
}

/// A one-paragraph document holding `codes` (each stored as `stale`), updated with `params`.
/// Returns the field results in order and the command's result.
fn update(codes: &[&str], params: Value) -> (Vec<String>, Value) {
    let mut s = Session::new(Document::from_text("Fields: "));
    run(&mut s, "caret.docEnd", json!({}));
    for instr in codes {
        run(&mut s, "insert.field", json!({"instr": instr, "result": "stale"}));
    }
    let out = run(&mut s, "references.updateFields", params);
    let mut got = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        for o in &s.doc.para(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { result, .. } = o {
                got.push(result.clone());
            }
        }
    }
    (got, out)
}

fn results(codes: &[&str], params: Value) -> Vec<String> {
    update(codes, params).0
}

#[test]
fn fillin_shows_the_answer() {
    assert_eq!(results(&[r#"FILLIN "Your name?""#], json!({"answers": ["Ada"]})), ["Ada"]);
}

#[test]
fn fillin_without_an_answer_shows_its_default() {
    assert_eq!(results(&[r#"FILLIN "Your name?" \d "Bob""#], json!({})), ["Bob"]);
    assert_eq!(results(&[r#"FILLIN "Your name?""#], json!({})), [""]);
}

#[test]
fn fillin_cancelled_keeps_its_result() {
    assert_eq!(results(&[r#"FILLIN "Your name?" \d "Bob""#], json!({"answers": [null]})), ["stale"]);
}

#[test]
fn fillin_follows_its_format_switch() {
    assert_eq!(results(&[r#"FILLIN "Q" \* Upper"#], json!({"answers": ["ada"]})), ["ADA"]);
}

#[test]
fn ask_gives_ref_the_answer() {
    let got = results(&[r#"ASK who "Who?""#, "REF who"], json!({"answers": ["Ada"]}));
    assert_eq!(got[1], "Ada");
}

#[test]
fn ask_without_an_answer_gives_ref_its_default() {
    let got = results(&[r#"ASK who "Who?" \d "Bob""#, "REF who"], json!({}));
    assert_eq!(got[1], "Bob");
}

#[test]
fn answers_go_in_document_order() {
    let got = results(&[r#"ASK who "Who?""#, "REF who", r#"FILLIN "Q""#], json!({"answers": ["Ada", "x"]}));
    assert_eq!((got[1].as_str(), got[2].as_str()), ("Ada", "x"));
}

#[test]
fn ask_cancelled_stores_nothing() {
    let got = results(&[r#"ASK who "Who?""#, "REF who"], json!({"answers": [null]}));
    assert_eq!(got[1], REF_ERROR);
}

#[test]
fn a_later_set_wins_over_ask() {
    let got = results(&[r#"ASK who "Who?""#, r#"SET who "Zed""#, "REF who"], json!({"answers": ["Ada"]}));
    assert_eq!(got[2], "Zed");
}

#[test]
fn ask_without_a_bookmark_name_is_not_a_prompt() {
    let (_, out) = update(&[r#"ASK "Who?""#], json!({}));
    assert_eq!(out["prompts"], json!([]));
}

#[test]
fn the_update_lists_its_prompts() {
    let (_, out) = update(&[r#"ASK who "Who?" \d "Bob""#, r#"FILLIN "Your name?""#], json!({}));
    assert_eq!(
        out["prompts"],
        json!([
            {"field": "ASK", "prompt": "Who?", "default": "Bob", "bookmark": "who"},
            {"field": "FILLIN", "prompt": "Your name?", "default": ""},
        ])
    );
}

#[test]
fn bad_answers_are_a_params_error() {
    let mut s = Session::new(Document::from_text("x"));
    assert!(s.run("references.updateFields", &json!({"answers": "Ada"})).is_err());
    assert!(s.run("references.updateFields", &json!({"answers": [1]})).is_err());
}
