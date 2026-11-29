//! VML `o:allowincell` on a floating shape anchored in a body table cell (ECMA-376 Part 4, 19.1 VML;
//! Office's default is true, and the attribute says whether the shape's anchor may be in a table):
//! false places the shape outside its cell (`Float::outside_cell`), as Word's Layout in table cell off
//! does, and that survives save and reopen. Headers are covered by `header_cell_picture_placed_on_the_page`.

use std::io::Write;

use wordcraft_doc::{Block, Document};

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A package whose body is one table with a floating VML rectangle in its second cell; `allow` is
/// the rectangle's `o:allowincell` attribute text (empty for none).
fn docx(allow: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rect = format!(
        r##"<w:r><w:pict><v:rect id="Rectangle1" o:spid="_x0000_s1026" style="position:absolute;margin-left:10pt;margin-top:20pt;width:100pt;height:50pt;z-index:251659264;mso-position-horizontal-relative:page;mso-position-vertical-relative:page" {allow} fillcolor="#4472c4" strokecolor="#2f528f" strokeweight="1pt"><w10:wrap anchorx="page" anchory="page"/></v:rect></w:pict></w:r>"##
    );
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:w10="urn:schemas-microsoft-com:office:word"><w:body><w:tbl><w:tblGrid><w:gridCol w:w="4680"/><w:gridCol w:w="4680"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Left</w:t></w:r></w:p></w:tc><w:tc><w:p>{rect}<w:r><w:t>Right</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/></w:body></w:document>"#
    );
    zip(&[("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())])
}

/// `outside_cell` of every floating object in the body tables' cells.
fn outside(d: &Document) -> Vec<bool> {
    let mut out = Vec::new();
    for b in &d.body {
        if let Block::Table(t) = &**b {
            for c in &t.rows[0].cells {
                for p in c.blocks.iter().filter_map(|b| b.as_para()) {
                    out.extend(p.objects.iter().filter_map(|o| o.frame()).map(|(_, _, f)| f.outside_cell));
                }
            }
        }
    }
    out
}

fn check(allow: &str, want: bool) {
    let d = wordcraft_docx::read(&docx(allow)).unwrap();
    assert_eq!(outside(&d), vec![want], "read: {allow:?}");
    let d2 = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(outside(&d2), vec![want], "saved and reopened: {allow:?}");
}

#[test]
fn allowincell_false_places_a_body_cell_shape_outside_its_cell() {
    check(r#"o:allowincell="f""#, true);
    check(r#"o:allowincell="false""#, true);
    check(r#"o:allowincell="0""#, true);
    check(r#"o:allowincell=" F ""#, true);
}

#[test]
fn allowincell_true_or_absent_keeps_a_body_cell_shape_in_its_cell() {
    check(r#"o:allowincell="t""#, false);
    check(r#"o:allowincell="true""#, false);
    check("", false);
}
