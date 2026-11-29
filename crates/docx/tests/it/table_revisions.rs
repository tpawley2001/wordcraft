//! Tracked table structure changes survive a DOCX round trip (open, save): a row inserted with
//! tracking (`w:trPr/w:ins`, ECMA-376 Part 1 §17.13.5.17), a cell inserted or deleted
//! (`w:tcPr/w:cellIns` §17.13.5.2, `w:tcPr/w:cellDel` §17.13.5.1), a tracked vertical merge or
//! split (`w:tcPr/w:cellMerge` §17.13.5.3; storytold/wordcraft#7207) and a change to a row's table
//! property exceptions (`w:tblPrExChange` §17.13.5.35). Each keeps its author and date. Fixtures
//! are hand-written from the spec; assertions look only at the edited element.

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

fn round_trip(body: &str) -> String {
    let d = wordcraft_docx::read(&docx(body)).unwrap();
    document_xml(&wordcraft_docx::write(&d).unwrap())
}

fn cell(tcpr_extra: &str, text: &str) -> String {
    format!(r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>{tcpr_extra}</w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#)
}

fn table(rows: &str) -> String {
    format!(r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>{rows}</w:tbl><w:p/>"#)
}

/// The `w:tcPr` (or `w:trPr`) element holding `text`'s cell (or row), from its start tag to its end tag.
fn element_before<'a>(xml: &'a str, tag: &str, text: &str) -> &'a str {
    let at = xml.find(&format!(">{text}</w:t>")).unwrap_or_else(|| panic!("{text} missing: {xml}"));
    let open = xml[..at].rfind(&format!("<{tag}>")).unwrap_or_else(|| panic!("no {tag} before {text}: {xml}"));
    let close = xml[open..].find(&format!("</{tag}>")).map(|c| open + c + tag.len() + 3).unwrap();
    &xml[open..close]
}

#[test]
fn a_tracked_row_insertion_is_kept() {
    let ins = r#"<w:ins w:id="3" w:author="Ann" w:date="2026-01-02T03:04:00Z"/>"#;
    let rows = format!("<w:tr>{}{}</w:tr><w:tr><w:trPr>{ins}</w:trPr>{}{}</w:tr>", cell("", "A1"), cell("", "A2"), cell("", "B1"), cell("", "B2"));
    let xml = round_trip(&table(&rows));
    let trpr = element_before(&xml, "w:trPr", "B1");
    assert!(trpr.contains("<w:ins ") && trpr.contains(r#"w:author="Ann""#) && trpr.contains(r#"w:date="2026-01-02T03:04:00Z""#), "{trpr}");
    // The first row isn't marked.
    assert_eq!(xml.matches("<w:ins ").count(), 1, "{xml}");
}

#[test]
fn tracked_cell_insertions_and_deletions_are_kept() {
    let ins = r#"<w:cellIns w:id="4" w:author="Ann" w:date="2026-01-02T03:04:00Z"/>"#;
    let del = r#"<w:cellDel w:id="5" w:author="Bob" w:date="2026-02-03T04:05:00Z"/>"#;
    let rows = format!("<w:tr>{}{}</w:tr>", cell(ins, "I"), cell(del, "D"));
    let xml = round_trip(&table(&rows));
    let a = element_before(&xml, "w:tcPr", "I");
    assert!(a.contains("<w:cellIns ") && a.contains(r#"w:author="Ann""#) && a.contains(r#"w:date="2026-01-02T03:04:00Z""#), "{a}");
    assert!(!a.contains("<w:cellDel"), "{a}");
    let b = element_before(&xml, "w:tcPr", "D");
    assert!(b.contains("<w:cellDel ") && b.contains(r#"w:author="Bob""#) && b.contains(r#"w:date="2026-02-03T04:05:00Z""#), "{b}");
    assert!(!b.contains("<w:cellIns"), "{b}");
}

#[test]
fn a_tracked_vertical_split_is_kept() {
    // storytold/wordcraft#7207: a 2 x 2 table, the bottom-right cell records the split of a
    // cell that was merged with the one above.
    let merge = r#"<w:cellMerge w:id="9" w:author="Reviewer" w:date="2020-03-01T12:00:00Z" w:vMergeOrig="cont"/>"#;
    let rows = format!("<w:tr>{}{}</w:tr><w:tr>{}{}</w:tr>", cell("", "A1"), cell("", "A2"), cell("", "B1"), cell(merge, "B2"));
    let xml = round_trip(&table(&rows));
    let tcpr = element_before(&xml, "w:tcPr", "B2");
    assert!(tcpr.contains("<w:cellMerge "), "{tcpr}");
    assert!(tcpr.contains(r#"w:author="Reviewer""#) && tcpr.contains(r#"w:date="2020-03-01T12:00:00Z""#), "{tcpr}");
    assert!(tcpr.contains(r#"w:vMergeOrig="cont""#), "{tcpr}");
    assert_eq!(xml.matches("<w:cellMerge ").count(), 1, "{xml}");
}

#[test]
fn a_tracked_vertical_merge_keeps_both_states() {
    let merge = r#"<w:cellMerge w:id="10" w:author="Ann" w:date="2026-01-02T03:04:00Z" w:vMerge="cont" w:vMergeOrig="rest"/>"#;
    let rows = format!("<w:tr>{}{}</w:tr><w:tr>{}{}</w:tr>", cell("", "A1"), cell("", "A2"), cell(merge, "B1"), cell("", "B2"));
    let xml = round_trip(&table(&rows));
    let tcpr = element_before(&xml, "w:tcPr", "B1");
    assert!(tcpr.contains(r#"w:vMerge="cont""#) && tcpr.contains(r#"w:vMergeOrig="rest""#), "{tcpr}");
}

#[test]
fn a_table_exception_change_keeps_its_old_width_and_author() {
    let ex = r#"<w:tblPrEx><w:tblW w:w="5000" w:type="dxa"/><w:tblPrExChange w:id="11" w:author="Cy" w:date="2026-03-04T05:06:00Z"><w:tblPrEx><w:tblW w:w="1440" w:type="dxa"/></w:tblPrEx></w:tblPrExChange></w:tblPrEx>"#;
    let rows = format!("<w:tr>{}{}</w:tr><w:tr>{ex}{}{}</w:tr>", cell("", "A1"), cell("", "A2"), cell("", "B1"), cell("", "B2"));
    let xml = round_trip(&table(&rows));
    let at = xml.find("<w:tblPrExChange ").unwrap_or_else(|| panic!("tblPrExChange lost: {xml}"));
    let end = xml[at..].find("</w:tblPrExChange>").map(|e| at + e).unwrap();
    let change = &xml[at..end];
    assert!(change.contains(r#"w:author="Cy""#) && change.contains(r#"w:date="2026-03-04T05:06:00Z""#), "{change}");
    assert!(change.contains(r#"w:w="1440""#), "{change}");
}
