//! A styles part that has `w:docDefaults` (ECMA-376 Part 1 §17.7.5.1) supplies the document's
//! defaults itself; what its `w:rPrDefault` (§17.7.5.5) leaves out falls back to Word's built-in
//! values, Times New Roman at 10 pt, not to a new document's template font. Measured in Word's
//! own PDF of a file with an empty `w:rPrDefault` and no `w:rFonts` or `w:sz` anywhere: Times
//! New Roman, "Lorem" 26.65 pt wide (2.666 em at 10 pt). Files with no `w:docDefaults` element,
//! or no styles part at all, keep today's defaults.

use std::io::Write;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

const THEME: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="T"><a:themeElements><a:fontScheme name="F"><a:majorFont><a:latin typeface="Cambria"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme></a:themeElements></a:theme>"#;

/// A package with the styles part `styles` (`None`: no styles part) and, when `theme`, a theme
/// part whose minor Latin font is Calibri. The body is one paragraph with one plain run.
fn package(styles: Option<&str>, theme: bool) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W_NS}><w:body><w:p><w:r><w:t>Lorem ipsum</w:t></w:r></w:p></w:body></w:document>"#
    );
    let mut rels =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    if styles.is_some() {
        rels.push_str(&format!(r#"<Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/>"#));
    }
    if theme {
        rels.push_str(&format!(r#"<Relationship Id="rId3" Type="{REL}/theme" Target="theme/theme1.xml"/>"#));
    }
    rels.push_str("</Relationships>");
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let mut parts = vec![("_rels/.rels", root), ("word/document.xml", doc), ("word/_rels/document.xml.rels", rels)];
    if let Some(s) = styles {
        parts.push(("word/styles.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {W_NS}>{s}</w:styles>"#)));
    }
    if theme {
        parts.push(("word/theme/theme1.xml", THEME.to_string()));
    }
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in &parts {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// The first run's font and size, after style resolution.
fn font_and_size(bytes: &[u8]) -> (String, f32) {
    let d = wordcraft_docx::read(bytes).unwrap();
    let p = d.body[0].as_para().unwrap();
    let r = d.styles.resolve_char(p.props.style.as_deref(), &p.runs[0].props);
    (r.font, r.size)
}

const NORMAL: &str = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr/></w:style>"#;

fn with_defaults(rpr: &str) -> String {
    format!("<w:docDefaults><w:rPrDefault><w:rPr>{rpr}</w:rPr></w:rPrDefault></w:docDefaults>{NORMAL}")
}

#[test]
fn doc_defaults_without_a_font_or_size_mean_times_new_roman_10_pt() {
    let cases: &[(String, bool, &str, f32)] = &[
        (with_defaults(""), false, "Times New Roman", 10.0),
        (format!("<w:docDefaults/>{NORMAL}"), false, "Times New Roman", 10.0),
        (format!("<w:docDefaults><w:pPrDefault/></w:docDefaults>{NORMAL}"), false, "Times New Roman", 10.0),
        (with_defaults(r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="24"/>"#), false, "Arial", 12.0),
        (with_defaults(r#"<w:sz w:val="28"/>"#), false, "Times New Roman", 14.0),
        (with_defaults(r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial"/>"#), false, "Arial", 10.0),
        (with_defaults(r#"<w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/><w:sz w:val="22"/>"#), true, "Calibri", 11.0),
    ];
    for (i, (styles, theme, font, size)) in cases.iter().enumerate() {
        let (f, s) = font_and_size(&package(Some(styles), *theme));
        assert_eq!((f.as_str(), s), (*font, *size), "case {i}");
    }
}

#[test]
fn a_style_or_run_font_still_wins_over_the_built_in_default() {
    let styles = format!(
        r#"<w:docDefaults><w:rPrDefault><w:rPr/></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:rFonts w:ascii="Georgia" w:hAnsi="Georgia"/><w:sz w:val="18"/></w:rPr></w:style>"#
    );
    assert_eq!(font_and_size(&package(Some(&styles), false)), ("Georgia".to_string(), 9.0));
}

#[test]
fn files_without_doc_defaults_keep_todays_defaults() {
    // No `w:docDefaults` element, and no styles part at all: Word uses its new-document
    // default here, not Times New Roman; this change leaves these paths alone.
    for (i, styles) in [Some(NORMAL), None].into_iter().enumerate() {
        let (f, _) = font_and_size(&package(styles, false));
        assert_ne!(f, "Times New Roman", "case {i}");
    }
}
