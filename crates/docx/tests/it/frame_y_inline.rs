//! A text frame positioned Inline (`w:framePr/@w:yAlign="inline"`, ECMA-376 Part 1 §17.3.1.11,
//! §22.9.2.20 ST_YAlign) keeps that position on open and save (it was dropped and saved as `w:y="0"`).
use std::io::Read;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn package(frame_pr: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p><w:pPr>{frame_pr}</w:pPr><w:r><w:t>Framed</w:t></w:r></w:p><w:p><w:r><w:t>Body</w:t></w:r></w:p></w:body></w:document>"#
    );
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    super::fixtures::zip(&[("[Content_Types].xml", types.as_bytes()), ("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())])
}

fn frame(doc: &wordcraft_doc::Document) -> wordcraft_doc::props::TextFrame {
    doc.body.iter().filter_map(|b| b.as_para()).next().expect("paragraph").props.frame.clone().expect("a frame")
}

fn document_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut s = String::new();
    zip.by_name("word/document.xml").expect("document.xml").read_to_string(&mut s).expect("utf-8");
    s
}

#[test]
fn y_align_inline_is_read() {
    let d = wordcraft_docx::read(&package(
        r#"<w:framePr w:w="2880" w:hSpace="180" w:wrap="around" w:vAnchor="text" w:hAnchor="page" w:xAlign="right" w:yAlign="inline"/>"#,
    ))
    .expect("read");
    let f = frame(&d);
    assert_eq!(f.y_align.as_deref(), Some("inline"));
    assert_eq!(f.x_align.as_deref(), Some("right"));
}

#[test]
fn y_align_inline_is_written_back() {
    let d =
        wordcraft_docx::read(&package(r#"<w:framePr w:w="2880" w:wrap="around" w:vAnchor="text" w:hAnchor="page" w:x="1440" w:yAlign="inline"/>"#))
            .expect("read");
    let bytes = wordcraft_docx::write(&d).expect("write");
    let xml = document_xml(&bytes);
    let fp = &xml[xml.find("<w:framePr").expect("framePr written")..];
    let fp = &fp[..fp.find("/>").expect("empty element")];
    assert!(fp.contains(r#"w:yAlign="inline""#), "{fp}");
    assert!(!fp.contains("w:y="), "no w:y next to yAlign: {fp}");
    let again = wordcraft_docx::read(&bytes).expect("reread");
    assert_eq!(frame(&again).y_align.as_deref(), Some("inline"));
}

#[test]
fn an_unknown_y_align_is_still_ignored() {
    let d = wordcraft_docx::read(&package(r#"<w:framePr w:w="2880" w:vAnchor="text" w:y="240" w:yAlign="sideways"/>"#)).expect("read");
    let f = frame(&d);
    assert_eq!(f.y_align, None);
    assert!((f.y - 12.0).abs() < 0.001, "y {}", f.y);
}
