//! A table's preferred width set in a row's property exceptions (`w:tblPrEx/w:tblW`, ECMA-376
//! §17.4.64): Word takes it only from the FIRST row and then sizes the whole table by it, and
//! ignores it in any later row. Word-measured (Microsoft 365 Word, a 2-column table of 2 x 2 in
//! with `w:tblW` 4 in): a first-row exception of 6.5 in widens both columns of both rows to
//! 3.25 in; 50 % (`w:type="pct"`) gives 1.625 in columns; the same 6.5 in on the second row
//! changes nothing; `w:w="0"` counts as automatic (nothing changes).

use super::lay;
use crate::{Arc, Block, Document, Placed};
use wordcraft_doc::props::TableProps;
use wordcraft_doc::{CharProps, Paragraph, Table};

/// Two rows of two 144 pt cells in a 288 pt wide table, no style.
fn table() -> Table {
    let mut t = Table::new(2, 2, 288.0);
    t.props.style = None;
    t.props.width = Some(288.0);
    for (i, row) in t.rows.iter_mut().enumerate() {
        for (j, c) in row.cells.iter_mut().enumerate() {
            let p =
                Paragraph::with_text(&format!("R{i}C{j}"), CharProps { font: Some("Courier New".into()), size: Some(12.0), ..Default::default() });
            c.blocks = vec![wordcraft_doc::para_block(p)];
        }
    }
    t
}

/// Each placed cell as (row, cell, x, width).
fn cells(t: Table) -> Vec<(usize, usize, f32, f32)> {
    let mut d = Document::new();
    d.body = vec![Arc::new(Block::Table(t))];
    let l = lay(&d);
    let mut v: Vec<_> = l.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Placed::Cell { rect, row, cell, .. } = it { Some((*row, *cell, rect.x, rect.w)) } else { None })
        .collect();
    v.sort_by_key(|a| (a.0, a.1));
    v
}

fn ex(width: Option<f32>, width_pct: Option<f32>) -> Option<Box<TableProps>> {
    Some(Box::new(TableProps { width, width_pct, ..Default::default() }))
}

fn same(a: &[(usize, usize, f32, f32)], b: &[(usize, usize, f32, f32)]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.0 == q.0 && p.1 == q.1 && (p.2 - q.2).abs() < 0.05 && (p.3 - q.3).abs() < 0.05)
}

#[test]
fn a_first_row_exception_width_sizes_the_whole_table() {
    let mut t = table();
    t.rows[0].props.exceptions = ex(Some(468.0), None);
    let got = cells(t);
    let mut own = table();
    own.props.width = Some(468.0);
    let want = cells(own);
    assert!(same(&got, &want), "laid out as if the table itself were 468 pt wide: {got:?} vs {want:?}");
    assert_eq!(got.len(), 4, "{got:?}");
    for c in &got {
        assert!(c.3 > 200.0, "every cell of both rows widened (Word: 234 pt each): {got:?}");
    }
}

#[test]
fn a_first_row_exception_percentage_sizes_the_whole_table() {
    let mut t = table();
    t.rows[0].props.exceptions = ex(None, Some(50.0));
    let got = cells(t);
    let mut own = table();
    own.props.width = None;
    own.props.width_pct = Some(50.0);
    let want = cells(own);
    assert!(same(&got, &want), "laid out as if the table itself were 50 %: {got:?} vs {want:?}");
    let plain = cells(table());
    assert!(!same(&got, &plain), "the exception changed the table: {got:?}");
}

#[test]
fn a_later_row_exception_width_is_ignored() {
    let plain = cells(table());
    let mut t = table();
    t.rows[1].props.exceptions = ex(Some(468.0), None);
    let got = cells(t);
    assert!(same(&got, &plain), "Word ignores tblW outside the first row: {got:?} vs {plain:?}");
    let mut t = table();
    t.rows[1].props.exceptions = ex(None, Some(50.0));
    assert!(same(&cells(t), &plain), "and a percentage there too");
}

#[test]
fn a_zero_exception_width_is_automatic() {
    let plain = cells(table());
    let mut t = table();
    t.rows[0].props.exceptions = ex(Some(0.0), None);
    let got = cells(t);
    assert!(same(&got, &plain), "w:w=0 counts as auto, so the table keeps its own width: {got:?} vs {plain:?}");
}

#[test]
fn a_first_row_exception_without_a_width_keeps_the_tables() {
    let plain = cells(table());
    let mut t = table();
    t.rows[0].props.exceptions = Some(Box::new(TableProps { cell_spacing: None, ..Default::default() }));
    assert!(same(&cells(t), &plain), "an exception that states no width changes nothing");
}
