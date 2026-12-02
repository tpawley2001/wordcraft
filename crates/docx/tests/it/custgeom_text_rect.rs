//! A custom shape's text rectangle (`a:rect` in `a:custGeom`, ECMA-376 §20.1.9.22): Word shows no
//! text in a custom shape without one, and lays the text out inside it when it is smaller than the
//! shape (#6819).

use wordcraft_doc::connector::TextRect;
use wordcraft_doc::{Document, InlineObject};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;

/// 2 x 1 inch (1828800 x 914400 EMU).
const CX: u32 = 1_828_800;
const CY: u32 = 914_400;

fn package(gd_lst: &str, rect: &str) -> Vec<u8> {
    let geom = format!(
        r#"<a:custGeom><a:avLst/><a:gdLst>{gd_lst}</a:gdLst><a:ahLst/><a:cxnLst/>{rect}<a:pathLst><a:path w="100" h="100"><a:moveTo><a:pt x="50" y="0"/></a:moveTo><a:lnTo><a:pt x="100" y="100"/></a:lnTo><a:lnTo><a:pt x="0" y="100"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom>"#
    );
    let shape = format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="{CX}" cy="{CY}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="1" name="Triangle 1"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{CX}" cy="{CY}"/></a:xfrm>{geom}<a:solidFill><a:srgbClr val="4472C4"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>Shape text</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    );
    let doc = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p>{shape}</w:p></w:body></w:document>"#);
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#;
    crate::fixtures::zip(&[
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
    ])
}

/// The first shape in the body: its text rectangle, and whether its text story is still there.
fn shape(doc: &Document) -> (Option<TextRect>, bool) {
    for b in &doc.body {
        if let Some(p) = b.as_para() {
            for o in &p.objects {
                if let InlineObject::Shape { extra, story, .. } = o {
                    return (extra.text_rect, story.is_some());
                }
            }
        }
    }
    panic!("no shape read");
}

fn read(gd_lst: &str, rect: &str) -> Document {
    wordcraft_docx::read(&package(gd_lst, rect)).expect("read")
}

fn rt(doc: &Document) -> Document {
    wordcraft_docx::read(&wordcraft_docx::write(doc).expect("write")).expect("reread")
}

fn assert_frac(got: Option<TextRect>, want: [f32; 4]) {
    match got {
        Some(TextRect::Frac { l, t, r, b }) => {
            for (g, w, n) in [(l, want[0], "l"), (t, want[1], "t"), (r, want[2], "r"), (b, want[3], "b")] {
                assert!((g - w).abs() < 1e-3, "{n}: got {g}, want {w}");
            }
        }
        other => panic!("want Frac {want:?}, got {other:?}"),
    }
}

#[test]
fn custom_geometry_without_a_text_rectangle_hides_its_text_but_keeps_it() {
    let doc = read("", "");
    assert_eq!(shape(&doc), (Some(TextRect::Hidden), true));
    let again = rt(&doc);
    assert_eq!(shape(&again), (Some(TextRect::Hidden), true), "saved without a:rect and read back the same");
    let xml = String::from_utf8(zip_part(&wordcraft_docx::write(&doc).expect("write"), "word/document.xml")).unwrap();
    assert!(xml.contains("a:custGeom") && !xml.contains("<a:rect"), "no a:rect written for a shape that had none");
}

#[test]
fn the_whole_frame_rectangle_is_the_default() {
    let doc = read("", r#"<a:rect l="l" t="t" r="r" b="b"/>"#);
    assert_eq!(shape(&doc), (None, true));
    let doc = read("", r#"<a:rect l="0" t="0" r="r" b="b"/>"#);
    assert_eq!(shape(&doc), (None, true));
    let xml = String::from_utf8(zip_part(&wordcraft_docx::write(&doc).expect("write"), "word/document.xml")).unwrap();
    assert!(xml.contains(r#"<a:rect l="0" t="0" r="r" b="b"/>"#), "whole-frame rectangle written as before");
}

#[test]
fn literal_coordinates_are_fractions_of_the_extent() {
    // l = cx/4, t = cy/4, r = 3cx/4, b = 3cy/4.
    let doc = read("", r#"<a:rect l="457200" t="228600" r="1371600" b="685800"/>"#);
    assert_frac(shape(&doc).0, [0.25, 0.25, 0.75, 0.75]);
    assert_frac(shape(&rt(&doc)).0, [0.25, 0.25, 0.75, 0.75]);
}

#[test]
fn built_in_guides_resolve() {
    let doc = read("", r#"<a:rect l="wd4" t="hd4" r="hc" b="vc"/>"#);
    assert_frac(shape(&doc).0, [0.25, 0.25, 0.5, 0.5]);
    let doc = read("", r#"<a:rect l="wd8" t="t" r="r" b="hd2"/>"#);
    assert_frac(shape(&doc).0, [0.125, 0.0, 1.0, 0.5]);
}

#[test]
fn own_value_guides_resolve_and_unknown_names_fall_back_to_the_frame() {
    let doc = read(r#"<a:gd name="x1" fmla="val 182880"/><a:gd name="y2" fmla="val 822960"/>"#, r#"<a:rect l="x1" t="t" r="r" b="y2"/>"#);
    assert_frac(shape(&doc).0, [0.1, 0.0, 1.0, 0.9]);
    let doc = read("", r#"<a:rect l="nosuchguide" t="t" r="r" b="b"/>"#);
    assert_eq!(shape(&doc), (None, true));
}

fn zip_part(bytes: &[u8], name: &str) -> Vec<u8> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut f = z.by_name(name).expect("part");
    let mut out = Vec::new();
    f.read_to_end(&mut out).expect("read part");
    out
}
