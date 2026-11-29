//! A heavy tab leader (`w:tab w:leader="heavy"`, ECMA-376 Part 1 §17.18.85 ST_TabTlc) is kept on
//! save. Word for Windows 16.0 (measured 11-29) opens and re-saves `heavy` as `heavy` and draws it
//! exactly like `underscore` (same glyphs, same pixels); WordCraft read it as `underscore`, so a
//! save rewrote the file's leader.
use std::io::{Read, Write};

fn package(body: &str) -> Vec<u8> {
    let xml = format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, value) in [
        ("word/document.xml", xml.as_str()),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(value.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn document_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

fn para(leader: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:tabs><w:tab w:val="left" w:leader="{leader}" w:pos="4320"/></w:tabs></w:pPr><w:r><w:t>A</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>B</w:t></w:r></w:p>"#
    )
}

/// The `w:leader` values written for the body's tab stops, in order.
fn leaders(xml: &str) -> Vec<String> {
    xml.split("<w:tab ")
        .skip(1)
        .map(|t| t.split("w:leader=\"").nth(1).map(|v| v.split('"').next().unwrap().to_string()).unwrap_or_else(|| "none".into()))
        .collect()
}

#[test]
fn a_heavy_leader_is_saved_as_heavy() {
    let doc = wordcraft_docx::read(&package(&para("heavy"))).unwrap();
    let xml = document_xml(&wordcraft_docx::write(&doc).unwrap());
    assert_eq!(leaders(&xml), ["heavy"], "{xml}");
}

#[test]
fn heavy_survives_two_saves_and_the_other_leaders_keep_theirs() {
    let body: String = ["heavy", "underscore", "dot", "hyphen", "middleDot"].iter().map(|l| para(l)).collect();
    let mut bytes = package(&body);
    for _ in 0..2 {
        bytes = wordcraft_docx::write(&wordcraft_docx::read(&bytes).unwrap()).unwrap();
    }
    assert_eq!(leaders(&document_xml(&bytes)), ["heavy", "underscore", "dot", "hyphen", "middleDot"]);
}
