//! `.doc` cell spacing: `sprmTCellSpacingDefault` (0xD633, [MS-DOC] 2.6.3), a CSSA operand (cb 6,
//! itcFirst 0, itcLim 1, grfbrc 0x0F, ftsWidth, wWidth twips) in the row's TAP, read into
//! `TableProps::cell_spacing` (points), as DOCX's `w:tblCellSpacing`.

use wordcraft_doc::props::CharProps;
use wordcraft_doc::table::Table;
use wordcraft_doc::{Blocks, para::Paragraph};

use crate::table::{self, ParaOut};

const TTP: &[u8] = &[0x17, 0x24, 1];

fn mark(text: &str, extra: &[u8]) -> ParaOut {
    let mut papx = vec![0x16, 0x24, 1]; // sprmPFInTable
    papx.extend([0x49, 0x66]); // sprmPItap
    papx.extend(1i32.to_le_bytes());
    papx.extend(extra);
    let mut row = table::decode(&papx);
    row.cell_mark = true;
    ParaOut { para: Paragraph::with_text(text, CharProps::default()), end_cp: 0, row: Some(Box::new(row)) }
}

fn def_table(cells: usize) -> Vec<u8> {
    let mut body = vec![cells as u8];
    for i in 0..=cells {
        body.extend_from_slice(&((i as i16) * 1440).to_le_bytes());
    }
    body.extend(std::iter::repeat_n(0u8, 20 * cells));
    let mut v = 0xD608u16.to_le_bytes().to_vec();
    v.extend_from_slice(&((body.len() + 1) as u16).to_le_bytes());
    v.extend_from_slice(&body);
    v
}

fn spacing(fts: u8, twips: u16) -> Vec<u8> {
    let mut op = vec![6, 0, 1, 0x0F, fts];
    op.extend(twips.to_le_bytes());
    super::grpprl(&[(0xD633, &op)])
}

fn rows(taps: &[Vec<u8>]) -> Blocks {
    let mut marks = Vec::new();
    for tap in taps {
        let mut end = TTP.to_vec();
        end.extend(def_table(2));
        end.extend_from_slice(tap);
        marks.extend((0..2).map(|i| mark(&format!("c{i}"), &[])));
        marks.push(mark("", &end));
    }
    table::assemble(marks)
}

fn the_table(blocks: &Blocks) -> &Table {
    let t: Vec<&Table> = blocks.iter().filter_map(|b| b.as_table()).collect();
    assert_eq!(t.len(), 1, "{blocks:?}");
    t[0]
}

#[test]
fn cell_spacing_default_sets_the_table_spacing() {
    let b = rows(&[spacing(3, 15), spacing(3, 15)]);
    let t = the_table(&b);
    assert_eq!(t.props.cell_spacing, Some(0.75));
    assert!(t.rows.iter().all(|r| r.props.cell_spacing.is_none() && r.props.exceptions.is_none()));
}

#[test]
fn dxa_sys_counts_and_nil_or_zero_is_none() {
    assert_eq!(the_table(&rows(&[spacing(0x13, 60)])).props.cell_spacing, Some(3.0));
    assert_eq!(the_table(&rows(&[spacing(0, 60)])).props.cell_spacing, None);
    assert_eq!(the_table(&rows(&[spacing(3, 0)])).props.cell_spacing, None);
    assert_eq!(the_table(&rows(&[vec![]])).props.cell_spacing, None);
}

#[test]
fn a_later_row_with_other_spacing_keeps_its_own() {
    let b = rows(&[spacing(3, 15), spacing(3, 60)]);
    let t = the_table(&b);
    assert_eq!(t.props.cell_spacing, Some(0.75));
    assert_eq!(t.rows[1].props.cell_spacing, Some(3.0));
}

#[test]
fn a_truncated_operand_is_ignored() {
    let cut = super::grpprl(&[(0xD633, &[6u8, 0, 1][..])]);
    assert_eq!(the_table(&rows(&[cut])).props.cell_spacing, None);
}
