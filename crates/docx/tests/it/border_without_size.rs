//! A paragraph, character or page border without `w:sz` (ECMA-376 Part 1 §17.3.4 `CT_Border`) is
//! width 0, like `w:sz="0"`, as Word reads it: drawn at its thinnest line and taking no room
//! (storytold/wordcraft#5065). Table and cell borders keep their 1/2 pt reading here. Fixtures are
//! hand-written.

use std::io::{Read, Write};

fn docx(body: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())] {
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

/// One paragraph with a bottom border, a run with a character border and a page border, each
/// with size attribute `sz` (`""` for none).
fn body(sz: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" {sz} w:space="1" w:color="000000"/></w:pBdr></w:pPr><w:r><w:rPr><w:bdr w:val="single" {sz} w:space="0" w:color="000000"/></w:rPr><w:t>A</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:pgBorders><w:top w:val="single" {sz} w:space="24" w:color="000000"/></w:pgBorders></w:sectPr>"#
    )
}

/// The widths read for the paragraph's bottom border, the run's border and the page's top border.
fn widths(d: &wordcraft_doc::Document) -> [Option<f32>; 3] {
    let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
    [
        p.props.borders.and_then(|b| b.bottom).map(|b| b.width),
        p.runs.first().and_then(|r| r.props.border).map(|b| b.width),
        d.last_section.page_borders.and_then(|b| b.top).map(|b| b.width),
    ]
}

#[test]
fn a_border_without_a_size_is_width_0() {
    let cases = [("", 0.0), (r#"w:sz="0""#, 0.0), (r#"w:sz="1""#, 0.125), (r#"w:sz="2""#, 0.25), (r#"w:sz="4""#, 0.5)];
    for (sz, want) in cases {
        let d = wordcraft_docx::read(&docx(&body(sz))).unwrap();
        assert_eq!(widths(&d), [Some(want); 3], "paragraph, character and page border with {sz:?}");
    }
}

#[test]
fn a_width_0_border_round_trips_as_size_0() {
    let d = wordcraft_docx::read(&docx(&body(""))).unwrap();
    let xml = document_xml(&wordcraft_docx::write(&d).unwrap());
    let p_bdr = xml.split("<w:pBdr>").nth(1).and_then(|s| s.split("</w:pBdr>").next()).unwrap_or_default();
    assert!(p_bdr.contains(r#"w:sz="0""#), "paragraph border saved with w:sz=\"0\": {xml}");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(widths(&back), [Some(0.0); 3], "{xml}");
}

/// A width-0 paragraph border is still a border Word draws, so resolving keeps it (it takes no
/// room beyond its `w:space`).
#[test]
fn a_width_0_paragraph_border_survives_resolving() {
    for sz in ["", r#"w:sz="0""#] {
        let d = wordcraft_docx::read(&docx(&body(sz))).unwrap();
        let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
        let r = d.styles.resolve_para(&p.props);
        let bottom = r.borders.and_then(|b| b.bottom);
        assert_eq!(bottom.map(|b| b.width), Some(0.0), "resolved bottom border with {sz:?}");
    }
}

/// Guard: table and cell borders without `w:sz` keep their 1/2 pt reading (upstream #5764 owns
/// that half).
#[test]
fn a_table_border_without_a_size_stays_half_a_point() {
    let tbl = r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders><w:top w:val="single" w:space="0" w:color="000000"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/><w:tcBorders><w:bottom w:val="single" w:space="0" w:color="000000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#;
    let d = wordcraft_docx::read(&docx(tbl)).unwrap();
    let t = d.body.iter().find_map(|b| match &**b {
        wordcraft_doc::Block::Table(t) => Some(t),
        _ => None,
    });
    let t = t.unwrap();
    assert_eq!(t.props.borders.and_then(|b| b.top).map(|b| b.width), Some(0.5));
    assert_eq!(t.rows[0].cells[0].props.borders.and_then(|b| b.bottom).map(|b| b.width), Some(0.5));
}
