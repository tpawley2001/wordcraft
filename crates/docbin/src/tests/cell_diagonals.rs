//! `.doc` cell diagonals: bits 0x10 (top-left corner to bottom-right) and 0x20 (top-right corner
//! to bottom-left) of a `sprmTSetBrc` operand's bordersToApply ([MS-DOC] 2.9.305). They set the
//! cell's diagonals, never its edges.

use wordcraft_doc::props::{Border, BorderStyle, Borders, CellDiagonals, CharProps};
use wordcraft_doc::table::Table;
use wordcraft_doc::{Blocks, para::Paragraph};

use crate::table::{self, ParaOut};

const TTP: &[u8] = &[0x17, 0x24, 1];
/// An 8-byte `Brc`: cv auto (0xFF000000), 12 eighths of a point (1.5 pt), brcType 1 (single).
const SINGLE_15: [u8; 8] = [0, 0, 0, 0xFF, 12, 1, 0, 0];
/// The same, 6 eighths (0.75 pt), brcType 3 (double).
const DOUBLE_075: [u8; 8] = [0, 0, 0, 0xFF, 6, 3, 0, 0];

fn mark(text: &str, extra: &[u8]) -> ParaOut {
    let mut papx = vec![0x16, 0x24, 1]; // sprmPFInTable
    papx.extend([0x49, 0x66]); // sprmPItap
    papx.extend(1i32.to_le_bytes());
    papx.extend(extra);
    let mut row = table::decode(&papx);
    row.cell_mark = true;
    ParaOut { para: Paragraph::with_text(text, CharProps::default()), end_cp: 0, row: Some(Box::new(row)) }
}

/// A `sprmTDefTable` Prl for `cells` 1-inch cells with no TC80 borders.
fn def_table(cells: usize) -> Vec<u8> {
    let mut body = vec![cells as u8];
    for i in 0..=cells {
        body.extend_from_slice(&((i as i16) * 1440).to_le_bytes());
    }
    for _ in 0..cells {
        body.extend([0u8; 4 + 16]); // tcgrf, wWidth, four zero Brc80s
    }
    let mut v = 0xD608u16.to_le_bytes().to_vec();
    v.extend_from_slice(&((body.len() + 1) as u16).to_le_bytes());
    v.extend_from_slice(&body);
    v
}

/// `sprmTSetBrc`: cb 11, itcFirst, itcLim, bordersToApply, an 8-byte Brc.
fn set_brc(first: u8, lim: u8, apply: u8, brc: [u8; 8]) -> Vec<u8> {
    let mut op = vec![11, first, lim, apply];
    op.extend(brc);
    super::grpprl(&[(0xD62F, &op)])
}

fn one_row(cells: usize, tap: &[Vec<u8>]) -> Blocks {
    let mut end = TTP.to_vec();
    end.extend(def_table(cells));
    for part in tap {
        end.extend_from_slice(part);
    }
    let mut marks: Vec<ParaOut> = (0..cells).map(|i| mark(&format!("c{i}"), &[])).collect();
    marks.push(mark("", &end));
    table::assemble(marks)
}

fn row_cells(blocks: &Blocks) -> Vec<(CellDiagonals, Option<Borders>)> {
    let t: Vec<&Table> = blocks.iter().filter_map(|b| b.as_table()).collect();
    assert_eq!(t.len(), 1, "{blocks:?}");
    t[0].rows[0].cells.iter().map(|c| (c.props.diagonals, c.props.borders)).collect()
}

fn shown(b: Option<Border>) -> Option<(BorderStyle, f32)> {
    b.filter(Border::is_visible).map(|b| (b.style, b.width))
}

#[test]
fn bit_0x10_draws_top_left_to_bottom_right_on_its_cells_only() {
    let c = row_cells(&one_row(3, &[set_brc(1, 3, 0x10, SINGLE_15)]));
    assert!(c[0].0.is_empty(), "{:?}", c[0]);
    for cell in &c[1..] {
        assert_eq!(shown(cell.0.tl2br), Some((BorderStyle::Single, 1.5)), "{cell:?}");
        assert_eq!(shown(cell.0.tr2bl), None, "{cell:?}");
    }
}

#[test]
fn bit_0x20_draws_top_right_to_bottom_left() {
    let c = row_cells(&one_row(1, &[set_brc(0, 1, 0x20, DOUBLE_075)]));
    assert_eq!(shown(c[0].0.tl2br), None);
    assert_eq!(shown(c[0].0.tr2bl), Some((BorderStyle::Double, 0.75)));
}

#[test]
fn diagonal_bits_leave_the_edges_alone_and_edge_bits_leave_the_diagonals() {
    let c = row_cells(&one_row(2, &[set_brc(0, 1, 0x30, SINGLE_15), set_brc(1, 2, 0x0F, SINGLE_15)]));
    // Cell 0: both diagonals, no edge.
    assert_eq!(shown(c[0].0.tl2br), Some((BorderStyle::Single, 1.5)));
    assert_eq!(shown(c[0].0.tr2bl), Some((BorderStyle::Single, 1.5)));
    assert!(!c[0].1.is_some_and(|b| b.any_visible()), "{:?}", c[0]);
    // Cell 1: four edges, no diagonal.
    assert!(c[1].0.is_empty(), "{:?}", c[1]);
    assert!(c[1].1.is_some_and(|b| shown(b.top).is_some() && shown(b.right).is_some()), "{:?}", c[1]);
}

#[test]
fn a_later_sprm_replaces_an_earlier_diagonal() {
    let c = row_cells(&one_row(1, &[set_brc(0, 1, 0x10, SINGLE_15), set_brc(0, 1, 0x10, DOUBLE_075)]));
    assert_eq!(shown(c[0].0.tl2br), Some((BorderStyle::Double, 0.75)));
}

#[test]
fn a_truncated_diagonal_operand_does_not_panic_or_set_anything() {
    let cut = super::grpprl(&[(0xD62F, &[11u8, 0, 1, 0x30, 0, 0][..])]);
    let c = row_cells(&one_row(1, &[cut]));
    assert!(c[0].0.is_empty(), "{:?}", c[0]);
}
