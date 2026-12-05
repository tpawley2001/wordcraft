//! Before Word 2013 layout (compatibility modes 11, 12 and 14) a top-level table stands out by its
//! first cell's own left margin (`w:tcMar`, else the table's `w:tblCellMar`), not the table's
//! default margin, so the first cell's text is at the left margin plus the table's indent
//! (`w:tblInd`, or the indent the reader gives a table with no Normal Table behind it) whatever
//! the two margins (#6973). Mode 15 is unchanged. Every expected x below is where Microsoft 365
//! Word's PDF put the first cell's text (75.984, 80.064 and 72.024 pt, glyph side bearing
//! included), from hand-written files: Letter, 72 pt left margin, no styles part, a fixed table of
//! two 4000-twip columns. A save to DOCX and back keeps the text where it was, and so does a
//! table as the `.doc` reader builds it.

use std::sync::Arc;

use wordcraft_doc::{Block, Document, Paragraph, Table};
use wordcraft_layout::{LayoutCache, LayoutOptions, Placed};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// (case, the first cell's own left margin, the table's left cell margin, its indent, all in
/// twips; Word's first-cell text x in points).
type Case = (&'static str, Option<u32>, u32, Option<u32>, f32);

const CASES: [Case; 13] = [
    ("A", Some(80), 0, None, 76.0),
    ("C", None, 80, None, 76.0),
    ("D", Some(160), 0, None, 80.0),
    ("E", Some(80), 40, None, 76.0),
    ("F", Some(0), 80, None, 72.0),
    ("M", None, 0, None, 72.0),
    ("N", Some(160), 80, None, 80.0),
    ("G", None, 80, Some(80), 76.0),
    ("H", Some(160), 0, Some(80), 76.0),
    ("I", Some(0), 80, Some(80), 76.0),
    ("J", Some(80), 0, Some(0), 72.0),
    ("K", Some(80), 40, Some(200), 82.0),
    ("L", None, 80, Some(0), 72.0),
];

/// A Flat OPC package of one case's table in compatibility mode `mode`, with no styles part.
fn flat_opc(mode: u32, (tag, cell_mar, tbl_mar, ind, _): Case) -> String {
    let tc_mar = cell_mar.map(|l| format!(r#"<w:tcMar><w:left w:w="{l}" w:type="dxa"/></w:tcMar>"#)).unwrap_or_default();
    let cell =
        |t: &str| format!(r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/>{tc_mar}</w:tcPr><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>"#);
    let tbl_ind = ind.map(|i| format!(r#"<w:tblInd w:w="{i}" w:type="dxa"/>"#)).unwrap_or_default();
    let tbl = format!(
        r#"<w:p><w:r><w:t>MARK{tag}</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblW w:w="8000" w:type="dxa"/>{tbl_ind}<w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="{tbl_mar}" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="4000"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl><w:p/>"#,
        cell(&format!("CELL{tag}")),
        cell("right")
    );
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<pkg:package xmlns:pkg="http://schemas.microsoft.com/office/2006/xmlPackage">
  <pkg:part pkg:name="/_rels/.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml">
    <pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/_rels/document.xml.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml">
    <pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/document.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml">
    <pkg:xmlData><w:document xmlns:w="{W}"><w:body>{tbl}{sect}</w:body></w:document></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/settings.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml">
    <pkg:xmlData><w:settings xmlns:w="{W}"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{mode}"/></w:compat></w:settings></pkg:xmlData>
  </pkg:part>
</pkg:package>"#
    )
}

fn open(mode: u32, case: Case) -> Document {
    let d = wordcraft_docx::read_xml(flat_opc(mode, case).as_bytes()).expect("flat OPC reads");
    assert_eq!(d.settings.compat_mode, mode, "case {}", case.0);
    d
}

/// x of the first cell's text: the leftmost line in the table.
fn first_cell_text_x(d: &Document) -> f32 {
    let l = wordcraft_layout::layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    l.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Placed::Lines { para, x, path, .. } if path.0.len() > 1 => Some(x + para.lines[0].cl_left(para.lines[0].c0).unwrap_or(0.0)),
            _ => None,
        })
        .reduce(f32::min)
        .expect("the table has lines")
}

fn check(mode: u32, case: Case) {
    let x = first_cell_text_x(&open(mode, case));
    assert!((x - case.4).abs() <= 0.2, "mode {mode}, case {}: text at {x}, Word at {}", case.0, case.4);
}

#[test]
fn before_word_2013_the_first_cells_own_margin_places_the_table() {
    for case in CASES {
        check(11, case);
    }
    // Modes 12 and 14 measured the same in Word.
    for mode in [12, 14] {
        for tag in ["D", "H", "K"] {
            check(mode, CASES.into_iter().find(|c| c.0 == tag).expect("a case"));
        }
    }
}

#[test]
fn word_2013_layout_is_unchanged() {
    // Mode 15 in Word: A 76, C 76, D 80, E 76, F 72 (and B, A with an 80-twip indent, 80).
    for tag in ["A", "C", "D", "E", "F"] {
        check(15, CASES.into_iter().find(|c| c.0 == tag).expect("a case"));
    }
    check(15, ("B", Some(80), 0, Some(80), 80.0));
}

#[test]
fn a_docx_save_keeps_the_first_cells_text_where_it_was() {
    for case in CASES {
        let d = open(11, case);
        let before = first_cell_text_x(&d);
        let bytes = crate::io::save_bytes("t.docx", &d).expect("saves");
        let back = crate::io::open_bytes("t.docx", &bytes).expect("reopens");
        assert_eq!(back.settings.compat_mode, 11, "case {}", case.0);
        let after = first_cell_text_x(&back);
        assert!((after - before).abs() < 0.01, "case {}: {before} before the save, {after} after", case.0);
    }
}

/// A `.doc` row whose first cell edge is 36 pt in (`rgdxaCenter[0]`), with a 5.4 pt default left
/// margin (the gap half) and a 9 pt left padding of the first cell's own: the reader makes the
/// indent the edge plus that cell's margin, so the edge is where Word draws it, at the margin plus
/// 36 pt, and the text 9 pt in from it. A save to DOCX and back keeps that.
#[test]
fn a_doc_table_with_its_own_first_cell_padding_keeps_its_text_through_docx() {
    let mut t = Table::new(1, 2, 288.0);
    t.props.style = None;
    t.props.indent = Some(36.0 + 9.0);
    t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
    t.rows[0].cells[0].props.partial_margins = Some([None, Some(9.0), None, None]);
    for (i, c) in t.rows[0].cells.iter_mut().enumerate() {
        c.blocks = vec![wordcraft_doc::para_block(Paragraph::with_text(if i == 0 { "Left" } else { "Right" }, Default::default()))];
    }
    let mut d = Document::new();
    d.settings.compat_mode = wordcraft_doc::WORD2003_COMPAT_MODE;
    d.body = vec![Arc::new(Block::Table(t)), wordcraft_doc::para_block(Paragraph::default())];
    let margin = d.last_section.margin_left;
    let before = first_cell_text_x(&d);
    assert!((before - (margin + 45.0)).abs() < 0.01, "{before}");
    let bytes = crate::io::save_bytes("t.docx", &d).expect("saves");
    let back = crate::io::open_bytes("t.docx", &bytes).expect("reopens");
    let after = first_cell_text_x(&back);
    assert!((after - before).abs() < 0.01, "{before} before the save, {after} after");
}
