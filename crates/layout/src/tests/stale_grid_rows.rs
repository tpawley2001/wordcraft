//! An autofit table whose grid is stale (storytold/wordcraft#6525): when every row is complete
//! point-width cells whose widths add up to the table's width, the columns come from the cells.
//! Measured in Microsoft 365 Word for Windows (PDF export) in compatibility modes 12 and 15:
//! table width 120 pt, grid 70 / 62 pt, cells 40 / 80 pt -> the first column is 40 pt wide
//! (Word 40.08 between the two cells' text); with a table width of 150 pt the rows' 120 pt don't
//! match it and the first column is 50 pt (Word 50.04), as before.

use super::*;

/// A table with grid 70 / 62 pt and width `width`, its rows' cells 40 / 80 pt, the first row one
/// cell over both columns when `spanning`; "After" follows it.
fn stale(width: f32, spanning: bool, mode: u32) -> Document {
    crate::test_fonts();
    let rows = if spanning { 3 } else { 2 };
    let mut t = Table::new(rows, 2, 132.0);
    t.grid = vec![70.0, 62.0];
    t.props.width = Some(width);
    for row in &mut t.rows {
        for (cell, w) in row.cells.iter_mut().zip([40.0, 80.0]) {
            cell.props.width = Some(w);
            cell.blocks = vec![wordcraft_doc::para_block(Paragraph::with_text("A", Default::default()))];
        }
    }
    if spanning {
        t.rows[0].cells.truncate(1);
        t.rows[0].cells[0].props.span = 2;
        t.rows[0].cells[0].props.width = Some(120.0);
    }
    let mut d = Document::from_text("After");
    d.settings.compat_mode = mode;
    d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
    d
}

/// The first column's width: from the first to the second cell's text in the last row.
fn first_column(d: &Document, row: u32) -> f32 {
    let l = lay(d);
    let [(x0, _, _)] = para_at(&l, &[0, row, 0, 0])[..] else { panic!("cell missing") };
    let [(x1, _, _)] = para_at(&l, &[0, row, 1, 0])[..] else { panic!("cell missing") };
    x1 - x0
}

/// The PR's own test (mode 15, the default here).
#[test]
fn ordinary_table_takes_row_widths() {
    let d = stale(120.0, true, 15);
    let w = first_column(&d, 1);
    assert!((w - 40.0).abs() < 0.01, "{w}");
}

#[test]
fn rows_matching_the_table_width_outrank_a_stale_grid() {
    for mode in [12, 15] {
        for spanning in [true, false] {
            let d = stale(120.0, spanning, mode);
            let w = first_column(&d, if spanning { 1 } else { 0 });
            assert!((w - 40.0).abs() < 0.1, "mode {mode}, spanning row {spanning}: first column {w} (Word 40.08)");
        }
    }
}

#[test]
fn rows_not_matching_the_table_width_keep_todays_columns() {
    for mode in [12, 15] {
        let d = stale(150.0, false, mode);
        let w = first_column(&d, 0);
        assert!((w - 50.0).abs() < 0.1, "mode {mode}: first column {w} (Word 50.04)");
    }
}
