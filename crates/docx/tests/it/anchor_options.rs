//! Position tab options kept in DOCX (`wp:anchor/@locked`, `@allowOverlap`, `@layoutInCell`, ECMA-376 Part 1
//! §20.4.2.3): Word's Layout dialog › Position › Options › Lock anchor, Allow overlap, Layout in table cell.
use std::io::Read;

use wordcraft_doc::{Document, InlineObject, Pos};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;

fn png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(4, 2, image::Rgba([10, 20, 30, 255]));
    let mut b = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
    b
}

fn package(drawing: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p><w:r><w:drawing>{drawing}</w:drawing></w:r></w:p></w:body></w:document>"#
    );
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdP" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/p.png"/></Relationships>"#;
    let types = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let png = png();
    super::fixtures::zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/p.png", &png),
    ])
}

fn anchored(attrs: &str) -> String {
    format!(
        r#"<wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" {attrs}><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="1270000" cy="635000"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="2" name="Rectangle 2"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor>"#
    )
}

/// (lock_anchor, no_overlap, outside_cell) of every drawing in the body, in order.
fn opts(d: &Document) -> Vec<(bool, bool, bool)> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter().filter_map(|o| o.frame()).map(|(_, _, f)| (f.lock_anchor, f.no_overlap, f.outside_cell)))
        .collect()
}

fn document_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    zip.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

/// The opening `<wp:anchor ...>` tag of each anchor in a saved document.xml.
fn anchor_tags(xml: &str) -> Vec<String> {
    xml.match_indices("<wp:anchor ").map(|(i, _)| xml[i..i + xml[i..].find('>').unwrap() + 1].to_string()).collect()
}

fn read(attrs: &str) -> Vec<(bool, bool, bool)> {
    opts(&wordcraft_docx::read(&package(&anchored(attrs))).unwrap())
}

#[test]
fn anchor_options_are_read() {
    // attrs -> (lock_anchor, no_overlap, outside_cell)
    let cases = [
        (r#"locked="0" layoutInCell="1" allowOverlap="1""#, (false, false, false)),
        (r#"locked="1" layoutInCell="1" allowOverlap="1""#, (true, false, false)),
        (r#"locked="0" layoutInCell="1" allowOverlap="0""#, (false, true, false)),
        (r#"locked="0" layoutInCell="0" allowOverlap="1""#, (false, false, true)),
        (r#"locked="true" layoutInCell="1" allowOverlap="false""#, (true, true, false)),
        (r#"locked="1" layoutInCell="0" allowOverlap="0""#, (true, true, true)),
    ];
    for (attrs, want) in cases {
        assert_eq!(read(attrs), vec![want], "{attrs}");
    }
}

#[test]
fn missing_anchor_options_read_as_word_defaults() {
    // The schema requires them; a file leaving them out is not locked, may overlap, lays out in the cell.
    assert_eq!(read(""), vec![(false, false, false)]);
}

fn shape(lock_anchor: bool, no_overlap: bool) -> InlineObject {
    let float = wordcraft_doc::para::Float { wrap: wordcraft_doc::para::Wrap::Square, lock_anchor, no_overlap, ..Default::default() };
    InlineObject::Shape {
        kind: Default::default(),
        w: 100.0,
        h: 50.0,
        fill: None,
        stroke: Some(wordcraft_doc::props::Rgb(0, 0, 0)),
        stroke_width: 1.0,
        float,
        story: None,
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    }
}

#[test]
fn anchor_options_are_saved_and_reopen() {
    for (lock, no_overlap) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut doc = Document::new();
        doc.insert_object(&Pos::default(), shape(lock, no_overlap), &Default::default()).unwrap();
        let bytes = wordcraft_docx::write(&doc).unwrap();
        let tags = anchor_tags(&document_xml(&bytes));
        assert_eq!(tags.len(), 1, "{tags:?}");
        let want_locked = if lock { r#"locked="1""# } else { r#"locked="0""# };
        let want_overlap = if no_overlap { r#"allowOverlap="0""# } else { r#"allowOverlap="1""# };
        assert!(tags[0].contains(want_locked) && tags[0].contains(want_overlap), "{lock} {no_overlap}: {}", tags[0]);
        let back = opts(&wordcraft_docx::read(&bytes).unwrap());
        assert_eq!(back, vec![(lock, no_overlap, false)], "{lock} {no_overlap}");
    }
}

#[test]
fn a_word_file_round_trips_its_anchor_options() {
    let bytes = package(&anchored(r#"locked="1" layoutInCell="0" allowOverlap="0""#));
    let doc = wordcraft_docx::read(&bytes).unwrap();
    let saved = wordcraft_docx::write(&doc).unwrap();
    let tags = anchor_tags(&document_xml(&saved));
    assert_eq!(tags.len(), 1, "{tags:?}");
    for a in [r#"locked="1""#, r#"layoutInCell="0""#, r#"allowOverlap="0""#] {
        assert!(tags[0].contains(a), "{a}: {}", tags[0]);
    }
}
