//! `sprmTCellBrcType` (0xD662, [MS-DOC] 2.9.314 TCellBrcTypeOperand): cb, then four BrcType
//! bytes (top, left, bottom, right) for each of the row's first cb / 4 cells. It replaces the line
//! style of those cells' borders from the `sprmTDefTable` TC80s and is applied after
//! `sprmTDefTable`, `sprmTSetBrc80` and `sprmTSetBrc` ([MS-DOC] 2.6.3 application order). Word
//! 97-2003 writes it for tables pasted from web pages: TC80s of thickThinLargeGap (0x12) with
//! every type outset (0x1A), which Word draws as one thin line per cell.

use wordcraft_doc::props::{Border, BorderStyle};
use wordcraft_doc::table::Table;
use wordcraft_doc::{Blocks, para::Paragraph, props::CharProps};

use crate::table::{self, ParaOut};

const TTP: &[u8] = &[0x17, 0x24, 1];

/// A 0.75 pt grey (ico 15) thickThinLargeGap Brc80, as the web-page tables carry.
const BRC80: [u8; 4] = [6, 0x12, 15, 0];

fn mark(text: &str, extra: &[u8]) -> ParaOut {
    let mut papx = vec![0x16, 0x24, 1];
    papx.extend([0x49, 0x66]);
    papx.extend(1i32.to_le_bytes());
    papx.extend(extra);
    let mut row = table::decode(&papx);
    row.cell_mark = true;
    ParaOut { para: Paragraph::with_text(text, CharProps::default()), end_cp: 0, row: Some(Box::new(row)) }
}

/// `sprmTDefTable` for `cells` 1-inch cells whose TC80s carry `sides` (top, left, bottom,
/// right; `None` = an all-zero Brc80, no border).
fn def_table(cells: usize, sides: [Option<[u8; 4]>; 4]) -> Vec<u8> {
    let mut body = vec![cells as u8];
    for i in 0..=cells {
        body.extend_from_slice(&((i as i16) * 1440).to_le_bytes());
    }
    for _ in 0..cells {
        body.extend([0u8; 4]); // TCGRF + wWidth
        for s in sides {
            body.extend(s.unwrap_or([0; 4]));
        }
    }
    let mut v = 0xD608u16.to_le_bytes().to_vec();
    v.extend_from_slice(&((body.len() + 1) as u16).to_le_bytes());
    v.extend_from_slice(&body);
    v
}

/// `sprmTCellBrcType` with one [top, left, bottom, right] entry per cell.
fn cell_brc_type(cells: &[[u8; 4]]) -> Vec<u8> {
    let mut op = vec![(cells.len() * 4) as u8];
    for c in cells {
        op.extend(c);
    }
    super::grpprl(&[(0xD662, &op)])
}

/// One table of one row of `cells` cells whose row-end TAP is `tap`.
fn table_of(cells: usize, tap: &[Vec<u8>]) -> Blocks {
    let mut end = TTP.to_vec();
    for part in tap {
        end.extend_from_slice(part);
    }
    let mut marks: Vec<ParaOut> = (0..cells).map(|i| mark(&format!("c{i}"), &[])).collect();
    marks.push(mark("", &end));
    table::assemble(marks)
}

fn the_table(blocks: &Blocks) -> &Table {
    let t: Vec<&Table> = blocks.iter().filter_map(|b| b.as_table()).collect();
    assert_eq!(t.len(), 1, "{blocks:?}");
    t[0]
}

/// Cell `c`'s [top, left, bottom, right] borders as read.
fn sides(t: &Table, c: usize) -> [Option<Border>; 4] {
    let b = t.rows[0].cells[c].props.borders.unwrap_or_default();
    [b.top, b.left, b.bottom, b.right]
}

/// The TC80 border with its style replaced.
fn styled(style: BorderStyle) -> Option<Border> {
    let b = crate::fmt::brc80(&BRC80).expect("brc80");
    Some(Border { style, ..b })
}

#[test]
fn outset_types_replace_the_tc80_line_style() {
    let tap = vec![def_table(2, [Some(BRC80); 4]), cell_brc_type(&[[0x1A; 4], [0x1A; 4]])];
    let blocks = table_of(2, &tap);
    let t = the_table(&blocks);
    for c in 0..2 {
        assert_eq!(sides(t, c), [styled(BorderStyle::Outset); 4], "cell {c}");
    }
}

