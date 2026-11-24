//! Relative sizes of floating drawings (`wp14:sizeRelH` / `wp14:sizeRelV`, Office Drawing Extensions
//! 2.18.1.3-2.18.1.4, children of `wp:anchor`, ECMA-376 Part 1 §20.4.2.3): the width or height is a share
//! of the page or of a margin area, in thousandths of a percent; 0 means the axis is absolute.
use std::io::Read;

use wordcraft_doc::Document;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="wp14""#;

/// Letter, margins left 90 / right 72 / top 72 / bottom 108 pt: text area 450 x 612 pt.
const SECT: &str = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="2160" w:left="1800" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
/// Letter landscape, 1-inch margins.
const LANDSCAPE: &str = r#"<w:sectPr><w:pgSz w:w="15840" w:h="12240" w:orient="landscape"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;

fn rel(h: Option<(&str, u32)>, v: Option<(&str, u32)>) -> String {
    let mut s = String::new();
    if let Some((from, pct)) = h {
        s += &format!(r#"<wp14:sizeRelH relativeFrom="{from}"><wp14:pctWidth>{pct}</wp14:pctWidth></wp14:sizeRelH>"#);
    }
    if let Some((from, pct)) = v {
        s += &format!(r#"<wp14:sizeRelV relativeFrom="{from}"><wp14:pctHeight>{pct}</wp14:pctHeight></wp14:sizeRelV>"#);
    }
    s
}

/// An anchored blue rectangle, 216 x 72 pt in `wp:extent`, with the given relative-size elements last.
fn shape(rel: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="1" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="2743200" cy="914400"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="1" name="Rectangle 1"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="2743200" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="4472C4"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic>{rel}</wp:anchor></w:drawing></w:r>"#
    )
}

fn package(body: &str) -> Vec<u8> {
    let doc = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body>{body}</w:body></w:document>"#);
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    super::fixtures::zip(&[("[Content_Types].xml", types.as_bytes()), ("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())])
}

/// One section holding one paragraph with the shape.
fn one(h: Option<(&str, u32)>, v: Option<(&str, u32)>) -> Vec<u8> {
    package(&format!("<w:p>{}</w:p>{SECT}", shape(&rel(h, v))))
}

/// (w, h) of every drawing in the body, in order.
fn sizes(d: &Document) -> Vec<(f32, f32)> {
    d.body.iter().filter_map(|b| b.as_para()).flat_map(|p| p.objects.iter().filter_map(|o| o.frame()).map(|(w, h, _)| (w, h))).collect()
}

fn assert_size(bytes: &[u8], want: (f32, f32)) {
    let d = wordcraft_docx::read(bytes).unwrap();
    let got = sizes(&d);
    assert_eq!(got.len(), 1, "{got:?}");
    let (w, h) = got[0];
    assert!((w - want.0).abs() < 0.05 && (h - want.1).abs() < 0.05, "got {w} x {h}, want {} x {}", want.0, want.1);
}

fn document_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    zip.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn full_page_height_with_absolute_width() {
    assert_size(&one(None, Some(("page", 100_000))), (216.0, 792.0));
}

#[test]
fn shares_of_the_text_area() {
    // 50 % of 450 pt wide, 25 % of 612 pt tall.
    assert_size(&one(Some(("margin", 50_000)), Some(("margin", 25_000))), (225.0, 153.0));
}

#[test]
fn left_and_bottom_margin_areas() {
    assert_size(&one(Some(("leftMargin", 100_000)), Some(("bottomMargin", 100_000))), (90.0, 108.0));
}

#[test]
fn right_and_top_margin_areas() {
    assert_size(&one(Some(("rightMargin", 100_000)), Some(("topMargin", 50_000))), (72.0, 36.0));
}

#[test]
fn zero_percent_keeps_the_extent() {
    // Word writes pctWidth/pctHeight 0 on shapes with an absolute size.
    assert_size(&one(Some(("page", 0)), Some(("page", 0))), (216.0, 72.0));
}

#[test]
fn each_section_sizes_its_own_shapes() {
    // The first section (portrait, its sectPr in the last paragraph's pPr) is empty; the shape sits in
    // the second, landscape 792 x 612 pt.
    let body = format!("<w:p><w:pPr>{SECT}</w:pPr></w:p><w:p>{}</w:p>{LANDSCAPE}", shape(&rel(Some(("page", 40_000)), Some(("page", 100_000)))));
    assert_size(&package(&body), (316.8, 612.0));
}

#[test]
fn relative_height_is_saved_and_reopened() {
    let d = wordcraft_docx::read(&one(None, Some(("page", 100_000)))).unwrap();
    let bytes = wordcraft_docx::write(&d).unwrap();
    let xml = document_xml(&bytes);
    assert!(xml.contains(r#"<wp14:sizeRelV relativeFrom="page"><wp14:pctHeight>100000</wp14:pctHeight></wp14:sizeRelV>"#), "{xml}");
    assert!(xml.contains(r#"cy="10058400""#), "extent should hold the resolved 792 pt: {xml}");
    assert!(xml.contains("xmlns:wp14="), "wp14 must be declared");
    assert!(!xml.contains("wp14:sizeRelH"), "an absolute width writes no sizeRelH");
    assert_size(&bytes, (216.0, 792.0));
}
