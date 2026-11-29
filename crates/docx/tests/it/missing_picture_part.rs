//! A picture whose image part can't be found keeps its place and size (Word-measured: Word keeps
//! the drawing's extent as an empty "can't be displayed" frame, and its own save writes the blip
//! with no relationship, `<a:blip/>`, ECMA-376 Part 1 §20.1.8.13 `CT_Blip`: both relationship
//! attributes are optional). Original synthetic packages.
use std::io::{Read, Write};
use wordcraft_doc::{Document, InlineObject};

/// 288 x 144 pt.
const CX: u32 = 3_657_600;
const CY: u32 = 1_828_800;

fn package(blip: &str, with_rel: bool) -> Vec<u8> {
    let pic = format!(
        r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{CX}" cy="{CY}"/><wp:docPr id="1" name="Picture 1" descr="gone"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="Picture 1"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill>{blip}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{CX}" cy="{CY}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    );
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body><w:p><w:r><w:t>Before</w:t></w:r></w:p><w:p>{pic}</w:p><w:p><w:r><w:t>After</w:t></w:r></w:p><w:sectPr/></w:body></w:document>"#
    );
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = if with_rel {
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#
    } else {
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#
    };
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    // The image part itself is never stored.
    zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
    ])
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn entry(bytes: &[u8], name: &str) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut f = z.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).unwrap();
    Some(s)
}

fn names(bytes: &[u8]) -> Vec<String> {
    let z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    z.file_names().map(str::to_string).collect()
}

/// The picture objects (width, height) in the document's paragraphs.
fn pictures(d: &Document) -> Vec<(f32, f32)> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects_with_offsets().map(|(_, o)| o.clone()).collect::<Vec<_>>())
        .filter_map(|o| match o {
            InlineObject::Image { w, h, .. } => Some((w, h)),
            _ => None,
        })
        .collect()
}

fn assert_frame(d: &Document, case: &str) {
    let p = pictures(d);
    assert_eq!(p.len(), 1, "{case}: the picture keeps its place: {p:?}");
    let (w, h) = p[0];
    assert!((w - 288.0).abs() < 0.1 && (h - 144.0).abs() < 0.1, "{case}: the picture keeps its size, got {w} x {h}");
}

/// m1: the relationship is there, its part is not.
#[test]
fn a_picture_whose_part_is_missing_keeps_its_place_and_size() {
    let d = wordcraft_docx::read(&package(r#"<a:blip r:embed="rId4"/>"#, true)).unwrap();
    assert_frame(&d, "missing part");
    assert_eq!(d.missing_pictures.list.len(), 1, "still reported as missing");
}

/// m3: the blip names a relationship the part doesn't have.
#[test]
fn a_picture_with_an_unknown_relationship_keeps_its_place_and_size() {
    let d = wordcraft_docx::read(&package(r#"<a:blip r:embed="rId9"/>"#, false)).unwrap();
    assert_frame(&d, "unknown rId");
    assert_eq!(d.missing_pictures.list.len(), 1, "still reported as missing");
}

/// m2: a blip with neither r:embed nor r:link (what Word itself saves for such a picture).
#[test]
fn a_blip_with_no_relationship_keeps_its_place_and_size() {
    let d = wordcraft_docx::read(&package("<a:blip/>", false)).unwrap();
    assert_frame(&d, "no r:embed");
}

/// Saved as Word saves it: the extent, `<a:blip/>`, and no image relationship or media part.
#[test]
fn a_missing_picture_is_saved_as_an_empty_blip_and_reopens_the_same() {
    for (case, blip, rel) in [
        ("missing part", r#"<a:blip r:embed="rId4"/>"#, true),
        ("unknown rId", r#"<a:blip r:embed="rId9"/>"#, false),
        ("no r:embed", "<a:blip/>", false),
    ] {
        let d = wordcraft_docx::read(&package(blip, rel)).unwrap();
        let bytes = wordcraft_docx::write(&d).unwrap();
        let xml = entry(&bytes, "word/document.xml").unwrap();
        assert!(xml.contains("<a:blip/>"), "{case}: the blip is written with no relationship: {xml}");
        assert!(!xml.contains("r:embed=") && !xml.contains("r:link="), "{case}: no relationship id is written");
        assert!(xml.contains(&format!(r#"cx="{CX}" cy="{CY}""#)), "{case}: the extent is kept");
        let rels = entry(&bytes, "word/_rels/document.xml.rels").unwrap_or_default();
        assert!(!rels.contains("relationships/image\""), "{case}: no image relationship: {rels}");
        assert!(!names(&bytes).iter().any(|n| n.starts_with("word/media/")), "{case}: no media part is invented");
        let again = wordcraft_docx::read(&bytes).unwrap();
        assert_frame(&again, case);
    }
}
