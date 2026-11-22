//! Mailings › Edit Recipient List › Find duplicates… (`mailings.findDuplicates`): records equal in
//! every field (trimmed, ignoring case) are grouped by source record number (1 = the first record
//! as loaded); `mailings.excludeRecipient` with `source` (and `include`) ticks them in and out.

use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn session(rows: &[[&str; 2]]) -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text(""));
    let rows: Vec<Value> = rows.iter().map(|r| json!([r[0], r[1]])).collect();
    run(&mut s, "mailings.recipients", json!({"fields": ["First", "Last"], "rows": rows}));
    s
}

fn groups(s: &mut Session) -> Value {
    run(s, "mailings.findDuplicates", json!({}))["groups"].clone()
}

#[test]
fn equal_records_ignoring_case_and_spaces_are_one_group() {
    let mut s = session(&[["Ada", "Lovelace"], ["Alan", "Turing"], [" ada", "LOVELACE "], ["Ada", "Lovelace"]]);
    assert_eq!(groups(&mut s), json!([[1, 3, 4]]));
}

#[test]
fn records_that_differ_in_one_field_are_not_duplicates() {
    let mut s = session(&[["Ada", "Lovelace"], ["Ada", "Byron"]]);
    assert_eq!(groups(&mut s), json!([]));
}

#[test]
fn blank_records_are_never_duplicates() {
    let mut s = session(&[["", ""], ["  ", ""], ["Bo", "X"]]);
    assert_eq!(groups(&mut s), json!([]));
}

#[test]
fn groups_are_ordered_by_their_first_record() {
    let mut s = session(&[["A", "B"], ["C", "D"], ["A", "B"], ["C", "D"]]);
    assert_eq!(groups(&mut s), json!([[1, 3], [2, 4]]));
}

#[test]
fn excluding_by_source_number_shows_in_included_and_can_be_undone() {
    let mut s = session(&[["Ada", "Lovelace"], ["Alan", "Turing"], ["ada", "lovelace"], ["Ada", "Lovelace"]]);
    run(&mut s, "mailings.excludeRecipient", json!({"source": 3}));
    let v = run(&mut s, "mailings.findDuplicates", json!({}));
    assert_eq!(v["groups"], json!([[1, 3, 4]]), "groups don't depend on exclusions");
    assert_eq!(v["included"], json!([[true, false, true]]));
    assert_eq!(s.merge.rows.len(), 3, "the excluded record leaves the merge");
    run(&mut s, "mailings.excludeRecipient", json!({"source": 3, "include": true}));
    assert_eq!(run(&mut s, "mailings.findDuplicates", json!({}))["included"], json!([[true, true, true]]));
    assert_eq!(s.merge.rows.len(), 4);
}

#[test]
fn bad_source_numbers_and_no_list_are_errors() {
    let mut s = session(&[["A", "B"]]);
    assert!(s.run("mailings.excludeRecipient", &json!({"source": 0})).is_err());
    assert!(s.run("mailings.excludeRecipient", &json!({"source": 2})).is_err());
    let mut empty = Session::new(wordcraft_doc::Document::from_text(""));
    assert!(empty.run("mailings.findDuplicates", &json!({})).is_err());
}

#[test]
fn many_records_are_grouped_without_pairwise_comparison() {
    let mut s = Session::new(wordcraft_doc::Document::from_text(""));
    let rows: Vec<Value> = (0..20_000).map(|i| json!([format!("N{}", i % 10_000), "x"])).collect();
    run(&mut s, "mailings.recipients", json!({"fields": ["First", "Last"], "rows": rows}));
    let t = std::time::Instant::now();
    let g = groups(&mut s);
    assert_eq!(g.as_array().map(Vec::len), Some(10_000));
    assert_eq!(g[0], json!([1, 10_001]));
    assert!(t.elapsed().as_secs() < 5, "took {:?}", t.elapsed());
}
