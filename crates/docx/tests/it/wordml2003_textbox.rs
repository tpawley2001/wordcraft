//! Word 2003 XML export keeps a floating DrawingML text box (`wps:wsp` with `wps:txbx`) as a VML text box
//! (`w:pict` / `v:textbox` / `w:txbxContent`) at its place and size, with its text (#7358).

use std::io::Write;

use wordcraft_doc::para::{Anchor, Wrap};
use wordcraft_doc::{Document, InlineObject};
use wordcraft_docx::{read_xml, write_wordml2003};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;

const PHRASE: &str = "Unique harbour phrase";

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A 216 x 72 pt text box at (72, 72) pt from the page, square wrap, holding PHRASE.
fn text_box() -> String {
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="2" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>914400</wp:posOffset></wp:positionV><wp:extent cx="2743200" cy="914400"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="1" name="Text Box 1"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="2743200" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>{PHRASE}</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    )
}

fn docx() -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p><w:r><w:t>Before the box.</w:t></w:r>{}</w:p><w:p><w:r><w:t>After the box.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#,
        text_box()
    );
    zip(&[("[Content_Types].xml", types.as_bytes()), ("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())])
}

fn part_text(doc: &Document, id: u32) -> String {
    doc.parts.get(&id).map(|p| p.blocks.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

/// Every drawing holding a text box: its size, float and text-box text.
fn boxes(doc: &Document) -> Vec<(f32, f32, wordcraft_doc::para::Float, String)> {
    doc.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .filter(|o| !matches!(o, InlineObject::NoteRef { .. }))
        .filter_map(|o| {
            let text: String = o.text_boxes().into_iter().map(|id| part_text(doc, id)).collect();
            let (w, h, f) = o.frame()?;
            (!text.is_empty()).then(|| (w, h, f.clone(), text))
        })
        .collect()
}

fn body_text(doc: &Document) -> String {
    doc.body.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_source_docx_has_the_text_box() {
    let d = wordcraft_docx::read(&docx()).unwrap();
    let b = boxes(&d);
    assert_eq!(b.len(), 1, "{b:?}");
    assert!(b[0].3.contains(PHRASE));
}

#[test]
fn a_floating_text_box_survives_word_2003_xml() {
    let d = wordcraft_docx::read(&docx()).unwrap();
    let xml = write_wordml2003(&d).expect("write");
    let s = String::from_utf8_lossy(&xml);
    assert!(s.contains(PHRASE), "the text box's text is missing from the 2003 XML");
    assert!(s.contains("v:textbox") && s.contains("w:txbxContent"), "no VML text box in the 2003 XML");

    let back = read_xml(&xml).expect("read");
    let body = body_text(&back);
    assert!(body.contains("Before the box.") && body.contains("After the box."), "{body:?}");
    let b = boxes(&back);
    assert_eq!(b.len(), 1, "one text box after reopening: {b:?}");
    let (w, h, f, text) = &b[0];
    assert!(text.contains(PHRASE), "{text:?}");
    assert!((w - 216.0).abs() < 0.5 && (h - 72.0).abs() < 0.5, "size {w} x {h}");
    assert_ne!(f.wrap, Wrap::Inline, "the box must stay floating");
    assert_eq!(f.wrap, Wrap::Square);
    assert_eq!((f.h_rel, f.v_rel), (Anchor::Page, Anchor::Page));
    assert!((f.x - 72.0).abs() < 0.5 && (f.y - 72.0).abs() < 0.5, "at {} , {}", f.x, f.y);
}
