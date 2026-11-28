//! Straight quotes and apostrophes in element text are saved as themselves (`'`, `"`), as Word
//! writes them, not as `&apos;`/`&quot;` (storytold/wordcraft#7815). Raw-XML template engines
//! (OpenTBS) search document.xml for tags such as `[field;frm='0.00']`. Attribute values still
//! escape `"` (XML 1.0 §3.1).

use std::io::{Read, Write};

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// A package whose body is `body` (a `w:sectPr` is added), with external link relationships
/// `rIdA` → https://example.com/a and `rIdB` → https://example.com/b.
fn package(body: &str) -> Vec<u8> {
    let files = [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string(),
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string(),
        ),
        (
            "word/document.xml",
            format!(r#"<w:document {W_NS}><w:body>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:body></w:document>"#),
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdA" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/a" TargetMode="External"/><Relationship Id="rIdB" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/b" TargetMode="External"/></Relationships>"#.to_string(),
        ),
    ];
    let mut bytes = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        for (name, data) in files {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    bytes
}

/// A part of a saved package, as text.
fn part(docx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

/// The body text of `body` after one open and save, and after a second one.
fn saved_twice(body: &str) -> [String; 2] {
    let once = wordcraft_docx::write(&wordcraft_docx::read(&package(body)).unwrap()).unwrap();
    let twice = wordcraft_docx::write(&wordcraft_docx::read(&once).unwrap()).unwrap();
    [part(&once, "word/document.xml"), part(&twice, "word/document.xml")]
}

#[test]
fn quotes_and_apostrophes_in_text_are_written_raw() {
    // (w:t content as written in the file, what the saved document.xml must contain)
    let cases = [
        ("It's a test", ">It's a test</w:t>"),
        ("[field;frm='0.00']", ">[field;frm='0.00']</w:t>"),
        ("say &quot;hi&quot;", ">say \"hi\"</w:t>"),
        ("a &amp; b &lt; c", ">a &amp; b &lt; c</w:t>"),
    ];
    for (text, want) in cases {
        let body = format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#);
        for (i, xml) in saved_twice(&body).iter().enumerate() {
            assert!(xml.contains(want), "save {}: {want:?} missing for {text:?} in {xml}", i + 1);
            assert!(!xml.contains("&apos;"), "save {}: &apos; written for {text:?}", i + 1);
        }
    }
}

#[test]
fn double_quotes_in_attributes_stay_escaped() {
    let body = r#"<w:p><w:fldSimple w:instr=" DATE \@ &quot;d MMMM&quot; "><w:r><w:t>27 November</w:t></w:r></w:fldSimple></w:p>"#;
    for (i, xml) in saved_twice(body).iter().enumerate() {
        assert!(xml.contains(r#"DATE \@ &quot;d MMMM&quot;"#), "save {}: instr lost its quotes: {xml}", i + 1);
    }
}
