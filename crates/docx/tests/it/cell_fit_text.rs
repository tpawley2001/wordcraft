//! A table cell's Fit text setting (`w:tcFitText`, ISO/IEC 29500-1 §17.4.67, on/off in `w:tcPr`) is read and
//! saved again, once, in its schema place (after `w:textDirection`, before `w:vAlign`). Fixtures are
//! hand-written from the spec.

use std::io::{Read, Write};

fn docx(body: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in [("_rels/.rels", root.to_string()), ("word/document.xml", doc)] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn document_xml(saved: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

/// One row of cells, each with `tcPr` inner XML from `cells`.
fn table(cells: &[&str]) -> String {
    let grid: String = cells.iter().map(|_| r#"<w:gridCol w:w="2000"/>"#).collect();
    let tcs: String = cells
        .iter()
        .enumerate()
        .map(|(i, pr)| format!(r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>{pr}</w:tcPr><w:p><w:r><w:t>c{i}</w:t></w:r></w:p></w:tc>"#))
        .collect();
    format!(r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>{tcs}</w:tr></w:tbl><w:p/>"#)
}

fn round_trip(body: &str) -> String {
    let d = wordcraft_docx::read(&docx(body)).unwrap();
    let once = wordcraft_docx::write(&d).unwrap();
    // A second open/save must keep it too.
    let twice = wordcraft_docx::write(&wordcraft_docx::read(&once).unwrap()).unwrap();
    let (a, b) = (document_xml(&once), document_xml(&twice));
    assert_eq!(a.matches("w:tcFitText").count(), b.matches("w:tcFitText").count(), "second save differs:\n{a}\n{b}");
    a
}

#[test]
fn cell_fit_text_is_kept_on_save() {
    let xml = round_trip(&table(&[r#"<w:tcFitText/>"#, ""]));
    assert_eq!(xml.matches("<w:tcFitText").count(), 1, "only the first cell has it: {xml}");
}

#[test]
fn cell_fit_text_on_off_values() {
    // val: none / 1 / true / on = on; 0 / false / off = off (ST_OnOff).
    let on = [r#"<w:tcFitText w:val="1"/>"#, r#"<w:tcFitText w:val="true"/>"#, r#"<w:tcFitText w:val="on"/>"#];
    let off = [r#"<w:tcFitText w:val="0"/>"#, r#"<w:tcFitText w:val="false"/>"#, r#"<w:tcFitText w:val="off"/>"#];
    let mut cells: Vec<&str> = on.to_vec();
    cells.extend(off);
    let xml = round_trip(&table(&cells));
    assert_eq!(xml.matches("<w:tcFitText").count(), 3, "{xml}");
    assert!(!xml.contains(r#"w:tcFitText w:val="0""#) && !xml.contains(r#"w:tcFitText w:val="false""#), "{xml}");
}

#[test]
fn cell_fit_text_is_written_in_schema_order() {
    let pr = r#"<w:noWrap/><w:textDirection w:val="btLr"/><w:tcFitText/><w:vAlign w:val="center"/><w:hideMark/>"#;
    let xml = round_trip(&table(&[pr]));
    let pos = |tag: &str| xml.find(tag).unwrap_or_else(|| panic!("{tag} missing: {xml}"));
    assert!(pos("<w:noWrap") < pos("<w:textDirection"), "{xml}");
    assert!(pos("<w:textDirection") < pos("<w:tcFitText"), "{xml}");
    assert!(pos("<w:tcFitText") < pos("<w:vAlign"), "{xml}");
    assert!(pos("<w:vAlign") < pos("<w:hideMark"), "{xml}");
}

#[test]
fn cell_without_fit_text_writes_none() {
    let xml = round_trip(&table(&["", r#"<w:noWrap/>"#]));
    assert!(!xml.contains("tcFitText"), "{xml}");
}
