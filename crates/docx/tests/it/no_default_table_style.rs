//! A file with no default table style (ECMA-376 Part 1 §17.7.4.17 `w:default` on a `w:type="table"`
//! style) gives its tables no cell margins, as Word lays them out: the 0.08" default comes from
//! Word's Normal Table style, not from the format (upstream fixed in storytold/craft-libs#1278).
//! Fixtures are hand-written.

use std::io::{Read, Write};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn package(body: &str, styles: Option<&str>) -> Vec<u8> {
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let doc = format!(r#"<?xml version="1.0"?><w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#);
    let styles = styles.map(|s| format!(r#"<?xml version="1.0"?><w:styles xmlns:w="{W}">{s}</w:styles>"#));
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut parts: Vec<(&str, &[u8])> = vec![("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())];
    if let Some(s) = &styles {
        parts.push(("word/_rels/document.xml.rels", rels.as_bytes()));
        parts.push(("word/styles.xml", s.as_bytes()));
    }
    for (name, bytes) in parts {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn document_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

/// A one-cell table with table properties `tbl_pr` (inside `w:tblPr`).
fn table(tbl_pr: &str) -> String {
    format!(
        r#"<w:tbl><w:tblPr>{tbl_pr}<w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#
    )
}

fn margins(bytes: &[u8]) -> Option<[f32; 4]> {
    let d = wordcraft_docx::read(bytes).unwrap();
    first_table_margins(&d)
}

fn first_table_margins(d: &wordcraft_doc::Document) -> Option<[f32; 4]> {
    d.body
        .iter()
        .find_map(|b| match &**b {
            wordcraft_doc::Block::Table(t) => Some(t.props.cell_margins),
            _ => None,
        })
        .unwrap()
}

const PARA_DEFAULT: &str = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#;
const TABLE_NORMAL: &str = r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#;
const GRID: &str = r#"<w:style w:type="table" w:styleId="Grid"><w:name w:val="Grid"/><w:tblPr><w:tblCellMar><w:left w:w="72" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#;

#[test]
fn no_styles_part_means_no_cell_margins() {
    assert_eq!(margins(&package(&table(""), None)), Some([0.0; 4]));
}

#[test]
fn a_styles_part_without_a_default_table_style_means_no_cell_margins() {
    assert_eq!(margins(&package(&table(""), Some(PARA_DEFAULT))), Some([0.0; 4]));
}

#[test]
fn words_normal_table_keeps_the_style_margins() {
    let styles = format!("{PARA_DEFAULT}{TABLE_NORMAL}");
    assert_eq!(margins(&package(&table(""), Some(&styles))), None);
}

#[test]
fn a_table_style_with_margins_keeps_them_without_a_default_table_style() {
    let styles = format!("{PARA_DEFAULT}{GRID}");
    assert_eq!(margins(&package(&table(r#"<w:tblStyle w:val="Grid"/>"#), Some(&styles))), None);
}

#[test]
fn a_table_that_sets_one_side_keeps_it_and_the_rest_are_0() {
    let tbl_pr = r#"<w:tblCellMar><w:right w:w="108" w:type="dxa"/></w:tblCellMar>"#;
    assert_eq!(margins(&package(&table(tbl_pr), None)), Some([0.0, 0.0, 0.0, 5.4]));
}

#[test]
fn the_zero_margins_survive_a_save() {
    let d = wordcraft_docx::read(&package(&table(""), None)).unwrap();
    let saved = wordcraft_docx::write(&d).unwrap();
    let xml = document_xml(&saved);
    assert!(xml.contains("<w:tblCellMar>"), "zero margins written as the table's own: {xml}");
    assert_eq!(margins(&saved), Some([0.0; 4]), "{xml}");
}
