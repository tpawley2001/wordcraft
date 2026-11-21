//! Mailings › Update Labels (#4880): every label of a labels main document after the first gets
//! the first label's content behind one «Next Record» (NEXT) field, so Finish & Merge fills each
//! sheet with consecutive recipients and leaves the labels after the last record blank, as in Word.

use std::sync::Arc;

use super::*;
use wordcraft_doc::InlineObject;

const NAMES: [&str; 5] = ["Ada", "Bo", "Cy", "Di", "Ed"];

/// A 2 x 2 label sheet whose first label holds «Name», with five recipients.
fn labels_session(kind: &str) -> Session {
    let mut doc = Document::from_text("");
    doc.body.clear();
    doc.body.push(Arc::new(Block::Table(wordcraft_doc::table::Table::new(2, 2, 400.0))));
    doc.body.push(para_block(Paragraph::new()));
    let mut s = Session::new(doc);
    s.merge.kind = kind.into();
    let rows: Vec<Value> = NAMES.iter().map(|n| json!({"Name": n})).collect();
    s.run("mailings.recipients", &json!({"rows": rows})).unwrap();
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("mailings.insertField", &json!({"field": "Name"})).unwrap();
    assert_eq!(field_instrs(&cells(&s.doc.body)[0]), ["MERGEFIELD Name"], "setup: «Name» is in the first label");
    s
}

fn cells(body: &[Arc<Block>]) -> Vec<Vec<Arc<Block>>> {
    let table = body.iter().find_map(|b| b.as_table()).expect("a label table");
    table.rows.iter().flat_map(|r| &r.cells).map(|c| c.blocks.to_vec()).collect()
}

/// The field instructions in a cell's paragraphs, in order, trimmed and upper-cased keyword first.
fn field_instrs(blocks: &[Arc<Block>]) -> Vec<String> {
    blocks
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| &p.objects)
        .filter_map(|o| match o {
            InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. } => {
                Some(instr.split_whitespace().collect::<Vec<_>>().join(" "))
            }
            _ => None,
        })
        .collect()
}

fn cell_text(blocks: &[Arc<Block>]) -> String {
    blocks.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect::<Vec<_>>().join("\n").trim().to_string()
}

#[test]
fn update_labels_puts_the_first_label_after_next_record_in_every_other_label() {
    let mut s = labels_session("labels");
    let v = s.run("mailings.updateLabels", &json!({})).unwrap();
    assert_eq!(v["updated"], 3);
    let cells = cells(&s.doc.body);
    assert_eq!(field_instrs(&cells[0]), ["MERGEFIELD Name"], "the first label is unchanged");
    for (i, c) in cells.iter().enumerate().skip(1) {
        assert_eq!(field_instrs(c), ["NEXT", "MERGEFIELD Name"], "label {i}");
    }
}

#[test]
fn updating_twice_keeps_one_next_record_per_label() {
    let mut s = labels_session("labels");
    s.run("mailings.updateLabels", &json!({})).unwrap();
    s.run("mailings.updateLabels", &json!({})).unwrap();
    for (i, c) in cells(&s.doc.body).iter().enumerate().skip(1) {
        assert_eq!(field_instrs(c), ["NEXT", "MERGEFIELD Name"], "label {i}");
    }
}

#[test]
fn update_labels_is_undone_in_one_step() {
    let mut s = labels_session("labels");
    let before = s.doc.clone();
    s.run("mailings.updateLabels", &json!({})).unwrap();
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(
        cells(&s.doc.body).iter().map(|c| field_instrs(c)).collect::<Vec<_>>(),
        cells(&before.body).iter().map(|c| field_instrs(c)).collect::<Vec<_>>()
    );
}

#[test]
fn update_labels_needs_a_labels_merge() {
    let mut s = labels_session("letters");
    let before = s.doc.clone();
    assert!(s.run("mailings.updateLabels", &json!({})).is_err());
    assert_eq!(s.doc.plain_text(StoryRef::Body), before.plain_text(StoryRef::Body));
    assert_eq!(
        cells(&s.doc.body).iter().map(|c| field_instrs(c)).collect::<Vec<_>>(),
        cells(&before.body).iter().map(|c| field_instrs(c)).collect::<Vec<_>>()
    );
}

#[test]
fn finish_and_merge_fills_each_sheet_with_consecutive_recipients() {
    let mut s = labels_session("labels");
    s.run("mailings.updateLabels", &json!({})).unwrap();
    s.run("mailings.finish", &json!({})).unwrap();
    let sheets: Vec<Vec<String>> = s
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_table())
        .map(|t| t.rows.iter().flat_map(|r| &r.cells).map(|c| cell_text(&c.blocks)).collect())
        .collect();
    assert_eq!(sheets, vec![vec!["Ada", "Bo", "Cy", "Di"], vec!["Ed", "", "", ""]]);
}
