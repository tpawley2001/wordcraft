//! Legacy VML shapes sized as a share of the page or a margin area: the Word-specific style properties
//! `mso-width-percent` / `mso-height-percent` (tenths of a percent, 1000 = 100 %) of the area named by
//! `mso-width-relative` (default `page`) / `mso-height-relative`, as Microsoft documents for Word's VML
//! `style` attribute. When set, the shape's own `width` / `height` is ignored. Word 2007 cover pages
//! store their full-page rectangles this way.

use std::io::{Read, Write};

use wordcraft_doc::{Document, InlineObject};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:w10="urn:schemas-microsoft-com:office:word""#;

/// Letter, margins left 90 / right 72 / top 72 / bottom 108 pt: text area 450 x 612 pt.
const SECT: &str = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="2160" w:left="1800" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;

const POS: &str = "position:absolute;margin-left:0;margin-top:0;width:216pt;height:72pt;z-index:-1;mso-position-horizontal-relative:page;mso-position-vertical-relative:page";

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A package whose one paragraph holds a filled VML rectangle with `extra` appended to its style.
fn package(extra: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let doc = format!(
        r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p><w:r><w:pict><v:rect style="{POS}{extra}" fillcolor="#4472c4" stroked="f"/></w:pict></w:r><w:r><w:t>Cover</w:t></w:r></w:p>{SECT}</w:body></w:document>"##
    );
    zip(&[("[Content_Types].xml", types.as_bytes()), ("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())])
}

/// (w, h) of every drawing in the body, in order.
fn sizes(d: &Document) -> Vec<(f32, f32)> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter().filter(|o| !matches!(o, InlineObject::NoteRef { .. })).filter_map(|o| o.frame()).map(|(w, h, _)| (w, h)))
        .collect()
}

fn size_of(bytes: &[u8]) -> (f32, f32) {
    let d = wordcraft_docx::read(bytes).unwrap();
    let got = sizes(&d);
    assert_eq!(got.len(), 1, "one drawing expected: {got:?}");
    got[0]
}

#[track_caller]
fn assert_size(extra: &str, want: (f32, f32)) {
    let (w, h) = size_of(&package(extra));
    assert!((w - want.0).abs() < 0.05 && (h - want.1).abs() < 0.05, "style +{extra:?}: got {w} x {h}, want {} x {}", want.0, want.1);
}

#[test]
fn a_vml_shape_without_percentages_keeps_its_own_size() {
    assert_size("", (216.0, 72.0));
}

#[test]
fn width_percent_of_the_page() {
    assert_size(";mso-width-percent:1000;mso-width-relative:page", (612.0, 72.0));
}

#[test]
fn width_relative_defaults_to_the_page() {
    assert_size(";mso-width-percent:1000", (612.0, 72.0));
}

#[test]
fn width_percent_of_the_margins() {
    assert_size(";mso-width-percent:500;mso-width-relative:margin", (225.0, 72.0));
}

#[test]
fn height_percent_of_the_page_and_of_the_margins() {
    assert_size(";mso-height-percent:1000;mso-height-relative:page", (216.0, 792.0));
    assert_size(";mso-height-percent:400;mso-height-relative:margin", (216.0, 244.8));
}

#[test]
fn margin_areas() {
    assert_size(";mso-width-percent:1000;mso-width-relative:left-margin-area", (90.0, 72.0));
    assert_size(";mso-width-percent:500;mso-width-relative:right-margin-area", (36.0, 72.0));
    assert_size(";mso-height-percent:1000;mso-height-relative:top-margin-area", (216.0, 72.0));
    assert_size(";mso-height-percent:500;mso-height-relative:bottom-margin-area", (216.0, 54.0));
}

#[test]
fn zero_percent_is_an_absolute_size() {
    assert_size(";mso-width-percent:0;mso-width-relative:page", (216.0, 72.0));
}

#[test]
fn a_full_page_cover_rectangle() {
    assert_size(";mso-width-percent:1000;mso-height-percent:1000;mso-width-relative:page;mso-height-relative:page", (612.0, 792.0));
}

#[test]
fn a_relative_width_survives_save() {
    let d = wordcraft_docx::read(&package(";mso-width-percent:1000;mso-width-relative:page")).unwrap();
    let out = wordcraft_docx::write(&d).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&out[..])).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    assert!(xml.contains("<wp14:pctWidth>100000</wp14:pctWidth>") || xml.contains("mso-width-percent:1000"), "relative width lost on save: {xml}");
    let (w, h) = size_of(&out);
    assert!((w - 612.0).abs() < 0.05 && (h - 72.0).abs() < 0.05, "reopened at {w} x {h}");
}
