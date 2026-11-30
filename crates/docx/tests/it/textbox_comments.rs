//! Word ignores comment anchors (`w:commentRangeStart`, `w:commentRangeEnd`, `w:commentReference`) inside a
//! text box (`w:txbxContent`): the text stays, the comment is gone (measured in Microsoft 365 Word by saving
//! such a file again). ISO/IEC 29500-1 §17.13.4.3-.5. Fixtures are hand-written from the spec.

use std::io::{Read, Write};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;
const NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn anchored(id: u32, text: &str) -> String {
    format!(
        r#"<w:commentRangeStart w:id="{id}"/><w:r><w:t>{text}</w:t></w:r><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r>"#
    )
}

fn vml_box() -> String {
    format!(
        r#"<w:pict><v:shape style="width:200pt;height:60pt"><v:textbox><w:txbxContent><w:p>{}</w:p></w:txbxContent></v:textbox></v:shape></w:pict>"#,
        anchored(1, "BoxText")
    )
}

fn dml_box() -> String {
    format!(
        r#"<mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:inline><wp:extent cx="2540000" cy="762000"/><wp:docPr id="1" name="Text Box 1"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="2540000" cy="762000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p>{a}</w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback>{v}</mc:Fallback></mc:AlternateContent>"#,
        a = anchored(1, "BoxText"),
        v = vml_box()
    )
}

/// A body comment (0) plus comment 1 anchored inside the text box `shape`.
fn docx(shape: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string();
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments {W}><w:comment w:id="0" w:author="Ann" w:initials="A"><w:p><w:r><w:t>BodyNote</w:t></w:r></w:p></w:comment><w:comment w:id="1" w:author="Ann" w:initials="A"><w:p><w:r><w:t>OtherNote</w:t></w:r></w:p></w:comment></w:comments>"#
    );
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body><w:p>{}</w:p><w:p><w:r>{shape}</w:r></w:p><w:sectPr/></w:body></w:document>"#,
        anchored(0, "BodyText")
    );
    let drels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rC" Type="{NS}/comments" Target="comments.xml"/></Relationships>"#
    );
    let files = [("_rels/.rels", root), ("word/_rels/document.xml.rels", drels), ("word/document.xml", doc), ("word/comments.xml", comments)];
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in files {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn part(saved: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    let mut s = String::new();
    if let Ok(mut f) = z.by_name(name) {
        f.read_to_string(&mut s).unwrap();
    }
    s
}

/// The text of every `w:txbxContent` in `xml`, concatenated.
fn box_xml(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<w:txbxContent") {
        let tail = &rest[i..];
        let end = tail.find("</w:txbxContent>").map_or(tail.len(), |j| j + "</w:txbxContent>".len());
        out.push_str(&tail[..end]);
        rest = &tail[end..];
    }
    out
}

fn check(shape: &str, what: &str) {
    let d = wordcraft_docx::read(&docx(shape)).unwrap();
    assert_eq!(d.comments.len(), 1, "{what}: only the body comment is kept");
    let saved = wordcraft_docx::write(&d).unwrap();
    let comments = part(&saved, "word/comments.xml");
    assert!(comments.contains("BodyNote") && !comments.contains("OtherNote"), "{what}: {comments}");
    let body = part(&saved, "word/document.xml");
    assert!(body.contains("BoxText"), "{what}: the text box keeps its text: {body}");
    assert!(body.contains("BodyText"), "{what}: {body}");
    assert_eq!(body.matches("<w:commentReference").count(), 1, "{what}: only the body comment's reference: {body}");
    let boxes = box_xml(&body);
    assert!(!boxes.contains("w:comment"), "{what}: no comment marks left in the text box: {boxes}");
}

#[test]
fn a_comment_in_a_vml_text_box_is_dropped_text_kept() {
    check(&vml_box(), "VML text box");
}

#[test]
fn a_comment_in_a_drawingml_text_box_with_a_vml_fallback_is_dropped_text_kept() {
    check(&dml_box(), "DrawingML text box");
}
