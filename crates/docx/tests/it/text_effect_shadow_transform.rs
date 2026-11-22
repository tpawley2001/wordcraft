//! A text effect's shadow ([MS-DOCX] §2.6.3.30 `w14:shadow`) keeps its scale, skew and anchor
//! (`w14:sx`, `w14:sy`, `w14:kx`, `w14:ky`, `w14:algn`) through open and save. The perspective
//! attributes below are the kind Word writes for Text Effects › Shadow › Perspective.

use std::io::{Read, Write};

use wordcraft_doc::Document;
use wordcraft_doc::effects::{Shadow, ShadowAlign};

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A document whose one run has a `w14:shadow` with the extra attributes `attrs`.
fn read(attrs: &str) -> Document {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:body><w:p><w:r><w:rPr><w14:shadow w14:blurRad="38100" w14:dist="76200" w14:dir="13500000" {attrs}><w14:srgbClr w14:val="000000"><w14:alpha w14:val="60000"/></w14:srgbClr></w14:shadow></w:rPr><w:t>Shadow</w:t></w:r></w:p></w:body></w:document>"#
    );
    wordcraft_docx::read(&zip(&[("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())])).unwrap()
}

fn shadow(d: &Document) -> Shadow {
    let p = d.body.iter().find_map(|b| b.as_para()).expect("paragraph");
    p.runs[0].props.text_effects.as_deref().and_then(|e| e.shadow).expect("text shadow")
}

/// The saved `word/document.xml`'s `<w14:shadow …>` start tag.
fn saved_tag(d: &Document) -> String {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let at = xml.find("<w14:shadow").expect("w14:shadow written");
    xml[at..at + xml[at..].find('>').unwrap()].to_string()
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let k = format!(" {name}=\"");
    let at = tag.find(&k)? + k.len();
    Some(tag[at..at + tag[at..].find('"')?].to_string())
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

const PERSPECTIVE: &str = r#"w14:sx="100000" w14:sy="23000" w14:kx="-1200000" w14:ky="0" w14:algn="bl""#;

#[test]
fn a_perspective_text_shadow_is_read() {
    let s = shadow(&read(PERSPECTIVE));
    assert!(close(s.scale_x, 100.0) && close(s.scale_y, 23.0), "{s:?}");
    assert!(close(s.skew_x, -20.0) && close(s.skew_y, 0.0), "{s:?}");
    assert_eq!(s.align, Some(ShadowAlign::BottomLeft), "bl isn't the anchor derived from a shadow up and left");
    assert!(close(s.distance, 6.0) && close(s.angle, 225.0), "{s:?}");
}

#[test]
fn a_perspective_text_shadow_is_saved_as_read() {
    let d = read(PERSPECTIVE);
    let tag = saved_tag(&d);
    assert_eq!(attr(&tag, "w14:sx").as_deref(), Some("100000"), "{tag}");
    assert_eq!(attr(&tag, "w14:sy").as_deref(), Some("23000"), "{tag}");
    assert_eq!(attr(&tag, "w14:kx").as_deref(), Some("-1200000"), "{tag}");
    assert_eq!(attr(&tag, "w14:ky").as_deref(), Some("0"), "{tag}");
    assert_eq!(attr(&tag, "w14:algn").as_deref(), Some("bl"), "{tag}");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(shadow(&back), shadow(&d), "reopens equal");
}

#[test]
fn absent_attributes_mean_an_unscaled_unskewed_shadow() {
    for attrs in ["", r#"w14:algn="none""#] {
        let d = read(attrs);
        let s = shadow(&d);
        assert!(close(s.scale_x, 100.0) && close(s.scale_y, 100.0), "{attrs}: {s:?}");
        assert!(close(s.skew_x, 0.0) && close(s.skew_y, 0.0), "{attrs}: {s:?}");
        assert_eq!(s.align, None, "{attrs}");
        // Saved with the anchor derived from the offset, not a fixed `ctr`.
        let (dx, dy) = s.offset();
        let tag = saved_tag(&d);
        assert_eq!(attr(&tag, "w14:algn").as_deref(), Some(ShadowAlign::derived(dx, dy).to_ooxml()), "{attrs}: {tag}");
        assert_eq!(attr(&tag, "w14:sy").as_deref(), Some("100000"), "{attrs}: {tag}");
    }
}