#[test]
fn without_the_sprm_the_tc80_style_stays() {
    let blocks = table_of(2, &[def_table(2, [Some(BRC80); 4])]);
    let t = the_table(&blocks);
    assert_eq!(sides(t, 0), [styled(BorderStyle::ThickThinLargeGap); 4]);
}

#[test]
fn cells_past_the_operand_keep_their_style() {
    let tap = vec![def_table(3, [Some(BRC80); 4]), cell_brc_type(&[[0x1A; 4]])];
    let blocks = table_of(3, &tap);
    let t = the_table(&blocks);
    assert_eq!(sides(t, 0), [styled(BorderStyle::Outset); 4]);
    assert_eq!(sides(t, 1), [styled(BorderStyle::ThickThinLargeGap); 4]);
    assert_eq!(sides(t, 2), [styled(BorderStyle::ThickThinLargeGap); 4]);
}

#[test]
fn each_side_takes_its_own_type() {
    // top single (0x01), left inset (0x1B), bottom double (0x03), right outset (0x1A).
    let tap = vec![def_table(1, [Some(BRC80); 4]), cell_brc_type(&[[0x01, 0x1B, 0x03, 0x1A]])];
    let blocks = table_of(1, &tap);
    let t = the_table(&blocks);
    assert_eq!(sides(t, 0), [styled(BorderStyle::Single), styled(BorderStyle::Inset), styled(BorderStyle::Double), styled(BorderStyle::Outset)]);
}

#[test]
fn the_sprm_before_the_definition_still_applies() {
    // [MS-DOC] 2.6.3: sprmTCellBrcType is applied after sprmTDefTable whatever the grpprl order.
    let tap = vec![cell_brc_type(&[[0x1A; 4], [0x1A; 4]]), def_table(2, [Some(BRC80); 4])];
    let blocks = table_of(2, &tap);
    let t = the_table(&blocks);
    assert_eq!(sides(t, 1), [styled(BorderStyle::Outset); 4]);
}

#[test]
fn a_side_without_a_tc80_border_stays_without_one() {
    // As Word 97-2003 writes the web-page rows: the outer sides have no TC80 border and type 0x00.
    let tap = vec![def_table(1, [Some(BRC80), None, Some(BRC80), None]), cell_brc_type(&[[0x1A, 0x00, 0x1A, 0x00]])];
    let blocks = table_of(1, &tap);
    let t = the_table(&blocks);
    let s = sides(t, 0);
    assert_eq!(s[0], styled(BorderStyle::Outset));
    assert!(s[1].is_none_or(|b| b.style == BorderStyle::None), "left {:?}", s[1]);
    assert_eq!(s[2], styled(BorderStyle::Outset));
    assert!(s[3].is_none_or(|b| b.style == BorderStyle::None), "right {:?}", s[3]);
}

#[test]
fn a_zero_type_over_a_tc80_border_removes_it() {
    // BrcType 0x00 is "no border" ([MS-DOC] 2.9.22).
    let tap = vec![def_table(1, [Some(BRC80); 4]), cell_brc_type(&[[0x00, 0x1A, 0x1A, 0x1A]])];
    let blocks = table_of(1, &tap);
    let t = the_table(&blocks);
    let s = sides(t, 0);
    assert!(s[0].is_none_or(|b| b.style == BorderStyle::None), "top {:?}", s[0]);
    assert_eq!(s[1], styled(BorderStyle::Outset));
}

#[test]
fn a_truncated_or_odd_operand_changes_nothing_and_never_panics() {
    for op in [vec![], vec![4u8], vec![4, 0x1A, 0x1A], vec![3, 0x1A, 0x1A, 0x1A], vec![0xFF, 0x1A]] {
        let tap = vec![def_table(1, [Some(BRC80); 4]), super::grpprl(&[(0xD662, &op)])];
        let blocks = table_of(1, &tap);
        let t = the_table(&blocks);
        assert_eq!(sides(t, 0), [styled(BorderStyle::ThickThinLargeGap); 4], "operand {op:?}");
    }
}
