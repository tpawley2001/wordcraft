//! Character shading set to "no colour" (`<w:shd w:val="clear" w:color="auto" w:fill="auto"/>` in a
//! run's or character style's `w:rPr`, ECMA-376 Part 1 §17.3.2.32 and §17.18.78) overrides shading
//! inherited from a paragraph or character style: the text shows no shading, as in Word (#4777).
//! A run with no `w:shd` of its own still inherits its style's shading.

use std::io::{Read, Write};

use wordcraft_doc::Document;
use wordcraft_doc::props::Rgb;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

const STYLES: &str = concat!(
    r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Shaded"><w:name w:val="Shaded"/><w:basedOn w:val="Normal"/>"#,
    r#"<w:rPr><w:shd w:val="clear" w:color="auto" w:fill="FFFF00"/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="CShade"><w:name w:val="CShade"/>"#,
    r#"<w:rPr><w:shd w:val="clear" w:color="auto" w:fill="00FF00"/></w:rPr></w:style>"#,
);

const NO_SHADE: &str = r#"<w:shd w:val="clear" w:color="auto" w:fill="auto"/>"#;

/// A package whose body is `body` and whose styles part holds [`STYLES`].
fn package(body: &str) -> Vec<u8> {
    let doc = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W_NS}><w:body>{body}</w:body></w:document>"#);
    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/></Relationships>"#
    );
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let styles = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {W_NS}>{STYLES}</w:styles>"#);
    let parts = [("_rels/.rels", root), ("word/document.xml", doc), ("word/_rels/document.xml.rels", rels), ("word/styles.xml", styles)];
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in &parts {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// One paragraph in paragraph style `pstyle` holding one run with run properties `rpr`.
fn body(pstyle: &str, rpr: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{pstyle}"/></w:pPr><w:r><w:rPr>{rpr}</w:rPr><w:t>Shade me</w:t></w:r></w:p>"#)
}

/// The resolved shading of the first run of the first paragraph.
fn shading(d: &Document) -> Option<Rgb> {
    let p = d.body[0].as_para().unwrap();
    d.styles.resolve_char(p.props.style.as_deref(), &p.runs[0].props).shading
}

fn document_xml(bytes: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

/// The `w:shd` elements written inside run properties (`w:rPr`) of the saved body.
fn run_shd_elements(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    for rpr in xml.split("<w:rPr>").skip(1) {
        let rpr = rpr.split("</w:rPr>").next().unwrap_or("");
        for shd in rpr.split("<w:shd ").skip(1) {
            out.push(shd.split("/>").next().unwrap_or("").to_string());
        }
    }
    out
}

#[test]
fn no_color_on_a_run_overrides_the_paragraph_styles_shading() {
    // Case 1.
    let d = wordcraft_docx::read(&package(&body("Shaded", NO_SHADE))).unwrap();
    assert_eq!(shading(&d), None);
}

#[test]
fn no_color_on_a_run_overrides_its_character_styles_shading() {
    // Case 2.
    let rpr = format!(r#"<w:rStyle w:val="CShade"/>{NO_SHADE}"#);
    let d = wordcraft_docx::read(&package(&body("Normal", &rpr))).unwrap();
    assert_eq!(shading(&d), None);
}

#[test]
fn a_run_without_its_own_shading_still_inherits_the_styles_shading() {
    // Case 3: inheritance is unchanged.
    let d = wordcraft_docx::read(&package(&body("Shaded", ""))).unwrap();
    assert_eq!(shading(&d), Some(Rgb(0xFF, 0xFF, 0x00)));
    let d = wordcraft_docx::read(&package(&body("Normal", r#"<w:rStyle w:val="CShade"/>"#))).unwrap();
    assert_eq!(shading(&d), Some(Rgb(0x00, 0xFF, 0x00)));
}

#[test]
fn no_color_over_style_shading_survives_save_and_reopen() {
    // Case 4: cases 1 and 2 through write + read; the saved run says "no fill".
    let char_style = format!(r#"<w:rStyle w:val="CShade"/>{NO_SHADE}"#);
    for (pstyle, rpr) in [("Shaded", NO_SHADE.to_string()), ("Normal", char_style)] {
        let d = wordcraft_docx::read(&package(&body(pstyle, &rpr))).unwrap();
        let saved = wordcraft_docx::write(&d).unwrap();
        let shds = run_shd_elements(&document_xml(&saved));
        assert!(shds.iter().any(|s| s.contains(r#"w:fill="auto""#)), "{pstyle}: the saved run must carry w:shd with w:fill=\"auto\", got {shds:?}");
        let reopened = wordcraft_docx::read(&saved).unwrap();
        assert_eq!(shading(&reopened), None, "{pstyle}: after reopen");
        let again = wordcraft_docx::read(&wordcraft_docx::write(&reopened).unwrap()).unwrap();
        assert_eq!(shading(&again), None, "{pstyle}: after a second save");
    }
}

#[test]
fn a_run_with_a_real_colour_keeps_it_and_writes_no_auto_fill() {
    // A direct colour still wins over the style's, and saving it writes that colour, not "auto".
    let d = wordcraft_docx::read(&package(&body("Shaded", r#"<w:shd w:val="clear" w:color="auto" w:fill="00FFFF"/>"#))).unwrap();
    assert_eq!(shading(&d), Some(Rgb(0x00, 0xFF, 0xFF)));
    let saved = wordcraft_docx::write(&d).unwrap();
    let shds = run_shd_elements(&document_xml(&saved));
    assert!(shds.iter().all(|s| !s.contains(r#"w:fill="auto""#)), "{shds:?}");
    assert_eq!(shading(&wordcraft_docx::read(&saved).unwrap()), Some(Rgb(0x00, 0xFF, 0xFF)));
}
