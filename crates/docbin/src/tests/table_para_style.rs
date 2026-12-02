//! A `.doc` table row whose `sprmTIstd` (0x563A) names a paragraph style (stk 1) rather than a table
//! style: Word gives the paragraphs in the row's cells that style when they are plain Normal (istd 0),
//! so a "Body Text" with 6 pt after spaces every cell paragraph by 6 pt. The table itself still has no
//! table style.

use wordcraft_doc::Document;

use super::{StructSpec, grpprl, read, std_bytes, struct_doc_styled, structured_spec, t_def_table};

const T_ISTD: u16 = 0x563A;
const P_DYA_AFTER: u16 = 0xA414;

/// Slot 0 Normal, slot 1 paragraph style "Body Text" (6 pt after), slot 2 paragraph style "Plain"
/// (nothing). A 2 x 2 table ("a", "b" / "c", "d") whose cell paragraphs have istd `cell_istd` and
/// whose row-end TAPs carry `row_tap`, then a tail paragraph (istd 0).
fn doc(cell_istd: u16, row_tap: &[u8]) -> Document {
    let styles = vec![
        std_bytes(1, 0x0FFF, "Normal", &[], &[]),
        std_bytes(1, 0, "Body Text", &grpprl(&[(P_DYA_AFTER, &120u16.to_le_bytes())]), &[]),
        std_bytes(1, 0, "Plain", &[], &[]),
    ];
    let text = "a\u{7}b\u{7}c\u{7}d\u{7}tail\r";
    let in_tbl = grpprl(&[(0x2416, &[0x01])]);
    let end = [grpprl(&[(0x2416, &[0x01]), (0x2417, &[0x01])]), t_def_table(&[0, 2880, 5760]), row_tap.to_vec()].concat();
    let spec = StructSpec {
        text,
        papx_entries: vec![
            (0, cell_istd, in_tbl.clone()),
            (2, cell_istd, end.clone()),
            (4, cell_istd, in_tbl),
            (6, cell_istd, end),
            (8, 0, Vec::new()),
        ],
        ..structured_spec(text, text.chars().count() as u32)
    };
    read(&struct_doc_styled(&spec, &styles)).expect("opens")
}

fn table(d: &Document) -> &wordcraft_doc::table::Table {
    d.body.iter().find_map(|b| b.as_table()).expect("table")
}

/// (style name, resolved space after) of the first paragraph of each cell, row by row.
fn cells(d: &Document) -> Vec<(String, f32)> {
    table(d)
        .rows
        .iter()
        .flat_map(|r| r.cells.iter())
        .map(|c| {
            let p = c.blocks.iter().find_map(|b| b.as_para()).expect("cell paragraph");
            let name = p
                .props
                .style
                .as_deref()
                .and_then(|id| d.styles.styles.iter().find(|s| s.id == id))
                .map(|s| s.name.clone())
                .unwrap_or_default();
            (name, d.styles.resolve_para(&p.props).space_after)
        })
        .collect()
}

fn tail_space_after(d: &Document) -> f32 {
    let p = d.body.iter().filter_map(|b| b.as_para()).next_back().expect("tail paragraph");
    d.styles.resolve_para(&p.props).space_after
}

fn row_names(istd: u16) -> Vec<u8> {
    grpprl(&[(T_ISTD, &istd.to_le_bytes())])
}

#[test]
fn normal_cell_paragraphs_take_the_paragraph_style_the_row_names() {
    let d = doc(0, &row_names(1));
    let got = cells(&d);
    assert_eq!(got.len(), 4, "{got:?}");
    for (name, after) in &got {
        assert_eq!(name, "Body Text", "{got:?}");
        assert!((after - 6.0).abs() < 0.01, "{got:?}");
    }
    assert!(tail_space_after(&d).abs() < 0.01);
}

#[test]
fn the_table_still_has_no_table_style() {
    let d = doc(0, &row_names(1));
    assert_eq!(table(&d).props.style, None);
}

#[test]
fn without_a_style_reference_cell_paragraphs_have_no_space_after() {
    let d = doc(0, &[]);
    for (_, after) in cells(&d) {
        assert!(after.abs() < 0.01);
    }
    assert!(tail_space_after(&d).abs() < 0.01);
}

#[test]
fn a_cell_paragraph_with_its_own_style_keeps_it() {
    let d = doc(2, &row_names(1));
    let got = cells(&d);
    for (name, after) in &got {
        assert_eq!(name, "Plain", "{got:?}");
        assert!(after.abs() < 0.01, "{got:?}");
    }
    assert!(tail_space_after(&d).abs() < 0.01);
}
