//! The default paragraph style is the one the file marks `w:default`, even when another style has
//! the id `Normal` (Italian Word saves Normal as `Normale`; a pasted template brings a custom
//! `Normal`, shown as `[Normal]`). Measured in Microsoft 365 Word 16.0.20625 (storytold/wordcraft#8064):
//! - the last paragraph style marked default is applied to paragraphs without `w:pStyle`;
//! - with no style marked default, the style *named* `Normal` is, not the one whose id is `Normal`;
//! - a paragraph that names the custom `Normal` keeps it, and a style based on the translated id
//!   takes the default's formatting.
use std::io::Write;
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Block, Document};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

const NORMALE_DEFAULT: &str = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normale"><w:name w:val="Normal"/><w:qFormat/><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/><w:sz w:val="28"/></w:rPr></w:style>"#;
const NORMALE_PLAIN: &str = r#"<w:style w:type="paragraph" w:styleId="Normale"><w:name w:val="Normal"/><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/><w:sz w:val="28"/></w:rPr></w:style>"#;
const STANDARD_DEFAULT: &str = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Standard"><w:name w:val="Standard"/><w:rPr><w:rFonts w:ascii="Georgia" w:hAnsi="Georgia"/><w:sz w:val="18"/></w:rPr></w:style>"#;
const CUSTOM_NORMAL: &str = r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="Normal"><w:name w:val="[Normal]"/><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="20"/></w:rPr></w:style>"#;
const TITOLO1: &str =
    r#"<w:style w:type="paragraph" w:styleId="Titolo1"><w:name w:val="heading 1"/><w:basedOn w:val="Normale"/><w:rPr><w:b/></w:rPr></w:style>"#;

fn package(styles_body: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}"><w:body><w:p><w:r><w:t>Default para</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Normal"/></w:pPr><w:r><w:t>Custom Normal para</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Titolo1"/></w:pPr><w:r><w:t>Heading para</w:t></w:r></w:p></w:body></w:document>"#
    );
    let styles = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W}">{styles_body}</w:styles>"#);
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in
        [("_rels/.rels", root), ("word/document.xml", doc.as_str()), ("word/_rels/document.xml.rels", rels), ("word/styles.xml", styles.as_str())]
    {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(body.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// (font, size) of each body paragraph's text, as layout resolves it.
fn looks(d: &Document) -> Vec<(String, f32)> {
    d.body
        .iter()
        .filter_map(|b| match &**b {
            Block::Para(p) => {
                let run = p.runs.first().map(|r| r.props.clone()).unwrap_or_default();
                let r = d.styles.resolve_char(p.props.style.as_deref(), &run);
                Some((r.font, r.size))
            }
            _ => None,
        })
        .collect()
}

fn check(styles: &str, default: (&str, f32), label: &str) {
    let want = vec![(default.0.to_string(), default.1), ("Arial".to_string(), 10.0), ("Courier New".to_string(), 14.0)];
    let d = wordcraft_docx::read(&package(styles)).unwrap();
    assert_eq!(looks(&d), want, "{label}: opened");
    let again = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(looks(&again), want, "{label}: saved and reopened");
}

#[test]
fn the_style_marked_default_wins_over_a_custom_style_with_the_id_normal() {
    check(&format!("{NORMALE_DEFAULT}{CUSTOM_NORMAL}{TITOLO1}"), ("Courier New", 14.0), "A");
    // Order in the file doesn't matter.
    check(&format!("{CUSTOM_NORMAL}{NORMALE_DEFAULT}{TITOLO1}"), ("Courier New", 14.0), "A reversed");
}

#[test]
fn the_last_paragraph_style_marked_default_wins() {
    check(&format!("{NORMALE_DEFAULT}{STANDARD_DEFAULT}{CUSTOM_NORMAL}{TITOLO1}"), ("Georgia", 9.0), "B");
}

#[test]
fn with_no_default_the_style_named_normal_wins_over_the_id_normal() {
    check(&format!("{NORMALE_PLAIN}{CUSTOM_NORMAL}{TITOLO1}"), ("Courier New", 14.0), "C");
}

#[test]
fn the_custom_normal_style_keeps_its_display_name() {
    let d = wordcraft_docx::read(&package(&format!("{NORMALE_DEFAULT}{CUSTOM_NORMAL}{TITOLO1}"))).unwrap();
    let names: Vec<&str> = d.styles.styles.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"[Normal]"), "{names:?}");
}

#[test]
fn an_english_file_is_unchanged() {
    // Default id `Normal`, no translated ids: the paragraph without a style is Normal.
    let english = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="20"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Titolo1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/><w:sz w:val="28"/></w:rPr></w:style>"#;
    let d = wordcraft_docx::read(&package(english)).unwrap();
    let got = looks(&d);
    assert_eq!(got[0], ("Arial".to_string(), 10.0));
    assert_eq!(got[1], ("Arial".to_string(), 10.0));
    assert_eq!(d.styles.styles.iter().filter(|s| s.id.starts_with("Normal")).count(), 1, "no renamed copy of Normal");
}
