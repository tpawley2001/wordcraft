//! A tracked change of a table's column widths (`w:tblGridChange`, ECMA-376 Part 1 §17.13.5.33):
//! the grid before the change, kept inside `w:tblGrid` after the current `w:gridCol`s.
use std::io::Read;

use super::fixtures::docx;

fn table(change: &str) -> String {
    format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblPrChange w:id="4" w:author="A" w:date="2026-01-01T00:00:00Z"><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr></w:tblPrChange></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="6027"/>{change}</w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="6027" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#
    )
}

const CHANGE: &str = r#"<w:tblGridChange w:id="5"><w:tblGrid><w:gridCol w:w="4513"/><w:gridCol w:w="4514"/></w:tblGrid></w:tblGridChange>"#;

fn saved_document(body: &str) -> String {
    let d = wordcraft_docx::read(&docx(body, &[], &[])).unwrap();
    let bytes = wordcraft_docx::write(&d).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

/// The text of the saved `w:tblGrid` element.
fn grid(xml: &str) -> &str {
    let a = xml.find("<w:tblGrid>").expect("a tblGrid");
    let rest = &xml[a..];
    // The outer grid ends at the last `</w:tblGrid>` before the first row.
    let row = rest.find("<w:tr").unwrap_or(rest.len());
    let end = rest[..row].rfind("</w:tblGrid>").expect("tblGrid closed") + "</w:tblGrid>".len();
    &rest[..end]
}

fn cols(xml: &str) -> Vec<String> {
    xml.split("<w:gridCol ").skip(1).filter_map(|s| s.split("w:w=\"").nth(1)?.split('"').next().map(str::to_string)).collect()
}

#[test]
fn a_tracked_grid_change_is_kept_on_save() {
    let xml = saved_document(&table(CHANGE));
    let g = grid(&xml);
    let at = g.find("<w:tblGridChange ").unwrap_or_else(|| panic!("tblGridChange written: {g}"));
    let (current, old) = g.split_at(at);
    assert_eq!(cols(current), ["3000", "6027"], "the current grid first: {g}");
    assert!(old.starts_with("<w:tblGridChange w:id=\""), "{old}");
    assert!(old.contains("<w:tblGrid>"), "the old grid is a nested tblGrid: {old}");
    assert_eq!(cols(old), ["4513", "4514"], "the old widths: {old}");
}

#[test]
fn a_tracked_grid_change_survives_two_round_trips_with_a_unique_id() {
    let once = saved_document(&table(CHANGE));
    let d = wordcraft_docx::read(&docx(&once[once.find("<w:body>").unwrap() + 8..once.rfind("</w:body>").unwrap()], &[], &[])).unwrap();
    let bytes = wordcraft_docx::write(&d).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut twice = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut twice).unwrap();
    let g = grid(&twice);
    assert_eq!(g.matches("<w:tblGridChange ").count(), 1, "{g}");
    let ids: Vec<&str> = twice.split(" w:id=\"").skip(1).filter_map(|s| s.split('"').next()).collect();
    let gid = g.split("<w:tblGridChange w:id=\"").nth(1).and_then(|s| s.split('"').next()).unwrap();
    assert_eq!(ids.iter().filter(|i| **i == gid).count(), 1, "the grid change's w:id is unique: {ids:?}");
}

#[test]
fn an_empty_or_absent_grid_change_writes_nothing() {
    for change in ["", r#"<w:tblGridChange w:id="5"><w:tblGrid/></w:tblGridChange>"#, r#"<w:tblGridChange w:id="5"/>"#] {
        let xml = saved_document(&table(change));
        let g = grid(&xml);
        assert!(!g.contains("tblGridChange"), "{change:?} -> {g}");
        assert_eq!(cols(g), ["3000", "6027"]);
    }
}
