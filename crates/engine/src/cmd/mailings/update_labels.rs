//! Mailings › Write & Insert Fields › Update Labels: a labels main document is a table, one cell
//! per label. Every label after the first gets a copy of the first label behind one NEXT field
//! («Next Record»), so Finish & Merge fills each sheet with consecutive records.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::{Block, Blocks, Paragraph, para_block};

use super::{field_object, rules};
use crate::{CmdError, CmdResult, Session};

/// Update Labels needs a labels merge (Start Mail Merge › Labels).
pub(super) fn labels_merge(s: &Session) -> Option<&'static str> {
    if s.merge.kind == "labels" { None } else { Some("start a labels mail merge first") }
}

/// Whether `p` starts with a NEXT field (simple or complex).
fn starts_with_next(p: &Paragraph) -> bool {
    match p.object_at(0) {
        Some(InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. }) => {
            instr.split_whitespace().next().is_some_and(|k| k.eq_ignore_ascii_case("NEXT"))
        }
        _ => false,
    }
}

/// The content of every label after the first: the template behind one NEXT field.
fn label_copy(template: &[Arc<Block>], next: &InlineObject) -> Blocks {
    let mut blocks: Blocks = template.to_vec();
    match blocks.first_mut().map(Arc::make_mut) {
        Some(Block::Para(p)) => {
            if !starts_with_next(p) {
                let props = p.props_at(0).clone();
                if p.insert_object(0, next.clone(), &props).is_err() {
                    let mut lead = Paragraph::new();
                    let _ = lead.insert_object(0, next.clone(), &props);
                    blocks.insert(0, para_block(lead));
                }
            }
        }
        _ => {
            let mut lead = Paragraph::new();
            let _ = lead.insert_object(0, next.clone(), &Default::default());
            blocks.insert(0, para_block(lead));
        }
    }
    blocks
}

pub(super) fn update_labels(s: &mut Session, _v: &Value) -> CmdResult {
    if let Some(why) = labels_merge(s) {
        return Err(CmdError::Params(why.into()));
    }
    let next = field_object(&rules::rule_code(&json!({"rule": "NEXT"}))?, "");
    let Some(i) = s.doc.body.iter().position(|b| b.as_table().is_some()) else {
        return Err(CmdError::Params("the document has no label table".into()));
    };
    let Some(Block::Table(t)) = s.doc.body.get_mut(i).map(Arc::make_mut) else {
        return Err(CmdError::Params("the document has no label table".into()));
    };
    let Some(template) = t.rows.first().and_then(|r| r.cells.first()).map(|c| c.blocks.clone()) else {
        return Err(CmdError::Params("the label table is empty".into()));
    };
    let copy = label_copy(&template, &next);
    let mut updated = 0usize;
    for (r, row) in t.rows.iter_mut().enumerate() {
        for (c, cell) in row.cells.iter_mut().enumerate() {
            if r == 0 && c == 0 {
                continue;
            }
            cell.blocks = copy.clone();
            updated += 1;
        }
    }
    s.clamp_selection();
    super::refresh(s);
    Ok(json!({"updated": updated}))
}
