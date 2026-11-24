//! `.doc` cell borders: the four `Brc80MayBeNil`s at the end of each `TC80` in `sprmTDefTable`
//! ([MS-DOC] 2.9.313), then `sprmTSetBrc80` (0xD620, 2.9.304) and `sprmTSetBrc` (0xD62F, 2.9.305)
//! overriding a range of cells. An all-zero border sets nothing; an all-0xFF (nil) one is an
//! explicit "no border".

use wordcraft_doc::props::{Border, BorderStyle, Borders, CharProps};
use wordcraft_doc::table::Table;
use wordcraft_doc::{Blocks, para::Paragraph};

use crate::table::{self, ParaOut};

const TTP: &[u8] = &[0x17, 0x24, 1];
const NIL: [u8; 4] = [0xFF; 4];
const ZERO: [u8; 4] = [0; 4];
const B075: [u8; 4] = [6, 1, 0, 0];

fn single(width: f32) -> Border {
    Border { style: BorderStyle::Single, width, color: None, space: 0.0 }
}

fn mark(text: &str, extra: &[u8]) -> ParaOut {
    let mut papx = vec![0x16, 0x24, 1]; // sprmPFInTable
    papx.extend([0x49, 0x66]); // sprmPItap
    papx.extend(1i32.to_le_bytes());
    papx.extend(extra);
    let mut row = table::decode(&papx);
    row.cell_mark = true;
    ParaOut { para: Paragraph::with_text(text, CharProps::default()), end_cp: 0, row: Some(Box::new(row)) }
}

/// A `sprmTDefTable` Prl for 1-inch cells whose TC80s end with `brcs[i]` = [top, left, bottom, right].
fn def_table(brcs: &[[[u8; 4]; 4]]) -> Vec<u8> {
    let cells = brcs.len();
    let mut body = vec![cells as u8];
    for i in 0..=cells {
        body.extend_from_slice(&((i as i16) * 1440).to_le_bytes());
    }
    for b in brcs {
        body.extend([0u8; 4]); // tcgrf, wWidth
        for side in b {
            body.extend_from_slice(side);
        }
    }
    let mut v = 0xD608u16.to_le_bytes().to_vec();
    v.extend_from_slice(&((body.len() + 1) as u16).to_le_bytes());
    v.extend_from_slice(&body);
    v
}

/// `sprmTSetBrc80` with the given cb, itcFirst, itcLim, bordersToApply and Brc80.
fn set_brc80(cb: u8, first: u8, lim: u8, sides: u8, brc: [u8; 4]) -> Vec<u8> {
    let mut op = vec![cb, first, lim, sides];
    op.extend(brc);
    super::grpprl(&[(0xD620, &op)])
}

/// `sprmTSetBrc` with an 8-byte Brc: cv (4 bytes), dptLineWidth, brcType, flags (2 bytes).
fn set_brc(first: u8, lim: u8, sides: u8, brc: [u8; 8]) -> Vec<u8> {
    let mut op = vec![11, first, lim, sides];
    op.extend(brc);
    super::grpprl(&[(0xD62F, &op)])
}

fn one_row(brcs: &[[[u8; 4]; 4]], tap: &[Vec<u8>]) -> Blocks {
    let mut end = TTP.to_vec();
    end.extend(def_table(brcs));
    for part in tap {
        end.extend_from_slice(part);
    }
    let mut marks: Vec<ParaOut> = (0..brcs.len()).map(|i| mark(&format!("c{i}"), &[])).collect();
    marks.push(mark("", &end));
    table::assemble(marks)
}

fn cell_borders(blocks: &Blocks) -> Vec<Option<Borders>> {
    let t: Vec<&Table> = blocks.iter().filter_map(|b| b.as_table()).collect();
    assert_eq!(t.len(), 1, "{blocks:?}");
    t[0].rows[0].cells.iter().map(|c| c.props.borders).collect()
}

fn sides(top: Option<Border>, left: Option<Border>, bottom: Option<Border>, right: Option<Border>) -> Borders {
    Borders { top, left, bottom, right, ..Default::default() }
}

#[test]
fn tc80_borders_box_their_cell() {
    let b = cell_borders(&one_row(&[[B075; 4], [ZERO; 4]], &[]));
    let s = Some(single(0.75));
    assert_eq!(b[0], Some(sides(s, s, s, s)));
    assert_eq!(b[1], None);
}

#[test]
fn a_nil_tc80_border_is_an_explicit_none() {
    let b = cell_borders(&one_row(&[[ZERO, ZERO, NIL, ZERO]], &[]));
    assert_eq!(b[0], Some(sides(None, None, Some(Border::default()), None)));
}

#[test]
fn set_brc80_overrides_the_named_sides_of_its_cells() {
    let b = cell_borders(&one_row(&[[ZERO; 4], [ZERO; 4]], &[set_brc80(7, 1, 2, 0x04, [12, 1, 0, 0])]));
    assert_eq!(b[0], None);
    assert_eq!(b[1], Some(sides(None, None, Some(single(1.5)), None)));
}

#[test]
fn set_brc80_nil_removes_one_side_of_tc80_borders() {
    let b = cell_borders(&one_row(&[[B075; 4], [B075; 4]], &[set_brc80(7, 0, 2, 0x01, NIL)]));
    let s = Some(single(0.75));
    for c in b {
        assert_eq!(c, Some(sides(Some(Border::default()), s, s, s)));
    }
}

#[test]
fn set_brc_sets_eight_byte_borders() {
    let b = cell_borders(&one_row(&[[ZERO; 4], [ZERO; 4]], &[set_brc(0, 1, 0x0F, [0, 0, 0, 0xFF, 12, 1, 0, 0])]));
    let s = Some(single(1.5));
    assert_eq!(b[0], Some(sides(s, s, s, s)));
    assert_eq!(b[1], None);
}

#[test]
fn malformed_set_brc80_is_ignored_and_a_long_range_is_clamped() {
    let cells = [[ZERO; 4], [ZERO; 4]];
    assert_eq!(cell_borders(&one_row(&cells, &[set_brc80(6, 0, 2, 0x0F, B075)])), vec![None, None]);
    assert_eq!(cell_borders(&one_row(&cells, &[set_brc80(7, 2, 1, 0x0F, B075)])), vec![None, None]);
    let b = cell_borders(&one_row(&cells, &[set_brc80(7, 0, 9, 0x04, B075)]));
    let want = Some(sides(None, None, Some(single(0.75)), None));
    assert_eq!(b, vec![want, want]);
}

#[test]
fn a_truncated_set_brc80_does_not_panic() {
    let cut = super::grpprl(&[(0xD620, &[7u8, 0, 1][..])]);
    assert_eq!(cell_borders(&one_row(&[[ZERO; 4]], &[cut])), vec![None]);
}
