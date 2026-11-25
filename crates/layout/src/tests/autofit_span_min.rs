//! An auto-fit table (no fixed layout) whose saved grid matches its cells: a merged cell whose
//! longest word fits across the columns it spans leaves every column at its saved width, as in
//! Word. Taken from a Word 97-2003 form (Word's PDF: each column's text sits at the saved grid
//! edge to within 0.05 pt): grid 1368 / 3060 / 450 / 1440 / 1620 / 1440 dxa, table 9378 dxa,
//! 108 dxa side margins, bold 10 pt Times New Roman. Before the fix the span's longest word was
//! added on top of column 0's own word, column 0 widened and the text wrapped a line earlier.

use super::*;

const SIDE: f32 = 5.4;
/// The saved grid, points.
const GRID: [f32; 6] = [68.4, 153.0, 22.5, 72.0, 81.0, 72.0];

fn chr() -> wordcraft_doc::CharProps {
    wordcraft_doc::CharProps { font: Some("Times New Roman".into()), size: Some(10.0), bold: Some(true), ..Default::default() }
}

fn para(text: &str) -> wordcraft_doc::Paragraph {
    let mut p = wordcraft_doc::Paragraph::with_text(text, chr());
    p.mark = chr();
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(wordcraft_doc::props::LineSpacing::Multiple(1.0));
    p
}

/// Rows of (grid columns spanned, text); each cell's preferred width is its columns' grid widths.
fn table_doc(rows: &[&[(usize, &str)]]) -> Document {
    let mut d = Document::new();
    let mut t = Table::new(rows.len(), GRID.len(), GRID.iter().sum());
    t.props.style = None;
    t.props.fixed = false;
    t.props.width = Some(GRID.iter().sum());
    t.props.cell_margins = Some([0.0, SIDE, 0.0, SIDE]);
    t.grid = GRID.to_vec();
    for (row, cells) in t.rows.iter_mut().zip(rows) {
        row.cells.truncate(cells.len());
        let mut g = 0;
        for (cell, (span, text)) in row.cells.iter_mut().zip(cells.iter()) {
            cell.props.span = u32::try_from(*span).expect("span");
            cell.props.width = Some(GRID[g..g + span].iter().sum());
            cell.blocks = vec![wordcraft_doc::para_block(para(text))];
            g += span;
        }
    }
    d.body = vec![wordcraft_doc::para_block(para("before")), Arc::new(Block::Table(t)), wordcraft_doc::para_block(para("after"))];
    d
}

const HEAD: &[(usize, &str)] = &[(2, "Office Representation"), (3, "Name/Affiliation"), (1, "Term Expires")];
const SPAN: &[(usize, &str)] = &[(2, "Active Membership/Northeastern:"), (3, "Charles Carroll, MA*"), (1, "2009")];
const TITLES: &[(usize, &str)] = &[(3, "Laws & Regulations Committee"), (3, "Specifications & Tolerances Committee")];
const MEMBERS: &[(usize, &str)] = &[(1, "Members:"), (2, "Joe Benavides, TX (2011)"), (1, "Members:"), (2, "Brett Saum, CA (2010)")];

/// The widths of row `row`'s cells.
fn cell_widths(d: &Document, row: usize, cells: usize) -> Vec<f32> {
    crate::test_fonts();
    let l = lay(d);
    (0..cells).map(|c| cell_rect(&l, 0, row, c).expect("cell").w).collect()
}

fn assert_near(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: {got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= 0.6, "{what}: got {got:?}, want {want:?}");
    }
}

#[test]
fn spanning_word_that_fits_keeps_the_grid() {
    let d = table_doc(&[HEAD, SPAN, TITLES, MEMBERS]);
    assert_near(&cell_widths(&d, 0, 3), &[221.4, 175.5, 72.0], "heading row");
    assert_near(&cell_widths(&d, 2, 2), &[243.9, 225.0], "titles row");
    assert_near(&cell_widths(&d, 3, 4), &[68.4, 175.5, 72.0, 153.0], "members row");
}

#[test]
fn spanning_word_alone_keeps_the_grid() {
    let d = table_doc(&[HEAD, SPAN, TITLES]);
    assert_near(&cell_widths(&d, 0, 3), &[221.4, 175.5, 72.0], "heading row");
    assert_near(&cell_widths(&d, 2, 2), &[243.9, 225.0], "titles row");
}

#[test]
fn a_word_wider_than_its_span_still_widens() {
    let wide: &[(usize, &str)] = &[(2, "Membership/Northeastern/Southeastern/Northwestern/Southwestern/Central:"), (3, "x"), (1, "y")];
    let d = table_doc(&[HEAD, wide, MEMBERS]);
    let w = cell_widths(&d, 1, 3);
    assert!(w[0] > 221.4 + 1.0, "the span widens past its grid widths: {w:?}");
}
