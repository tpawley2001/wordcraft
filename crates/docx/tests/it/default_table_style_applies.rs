//! A table without `w:tblStyle` takes the document's default table style (ECMA-376 Part 1
//! §17.7.4.17 `w:default` on a `w:type="table"` style), as Word formats it, unless that default is
//! named Normal Table (any ASCII case) or exactly Table Normal: then Word gives the table nothing
//! from it (measured in Microsoft 365 Word). Fixtures are hand-written.

use std::io::Write;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn package(body: &str, styles: &str) -> Vec<u8> {
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let doc = format!(r#"<?xml version="1.0"?><w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#);
    let styles = format!(r#"<?xml version="1.0"?><w:styles xmlns:w="{W}">{styles}</w:styles>"#);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
    ] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

const ROWS: &str = r#"<w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>HeadCell</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>BodyCell</w:t></w:r></w:p></w:tc></w:tr>"#;

/// A two-row table whose `w:tblPr` holds `tbl_pr` before its width and look.
fn table(tbl_pr: &str) -> String {
    format!(
        r#"<w:tbl><w:tblPr>{tbl_pr}<w:tblW w:w="0" w:type="auto"/><w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="1" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr>{ROWS}</w:tbl><w:p/>"#
    )
}

/// The default table style (bold, red top/bottom borders, 720-twip left cell margin, italic first row)
/// under the name `name` and id `id`, after a default paragraph style.
fn styles(name: &str, id: &str) -> String {
    format!(
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="table" w:default="1" w:styleId="{id}"><w:name w:val="{name}"/><w:rPr><w:b/></w:rPr><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="24" w:space="0" w:color="FF0000"/><w:bottom w:val="single" w:sz="24" w:space="0" w:color="FF0000"/></w:tblBorders><w:tblCellMar><w:left w:w="720" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblStylePr w:type="firstRow"><w:rPr><w:i/></w:rPr></w:tblStylePr></w:style>"#
    )
}

fn first_table_style(bytes: &[u8]) -> Option<String> {
    let d = wordcraft_docx::read(bytes).unwrap();
    d.body
        .iter()
        .find_map(|b| match &**b {
            wordcraft_doc::Block::Table(t) => Some(t.props.style.clone()),
            _ => None,
        })
        .expect("a table")
}

#[test]
fn an_unstyled_table_takes_a_custom_default_table_style() {
    assert_eq!(first_table_style(&package(&table(""), &styles("My Default", "MyDefault"))).as_deref(), Some("MyDefault"));
}

#[test]
fn a_table_without_table_properties_takes_the_default_table_style_too() {
    let body = format!("<w:tbl>{ROWS}</w:tbl><w:p/>");
    assert_eq!(first_table_style(&package(&body, &styles("My Default", "MyDefault"))).as_deref(), Some("MyDefault"));
}

#[test]
fn the_style_id_does_not_matter_and_table_normal_in_lower_case_applies() {
    // Word applies a default named "table normal" (only the exact "Table Normal" is skipped).
    assert_eq!(first_table_style(&package(&table(""), &styles("table normal", "Bar"))).as_deref(), Some("Bar"));
}

#[test]
fn a_default_named_normal_table_in_any_case_or_exactly_table_normal_gives_nothing() {
    for (name, id) in [("Normal Table", "TableNormal"), ("Normal Table", "Foo"), ("normal table", "Baz"), ("Table Normal", "Qux")] {
        assert_eq!(first_table_style(&package(&table(""), &styles(name, id))), None, "{name} / {id}");
    }
}

#[test]
fn an_explicit_table_style_is_kept() {
    let s = format!(r#"{}<w:style w:type="table" w:styleId="Grid"><w:name w:val="Grid"/></w:style>"#, styles("My Default", "MyDefault"));
    assert_eq!(first_table_style(&package(&table(r#"<w:tblStyle w:val="Grid"/>"#), &s)).as_deref(), Some("Grid"));
    assert_eq!(first_table_style(&package(&table(r#"<w:tblStyle w:val="MyDefault"/>"#), &s)).as_deref(), Some("MyDefault"));
}

#[test]
fn the_default_style_survives_a_save_and_reopen() {
    let d = wordcraft_docx::read(&package(&table(""), &styles("My Default", "MyDefault"))).unwrap();
    let again = wordcraft_docx::write(&d).unwrap();
    assert_eq!(first_table_style(&again).as_deref(), Some("MyDefault"));
}
