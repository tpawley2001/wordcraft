//! Older-mode table outdent (#3407), measured in Word on synthetic documents: Arial text, page left
//! margin 72pt, a body paragraph, then a fixed two-column table (150pt columns) with no table
//! style and table cell margins of 0 on the left and right. The first cell's text sits relative to
//! the body text by the first cell's own left margin in both modes. Before Word 2013 layout the
//! table moves out by that margin, and the files have no Normal Table behind the table, so the
//! docx reader gives it the indent that cancels it (`normal_table_start.rs` in `crates/docx`):
//! built here the same way.

use super::*;
use std::sync::Arc;
use wordcraft_doc::{Block, Paragraph, Table};

/// x of the first cell's text minus x of the body text above the table.
fn cell_text_offset(mode: u32, first_cell_left: Option<f32>) -> f32 {
    let chr = wordcraft_doc::CharProps { font: Some("Arial".into()), size: Some(11.0), ..Default::default() };
    let mut d = Document::new();
    d.settings.compat_mode = mode;
    d.last_section.margin_left = 72.0;
    let mut table = Table::new(1, 2, 300.0);
    table.props.style = None;
    table.props.fixed = true;
    table.props.cell_margins = Some([0.0, 0.0, 0.0, 0.0]);
    if mode < 15 {
        table.props.indent = first_cell_left.filter(|l| *l > 0.0);
    }
    for (i, c) in table.rows[0].cells.iter_mut().enumerate() {
        if i == 0 {
            c.props.margins = first_cell_left.map(|l| [0.0, l, 0.0, 0.0]);
        }
        c.blocks = vec![wordcraft_doc::para_block(Paragraph::with_text("Cell", chr.clone()))];
    }
    d.body = vec![wordcraft_doc::para_block(Paragraph::with_text("BodyRef", chr)), Arc::new(Block::Table(table))];
    let mut cache = LayoutCache::new();
    let l = layout(&d, &mut cache, &LayoutOptions::default());
    let xs: Vec<f32> = l.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Placed::Lines { para, x, .. } => Some(x + para.lines[0].cl_left(para.lines[0].c0).unwrap_or(0.0)),
            _ => None,
        })
        .collect();
    assert!(xs.len() >= 2, "body and cell lines: {xs:?}");
    xs[1] - xs[0]
}

#[test]
fn legacy_table_outdent_word_measurements() {
    // Mode 14, the first cell's own left margin 144 twips: table edge on the margin, text 7.2pt in.
    let a = cell_text_offset(14, Some(7.2));
    assert!((a - 7.2).abs() < 0.1, "mode 14, cell margin 7.2: {a}");
    // Mode 14, no margin of its own: the text lines up with the body text.
    let b = cell_text_offset(14, None);
    assert!(b.abs() < 0.1, "mode 14, no cell margin: {b}");
    // Mode 15 doesn't move the table out: the text is in by the cell's own margin.
    let c = cell_text_offset(15, Some(7.2));
    assert!((c - 7.2).abs() < 0.1, "mode 15, cell margin 7.2: {c}");
}
