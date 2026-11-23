//! Master-document subdocument anchors (`w:subDoc`, ECMA-376 Part 1 §17.17.1.1): kept in place on
//! open and save, with their external `subDocument` relationship. Fixtures are hand-written.

use std::io::{Read, Write};

const SUBDOC: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/subDocument";
const HYPERLINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A package whose body is `body` and whose document rels are `rels` (id, type, target).
fn docx(body: &str, rels: &[(&str, &str, &str)]) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}</w:body></w:document>"#
    );
    let mut r =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (id, ty, target) in rels {
        r.push_str(&format!(r#"<Relationship Id="{id}" Type="{ty}" Target="{target}" TargetMode="External"/>"#));
    }
    r.push_str("</Relationships>");
    zip(&[("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes()), ("word/_rels/document.xml.rels", r.as_bytes())])
}

fn para(t: &str) -> String {
    format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>")
}

fn part(pkg: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(pkg)).unwrap();
    let mut s = String::new();
    if let Ok(mut f) = z.by_name(name) {
        f.read_to_string(&mut s).unwrap();
    }
    s
}

fn save(pkg: &[u8]) -> Vec<u8> {
    wordcraft_docx::write(&wordcraft_docx::read(pkg).unwrap()).unwrap()
}

/// The `r:id`s of the `w:subDoc` elements in document.xml, in order.
fn subdoc_ids(xml: &str) -> Vec<String> {
    xml.split("<w:subDoc").skip(1).map(|s| s.split("r:id=\"").nth(1).and_then(|v| v.split('"').next()).unwrap_or("").to_string()).collect()
}

/// (Type, Target, TargetMode) of the relationship `id` in the rels part.
fn rel(rels: &str, id: &str) -> Option<(String, String, String)> {
    let start = rels.find(&format!("Id=\"{id}\""))?;
    let el_start = rels[..start].rfind('<')?;
    let el = &rels[el_start..el_start + rels[el_start..].find('>')?];
    let attr = |n: &str| el.split(&format!(" {n}=\"")).nth(1).and_then(|v| v.split('"').next()).unwrap_or("").to_string();
    Some((attr("Type"), attr("Target"), attr("TargetMode")))
}

#[test]
fn subdoc_anchor_round_trips_in_place() {
    let body = format!(r#"{}<w:subDoc r:id="rId9"/>{}"#, para("Before"), para("After"));
    let out = save(&docx(&body, &[("rId9", SUBDOC, "Chapter1.docx")]));
    let xml = part(&out, "word/document.xml");
    let ids = subdoc_ids(&xml);
    assert_eq!(ids.len(), 1, "{xml}");
    let (b, s, a) = (xml.find("Before").unwrap(), xml.find("<w:subDoc").unwrap(), xml.find("After").unwrap());
    assert!(b < s && s < a, "subDoc must stay between Before and After: {xml}");
    let rels = part(&out, "word/_rels/document.xml.rels");
    assert_eq!(rel(&rels, &ids[0]), Some((SUBDOC.into(), "Chapter1.docx".into(), "External".into())), "{rels}");
}

#[test]
fn two_anchors_keep_order_and_distinct_ids() {
    let body = format!(r#"{}<w:subDoc r:id="rIdA"/><w:subDoc r:id="rIdB"/>{}"#, para("Before"), para("After"));
    let out = save(&docx(&body, &[("rIdA", SUBDOC, "a.docx"), ("rIdB", SUBDOC, "b.docx")]));
    let ids = subdoc_ids(&part(&out, "word/document.xml"));
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    let rels = part(&out, "word/_rels/document.xml.rels");
    assert_eq!(rel(&rels, &ids[0]).map(|r| r.1), Some("a.docx".into()));
    assert_eq!(rel(&rels, &ids[1]).map(|r| r.1), Some("b.docx".into()));
}

#[test]
fn unresolved_or_wrong_type_anchor_is_dropped() {
    for rels in [&[][..], &[("rId9", HYPERLINK, "http://example.com/")][..]] {
        let body = format!(r#"{}<w:subDoc r:id="rId9"/>{}"#, para("Before"), para("After"));
        let out = save(&docx(&body, rels));
        let xml = part(&out, "word/document.xml");
        assert!(!xml.contains("w:subDoc"), "{xml}");
        assert!(xml.contains("Before") && xml.contains("After"));
        assert!(!part(&out, "word/_rels/document.xml.rels").contains(SUBDOC));
    }
}

#[test]
fn second_save_is_stable() {
    let body = format!(r#"{}<w:subDoc r:id="rId9"/>{}"#, para("Before"), para("After"));
    let once = save(&docx(&body, &[("rId9", SUBDOC, "file:///C:/Docs/Chapter%201.docx")]));
    let twice = save(&once);
    let ids = subdoc_ids(&part(&twice, "word/document.xml"));
    assert_eq!(ids.len(), 1);
    let rels = part(&twice, "word/_rels/document.xml.rels");
    assert_eq!(rel(&rels, &ids[0]).map(|r| r.1), Some("file:///C:/Docs/Chapter%201.docx".into()));
}

/// A plain document never gets an anchor or a subDocument relationship.
#[test]
fn plain_document_writes_none() {
    let out = save(&docx(&para("Only"), &[]));
    assert!(!part(&out, "word/document.xml").contains("subDoc"));
    assert!(!part(&out, "word/_rels/document.xml.rels").contains(SUBDOC));
}
