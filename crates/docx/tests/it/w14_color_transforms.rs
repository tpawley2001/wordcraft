//! Word 2010 text-effect colours ([MS-DOCX] `EG_ColorTransform` on `w14:srgbClr` / `w14:schemeClr`)
//! apply every transform in document order: tint, shade, satMod, satOff, sat, lum, lumMod, lumOff and
//! hueMod, with the DrawingML meanings (ECMA-376 Part 1 §20.1.2.3). Expected values come from the same
//! HSL maths as `Rgb::modified` on base colour 4472C4.

use std::io::Write;

use wordcraft_doc::wordart::{TextEffects, TextFill};
use wordcraft_doc::{Document, Rgb};

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A document whose one run has `rpr` as its run properties.
fn read(rpr: &str) -> Document {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:body><w:p><w:r><w:rPr>{rpr}</w:rPr><w:t>Effect</w:t></w:r></w:p></w:body></w:document>"#
    );
    wordcraft_docx::read(&zip(&[("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())])).unwrap()
}

fn effects(rpr: &str) -> TextEffects {
    let d = read(rpr);
    let p = d.body.iter().find_map(|b| b.as_para()).expect("paragraph");
    p.runs[0].props.text_effects.as_deref().cloned().expect("text effects")
}

/// The solid text fill colour of a 4472C4 `w14:srgbClr` with `transforms` as its children.
fn solid(transforms: &str) -> Rgb {
    let rpr = format!(r#"<w14:textFill><w14:solidFill><w14:srgbClr w14:val="4472C4">{transforms}</w14:srgbClr></w14:solidFill></w14:textFill>"#);
    match effects(&rpr).fill {
        Some(TextFill::Solid { color, .. }) => color,
        other => panic!("expected a solid fill, got {other:?}"),
    }
}

#[test]
fn tint_and_shade_mix_towards_white_and_black() {
    assert_eq!(solid(r#"<w14:tint w14:val="40000"/>"#), Rgb(180, 199, 231));
    assert_eq!(solid(r#"<w14:shade w14:val="50000"/>"#), Rgb(34, 57, 98));
}

#[test]
fn saturation_transforms() {
    assert_eq!(solid(r#"<w14:satMod w14:val="175000"/>"#), Rgb(20, 100, 244));
    assert_eq!(solid(r#"<w14:satOff w14:val="-20000"/>"#), Rgb(93, 121, 171));
    assert_eq!(solid(r#"<w14:sat w14:val="30000"/>"#), Rgb(95, 122, 169));
}

#[test]
fn luminance_and_hue_transforms() {
    assert_eq!(solid(r#"<w14:lum w14:val="80000"/>"#), Rgb(177, 197, 231));
    assert_eq!(solid(r#"<w14:hueMod w14:val="50000"/>"#), Rgb(91, 196, 68));
    // Unchanged behaviour.
    assert_eq!(solid(r#"<w14:lumMod w14:val="75000"/>"#), Rgb(47, 85, 151));
    assert_eq!(solid(""), Rgb(0x44, 0x72, 0xC4));
}

/// Word's gallery gradients: a stop with shade then satMod.
#[test]
fn gradient_stops_apply_their_transforms_in_order() {
    let rpr = r#"<w14:textFill><w14:gradFill><w14:gsLst><w14:gs w14:pos="0"><w14:srgbClr w14:val="4472C4"><w14:shade w14:val="30000"/><w14:satMod w14:val="115000"/></w14:srgbClr></w14:gs><w14:gs w14:pos="100000"><w14:srgbClr w14:val="4472C4"><w14:tint w14:val="40000"/></w14:srgbClr></w14:gs></w14:gsLst><w14:lin w14:ang="5400000" w14:scaled="0"/></w14:gradFill></w14:textFill>"#;
    match effects(rpr).fill {
        Some(TextFill::Gradient { stops, .. }) => {
            assert_eq!(stops.len(), 2);
            assert_eq!(stops[0].color, Rgb(17, 33, 62));
            assert_eq!(stops[1].color, Rgb(180, 199, 231));
        }
        other => panic!("expected a gradient fill, got {other:?}"),
    }
}

#[test]
fn outline_colour_takes_its_tint() {
    let rpr = r#"<w14:textOutline w14:w="9525" w14:cap="flat" w14:cmpd="sng" w14:algn="ctr"><w14:solidFill><w14:srgbClr w14:val="4472C4"><w14:tint w14:val="40000"/></w14:srgbClr></w14:solidFill><w14:prstDash w14:val="solid"/><w14:round/></w14:textOutline>"#;
    let outline = effects(rpr).outline.expect("outline");
    assert_eq!(outline.color, Some(Rgb(180, 199, 231)));
}
