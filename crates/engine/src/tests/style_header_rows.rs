//! A table style's row properties (ECMA-376 Part 1 §17.7.6.11 `w:trPr`, also inside §17.7.6.6
//! `w:tblStylePr`): a first-row part with `w:tblHeader` makes the table's first row repeat at the
//! top of every page the table runs on, when the table's look has the header row on, as Word lays
//! it out (measured in Microsoft 365 Word); the style keeps them on save. Fixtures are hand-written.

use std::io::Read;
use wordcraft_layout::{LayoutCache, LayoutOptions, Placed};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// A Flat OPC package: one table in style `HdrTbl` (whose first-row part holds `first_row_trpr`),
/// look `look` (the `w:firstRow` value), a first row `HEADROW` with row properties `head_trpr`, then
/// 80 one-line body rows (several pages).
fn flat_opc(first_row_trpr: &str, look: &str, head_trpr: &str) -> String {
    let cell = |t: &str| format!(r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>"#);
    let mut rows = format!("<w:tr>{head_trpr}{}</w:tr>", cell("HEADROW"));
    for i in 0..80 {
        rows.push_str(&format!("<w:tr>{}</w:tr>", cell(&format!("Body {i}"))));
    }
    let tbl = format!(
        r#"<w:tbl><w:tblPr><w:tblStyle w:val="HdrTbl"/><w:tblW w:w="4000" w:type="dxa"/><w:tblLook w:firstRow="{look}" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="1" w:noVBand="1"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>{rows}</w:tbl><w:p/>"#
    );
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let styles = format!(
        r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="table" w:styleId="HdrTbl"><w:name w:val="HdrTbl"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders></w:tblPr><w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr>{first_row_trpr}</w:tblStylePr></w:style></w:styles>"#
    );
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<pkg:package xmlns:pkg="http://schemas.microsoft.com/office/2006/xmlPackage">
  <pkg:part pkg:name="/_rels/.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml">
    <pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/_rels/document.xml.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml">
    <pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/document.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml">
    <pkg:xmlData><w:document xmlns:w="{W}"><w:body>{tbl}{sect}</w:body></w:document></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/styles.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml">
    <pkg:xmlData>{styles}</pkg:xmlData>
  </pkg:part>
</pkg:package>"#
    )
}

const HEADER_TRPR: &str = "<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>";

fn open(first_row_trpr: &str, look: &str, head_trpr: &str) -> wordcraft_doc::Document {
    wordcraft_docx::read_xml(flat_opc(first_row_trpr, look, head_trpr).as_bytes()).expect("flat OPC reads")
}

/// (pages in the layout, pages that draw the table's first row).
fn header_pages(d: &wordcraft_doc::Document) -> (usize, usize) {
    let l = wordcraft_layout::layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let with_head = l
        .pages
        .iter()
        .filter(|p| {
            p.items.iter().any(|it| {
                matches!(it, Placed::Lines { path, .. } if path.0.len() > 1 && path.0.first() == Some(&0) && path.0.get(1) == Some(&0))
            })
        })
        .count();
    (l.pages.len(), with_head)
}

#[test]
fn a_style_header_row_repeats_on_every_page() {
    let (pages, heads) = header_pages(&open(HEADER_TRPR, "1", ""));
    assert!(pages >= 2, "the fixture runs over pages: {pages}");
    assert_eq!(heads, pages, "the style's first-row tblHeader repeats row 0 on all {pages} pages");
}

#[test]
fn the_style_header_row_needs_the_header_row_look() {
    let (pages, heads) = header_pages(&open(HEADER_TRPR, "0", ""));
    assert!(pages >= 2);
    assert_eq!(heads, 1, "tblLook firstRow off: the first-row part does not apply");
}

#[test]
fn a_style_without_row_properties_repeats_nothing() {
    let (pages, heads) = header_pages(&open("", "1", ""));
    assert!(pages >= 2);
    assert_eq!(heads, 1);
}

#[test]
fn the_rows_own_tbl_header_off_wins_over_the_style() {
    let (pages, heads) = header_pages(&open(HEADER_TRPR, "1", r#"<w:trPr><w:tblHeader w:val="0"/></w:trPr>"#));
    assert!(pages >= 2);
    assert_eq!(heads, 1);
}

#[test]
fn the_style_row_properties_are_kept_on_save() {
    let bytes = wordcraft_docx::write(&open(HEADER_TRPR, "1", "")).expect("saves");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip");
    let mut styles = String::new();
    zip.by_name("word/styles.xml").expect("styles part").read_to_string(&mut styles).unwrap();
    let at = styles.find(r#"w:styleId="HdrTbl""#).expect("the table style is saved");
    let style = &styles[at..at + styles[at..].find("</w:style>").expect("style end")];
    let part = &style[style.find(r#"<w:tblStylePr w:type="firstRow">"#).expect("first-row part")..];
    let part = &part[..part.find("</w:tblStylePr>").expect("part end")];
    let trpr = &part[part.find("<w:trPr>").unwrap_or_else(|| panic!("no trPr in {part}"))..];
    let trpr = &trpr[..trpr.find("</w:trPr>").expect("trPr end")];
    assert!(trpr.contains("<w:tblHeader/>") || trpr.contains(r#"<w:tblHeader w:val="1"/>"#), "{trpr}");
    assert!(trpr.contains("<w:cantSplit/>") || trpr.contains(r#"<w:cantSplit w:val="1"/>"#), "{trpr}");
}
