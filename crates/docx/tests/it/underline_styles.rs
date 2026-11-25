//! ECMA-376 Part 1, 17.18.99 `ST_Underline`: every underline style survives a read and a save
//! with its own `w:u` value (#7119). Hand-written fixtures from the spec.

use std::io::{Read, Write};

const STYLES: [&str; 18] = [
    "none",
    "single",
    "words",
    "double",
    "thick",
    "dotted",
    "dottedHeavy",
    "dash",
    "dashedHeavy",
    "dashLong",
    "dashLongHeavy",
    "dotDash",
    "dashDotHeavy",
    "dotDotDash",
    "dashDotDotHeavy",
    "wave",
    "wavyHeavy",
    "wavyDouble",
];

fn package(val: &str) -> Vec<u8> {
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{w}"><w:body><w:p><w:r><w:rPr><w:u w:val="{val}"/></w:rPr><w:t>Underlined</w:t></w:r></w:p></w:body></w:document>"#
    );
    let ct = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("[Content_Types].xml", ct), ("_rels/.rels", rels), ("word/document.xml", doc.as_str())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn document_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

/// The `w:val` of the first `<w:u …>` element.
fn underline_val(xml: &str) -> Option<String> {
    let el = xml.split("<w:u ").nth(1)?;
    Some(el.split("w:val=\"").nth(1)?.split('"').next()?.to_string())
}

#[test]
fn every_underline_style_keeps_its_w_u_value() {
    for val in STYLES {
        let saved = wordcraft_docx::write(&wordcraft_docx::read(&package(val)).unwrap()).unwrap();
        assert_eq!(underline_val(&document_xml(&saved)).as_deref(), Some(val), "w:u {val}");
    }
}
