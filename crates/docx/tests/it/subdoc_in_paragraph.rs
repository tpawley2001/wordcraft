//! A master document's subdocument anchor as Word writes it: `w:subDoc` is paragraph content
//! (ECMA-376 Part 1 §17.17.1.1), so it sits in a `w:p`. Fixtures are hand-written.

use std::io::{Read, Write};
use wordcraft_doc::Block;

const SUBDOC: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/subDocument";

fn docx(body: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}</w:body></w:document>"#
    );
    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="{SUBDOC}" Target="Chapter1.docx" TargetMode="External"/></Relationships>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes()), ("word/_rels/document.xml.rels", rels.as_bytes())]
    {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn part(pkg: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(pkg)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

/// What each body block is: the anchor's target, or a paragraph's text.
fn shape(d: &wordcraft_doc::Document) -> Vec<String> {
    d.body
        .iter()
        .map(|b| match &**b {
            Block::SubDocument(s) => format!("subdoc:{}", s.target),
            Block::Para(p) => p.plain_text(),
            Block::Table(_) => "table".into(),
        })
        .collect()
}

#[test]
fn anchor_paragraph_opens_as_the_anchor_and_saves_inside_a_paragraph() {
    let d = wordcraft_docx::read(&docx(r#"<w:p><w:subDoc r:id="rId9"/></w:p>"#)).unwrap();
    let anchors: Vec<_> = d.body.iter().filter_map(|b| if let Block::SubDocument(s) = &**b { Some(s.clone()) } else { None }).collect();
    assert_eq!(anchors.len(), 1, "{:?}", shape(&d));
    assert!(anchors[0].external && anchors[0].target == "Chapter1.docx", "{anchors:?}");
    assert!(d.body.first().is_some_and(|b| matches!(**b, Block::SubDocument(_))), "no empty paragraph before it: {:?}", shape(&d));

    let out = wordcraft_docx::write(&d).unwrap();
    let xml = part(&out, "word/document.xml");
    let at = xml.find("<w:subDoc").expect("anchor written");
    let p_open = xml[..at].rfind("<w:p>").expect("inside a paragraph");
    assert!(!xml[p_open..at].contains("</w:p>"), "inside a paragraph: {xml}");
    assert!(xml[at..].find("</w:p>") < xml[at..].find("<w:p"), "the paragraph holds only the anchor: {xml}");
    let again = wordcraft_docx::read(&out).unwrap();
    assert_eq!(shape(&again).iter().filter(|s| s.starts_with("subdoc:")).collect::<Vec<_>>(), ["subdoc:Chapter1.docx"]);
}

#[test]
fn anchor_inside_text_splits_the_paragraph() {
    let body = r#"<w:p><w:r><w:t>Before</w:t></w:r><w:hyperlink><w:subDoc r:id="rId9"/></w:hyperlink><w:r><w:t>After</w:t></w:r></w:p>"#;
    let d = wordcraft_docx::read(&docx(body)).unwrap();
    let s = shape(&d);
    let pos = |t: &str| s.iter().position(|x| x == t);
    assert!(pos("Before") < pos("subdoc:Chapter1.docx") && pos("subdoc:Chapter1.docx") < pos("After"), "{s:?}");
    assert!(pos("Before").is_some(), "{s:?}");
}

#[test]
fn unresolved_anchor_in_a_paragraph_is_dropped() {
    let d = wordcraft_docx::read(&docx(r#"<w:p><w:r><w:t>Text</w:t></w:r><w:subDoc r:id="rIdMissing"/></w:p>"#)).unwrap();
    assert_eq!(shape(&d), ["Text"]);
}
