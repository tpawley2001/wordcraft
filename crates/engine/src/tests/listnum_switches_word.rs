//! LISTNUM fields (ECMA-376 §17.16.5.32): the named lists `NumberDefault`, `OutlineDefault` and
//! `LegalDefault` (and an unknown name), levels 4-9 and levels out of range, `\s` start values,
//! and `\*` format switches, as Microsoft 365 Word numbers them on Update Field. Expected results
//! measured in Microsoft 365 Word 16.0 (Fields.Add into a new document, one field per paragraph,
//! Fields.Update, the label Word shows; the same labels appear in Word's PDF), 2026-11-24.

use serde_json::{Value, json};
use wordcraft_doc::{InlineObject, StoryRef};

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// The results Update Field gives one LISTNUM field per paragraph, codes in document order.
fn results(codes: &[&str]) -> Vec<String> {
    let text: Vec<String> = (0..codes.len()).map(|i| format!("P{i:02}")).collect();
    let mut s = Session::new(wordcraft_doc::Document::from_text(&text.join("\n")));
    for (i, code) in codes.iter().enumerate() {
        run(&mut s, "select.text", json!({"text": format!("P{i:02}")}));
        run(&mut s, "caret.end", json!({}));
        run(&mut s, "insert.field", json!({"instr": code}));
    }
    run(&mut s, "select.all", json!({}));
    run(&mut s, "references.updateFields", json!({}));
    let mut out = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        for o in &s.doc.para(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { result, .. } = o {
                out.push(result.clone());
            }
        }
    }
    out
}

/// (what the row shows, field codes, Word's labels)
const ROWS: [(&str, &[&str], &[&str]); 9] = [
    (
        "NumberDefault: 1) a) i) by level",
        &[r"LISTNUM NumberDefault", r"LISTNUM NumberDefault", r"LISTNUM NumberDefault \l 2", r"LISTNUM NumberDefault \l 2", r"LISTNUM NumberDefault \l 3", r"LISTNUM NumberDefault \l 1"],
        &["1)", "2)", "a)", "b)", "i)", "3)"],
    ),
    (
        "OutlineDefault: I. A. 1. a)",
        &[r"LISTNUM OutlineDefault", r"LISTNUM OutlineDefault \l 2", r"LISTNUM OutlineDefault \l 3", r"LISTNUM OutlineDefault \l 4", r"LISTNUM OutlineDefault \l 1"],
        &["I.", "A.", "1.", "a)", "II."],
    ),
    (
        "LegalDefault deep levels",
        &[r"LISTNUM LegalDefault \l 4", r"LISTNUM LegalDefault \l 5", r"LISTNUM LegalDefault \l 9", r"LISTNUM LegalDefault \l 6"],
        &["1.1.1.1.", "1.1.1.1.1.", "1.1.1.1.1.1.1.1.1.", "1.1.1.1.1.2."],
    ),
    ("levels out of range: 0 is level 1, 10 and -1 are level 9", &[r"LISTNUM \l 0", r"LISTNUM \l 10", r"LISTNUM \l -1", r"LISTNUM \l 1"], &["1)", "i.", "ii.", "2)"]),
    (
        "start values: \\s sets the number, a negative start is ignored",
        &[r"LISTNUM \s 5", "LISTNUM", r"LISTNUM \s 0", r"LISTNUM \s -2", r"LISTNUM \s 3 \l 2", r"LISTNUM \l 2"],
        &["5)", "6)", "0)", "1)", "c)", "d)"],
    ),
    ("an unknown list name numbers as the default list", &[r"LISTNUM NoSuchList", r"LISTNUM NoSuchList", r"LISTNUM NoSuchList \l 2"], &["1)", "2)", "a)"]),
    (
        "named lists share one set of counters, each with its own labels",
        &[r"LISTNUM NumberDefault", r"LISTNUM LegalDefault", r"LISTNUM NumberDefault", r"LISTNUM OutlineDefault \l 2", r"LISTNUM NumberDefault \l 2"],
        &["1)", "2.", "3)", "A.", "b)"],
    ),
    ("\\* format switches don't change the label", &[r"LISTNUM \l 1 \* roman", r"LISTNUM \* ALPHABETIC", r"LISTNUM \l 2 \* Arabic"], &["1)", "2)", "a)"]),
    (
        "the default list's levels 4 to 9",
        &[r"LISTNUM \l 4", r"LISTNUM \l 5", r"LISTNUM \l 6", r"LISTNUM \l 7", r"LISTNUM \l 8", r"LISTNUM \l 9"],
        &["(1)", "(a)", "(i)", "1.", "a.", "i."],
    ),
];

#[test]
fn listnum_switches_and_named_lists_number_as_in_word() {
    let mut bad = Vec::new();
    for (what, codes, want) in ROWS {
        let got = results(codes);
        if got != want {
            bad.push(format!("{what}: got {got:?}, Word {want:?}"));
        }
    }
    assert!(bad.is_empty(), "{} of {} rows differ from Word:\n{}", bad.len(), ROWS.len(), bad.join("\n"));
}
