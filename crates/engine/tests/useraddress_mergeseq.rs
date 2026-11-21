//! USERADDRESS shows the user's mailing address from File › Options › Advanced › General (ECMA-376
//! Part 1 §17.16.5.76), and MERGESEQ numbers the records a merge actually merged (§17.16.5.37),
//! where MERGEREC keeps the record's own number in the list.

use serde_json::{Value, json};
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;

fn run(s: &mut Session, id: &str, params: Value) {
    s.run(id, &params).unwrap_or_else(|e| panic!("{id}: {e}"));
}

/// The body text with line breaks and paragraph marks as `\n`, trailing ones dropped.
fn body(s: &Session) -> String {
    let t = s.doc.plain_text(StoryRef::Body).replace(['\u{b}', '\r', '\u{2028}'], "\n");
    t.trim_end_matches('\n').to_string()
}

/// A document holding just `instr`, updated with F9 (references.updateFields).
fn updated(address: &str, instr: &str) -> String {
    let mut s = Session::new(Document::new());
    run(&mut s, "file.options", json!({"mailingAddress": address}));
    run(&mut s, "insert.field", json!({"instr": instr, "result": "old"}));
    run(&mut s, "references.updateFields", json!({}));
    body(&s)
}

#[test]
fn options_keep_the_mailing_address() {
    let mut s = Session::new(Document::new());
    let got = s.run("file.options", &json!({"mailingAddress": "1 Main St\nSydney NSW 2000"})).unwrap();
    assert_eq!(got["mailingAddress"], "1 Main St\nSydney NSW 2000");
    let got = s.run("file.options", &json!({"mailingAddress": ""})).unwrap();
    assert_eq!(got["mailingAddress"], "");
}

#[test]
fn useraddress_shows_the_mailing_address_on_its_lines() {
    assert_eq!(updated("1 Main St\nSydney NSW 2000", "USERADDRESS"), "1 Main St\nSydney NSW 2000");
}

#[test]
fn useraddress_follows_its_format_switch() {
    assert_eq!(updated("1 Main St", r"USERADDRESS \* Upper"), "1 MAIN ST");
}

#[test]
fn useraddress_with_no_address_set_is_empty() {
    assert_eq!(updated("", "USERADDRESS"), "");
}

#[test]
fn useraddress_with_a_quoted_text_shows_that_text_and_keeps_the_option() {
    let mut s = Session::new(Document::new());
    run(&mut s, "file.options", json!({"mailingAddress": "1 Main St"}));
    run(&mut s, "insert.field", json!({"instr": r#"USERADDRESS "PO Box 9""#, "result": ""}));
    run(&mut s, "references.updateFields", json!({}));
    assert_eq!(body(&s), "PO Box 9");
    let got = s.run("file.options", &json!({"mailingAddress": "1 Main St"})).unwrap();
    assert_eq!(got["mailingAddress"], "1 Main St");
}

/// A directory merge of `rows` with `MERGEREC-MERGESEQ` per record (and the given rule first).
fn merged(rule: Option<Value>, finish: Value) -> String {
    let rows = json!([
        {"Name": "A", "Skip": "no"}, {"Name": "B", "Skip": "yes"}, {"Name": "C", "Skip": "no"},
        {"Name": "D", "Skip": "no"}, {"Name": "E", "Skip": "no"}
    ]);
    let mut s = Session::new(Document::new());
    run(&mut s, "mailings.recipients", json!({"rows": rows}));
    run(&mut s, "mailings.start", json!({"kind": "directory"}));
    if let Some(r) = rule {
        run(&mut s, "mailings.rules", r);
    }
    run(&mut s, "insert.field", json!({"instr": "MERGEREC", "result": ""}));
    run(&mut s, "text.insert", json!({"text": "-"}));
    run(&mut s, "insert.field", json!({"instr": "MERGESEQ", "result": ""}));
    run(&mut s, "mailings.finish", finish);
    body(&s)
}

#[test]
fn mergeseq_counts_from_one_in_a_partial_merge() {
    assert_eq!(merged(None, json!({"from": 2, "to": 4})), "2-1\n3-2\n4-3");
}

#[test]
fn mergeseq_counts_every_record_in_a_full_merge() {
    assert_eq!(merged(None, json!({})), "1-1\n2-2\n3-3\n4-4\n5-5");
}

#[test]
fn mergeseq_does_not_count_a_skipped_record() {
    let skip = json!({"rule": "SKIPIF", "field": "Skip", "value": "yes"});
    assert_eq!(merged(Some(skip), json!({})), "1-1\n3-2\n4-3\n5-4");
}

#[test]
fn mergeseq_outside_a_merge_shows_nothing() {
    let mut s = Session::new(Document::new());
    run(&mut s, "mailings.recipients", json!({"rows": [{"Name": "A"}]}));
    run(&mut s, "mailings.start", json!({"kind": "directory"}));
    run(&mut s, "insert.field", json!({"instr": "MERGESEQ", "result": ""}));
    assert_eq!(body(&s), "");
}
