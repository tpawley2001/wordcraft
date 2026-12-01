//! A Normal Table style that isn't flagged default (as the .doc reader makes it, id "Table Normal")
//! is written as the default table style (ECMA-376 Part 1 §17.7.4.17 `w:default`), as Word writes
//! it, so a mode-11 table keeps its place through a save. Hand-written fixtures.

use std::io::Read;
use std::sync::Arc;

use super::fixtures::docx;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn styles_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name("word/styles.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

fn first_table(d: &wordcraft_doc::Document) -> wordcraft_doc::Table {
    d.body.iter().find_map(|b| b.as_table()).unwrap().clone()
}

/// A mode-11 file whose Normal Table (108 tw left and right) is flagged default, with one unstyled
/// table; then the flag is taken off and the id made "Table Normal", as a .doc opens.
fn doc_like() -> wordcraft_doc::Document {
    let styles = format!(
        r#"<w:styles {W_NS}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Table Normal"/><w:tblPr><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style></w:styles>"#
    );
    let settings = format!(
        r#"<w:settings {W_NS}><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="11"/></w:compat></w:settings>"#
    );
    let body = r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblCellMar><w:left w:w="108" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#;
    let rels = [("rId1", "settings", "settings.xml"), ("rId2", "styles", "styles.xml")];
    let parts = [("word/settings.xml", settings.as_str()), ("word/styles.xml", styles.as_str())];
    let mut d = wordcraft_docx::read(&docx(body, &rels, &parts)).unwrap();
    assert_eq!(d.settings.compat_mode, 11);
    let sheet = Arc::make_mut(&mut d.styles);
    for s in sheet.styles.iter_mut().filter(|s| s.is_normal_table()) {
        s.id = "Table Normal".into();
        s.default = false;
    }
    d
}

#[test]
fn an_unflagged_normal_table_is_saved_as_the_default_table_style() {
    let saved = wordcraft_docx::write(&doc_like()).unwrap();
    let xml = styles_xml(&saved);
    // The opening tag of the saved Normal Table, whatever id the writer gives it.
    let at = xml.find("<w:name w:val=\"Table Normal\"/>").or_else(|| xml.find("<w:name w:val=\"Normal Table\"/>")).unwrap_or_else(|| panic!("{xml}"));
    let start = xml[..at].rfind("<w:style ").unwrap();
    let open = &xml[start..start + xml[start..].find('>').unwrap()];
    assert!(open.contains(r#"w:type="table""#), "{open}");
    assert!(open.contains(r#"w:default="1""#), "Normal Table not flagged default: {xml}");
    let flagged_tables = xml.split("<w:style ").filter(|s| {
        let tag = &s[..s.find('>').unwrap_or(s.len())];
        tag.contains(r#"w:type="table""#) && tag.contains(r#"w:default="1""#)
    });
    assert_eq!(flagged_tables.count(), 1, "one default table style: {xml}");
}

#[test]
fn a_mode_11_table_keeps_its_place_through_a_save() {
    let d = doc_like();
    let before = first_table(&d);
    let again = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    let after = first_table(&again);
    assert_eq!(after.props.indent, before.props.indent);
    assert_eq!(after.props.cell_margins, before.props.cell_margins);
}
