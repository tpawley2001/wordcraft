//! A run's 3-D text effects ([MS-DOCX] §2.6.1.20 `w14:props3d`, §2.6.1.22 `w14:scene3d`) survive
//! open and save: bevels, depth, contour, material and lighting. Word writes the camera as
//! orthographicFront and ignores it on read.

use std::io::{Read, Write};

use wordcraft_doc::Document;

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
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:body><w:p><w:r><w:rPr>{rpr}</w:rPr><w:t>Raised</w:t></w:r></w:p></w:body></w:document>"#
    );
    wordcraft_docx::read(&zip(&[("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())])).unwrap()
}

fn saved_xml(d: &Document) -> String {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

/// The first start tag of `name` in `xml` (up to its `>`).
fn tag<'a>(xml: &'a str, name: &str) -> &'a str {
    let at = xml.find(&format!("<{name}")).unwrap_or_else(|| panic!("{name} written in {xml}"));
    &xml[at..at + xml[at..].find('>').unwrap()]
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let k = format!(" {name}=\"");
    let at = tag.find(&k)? + k.len();
    Some(tag[at..at + tag[at..].find('"')?].to_string())
}

/// The run's text effects as JSON (the model's serde names: `bevel`, `threeD`).
fn effects_json(d: &Document) -> serde_json::Value {
    let p = d.body.iter().find_map(|b| b.as_para()).expect("paragraph");
    serde_json::to_value(p.runs[0].props.text_effects.as_deref().expect("text effects")).unwrap()
}

fn close(v: &serde_json::Value, want: f64) -> bool {
    v.as_f64().is_some_and(|f| (f - want).abs() < 0.01)
}

const WORD_3D: &str = r#"<w14:scene3d><w14:camera w14:prst="orthographicFront"/><w14:lightRig w14:rig="threePt" w14:dir="t"><w14:rot w14:lat="0" w14:lon="0" w14:rev="6000000"/></w14:lightRig></w14:scene3d><w14:props3d w14:extrusionH="57150" w14:contourW="12700" w14:prstMaterial="metal"><w14:bevelT w14:w="38100" w14:h="38100" w14:prst="circle"/><w14:bevelB w14:w="25400" w14:h="12700" w14:prst="angle"/><w14:extrusionClr><w14:srgbClr w14:val="FF0000"/></w14:extrusionClr><w14:contourClr><w14:srgbClr w14:val="0000FF"/></w14:contourClr></w14:props3d>"#;

#[test]
fn words_3d_text_effects_are_read() {
    let j = effects_json(&read(WORD_3D));
    assert!(close(&j["bevel"]["width"], 3.0) && close(&j["bevel"]["height"], 3.0), "{j}");
    assert!(close(&j["threeD"]["depth"], 4.5), "{j}");
    assert!(close(&j["threeD"]["contour"], 1.0), "{j}");
    assert!(close(&j["threeD"]["bottomBevel"]["width"], 2.0) && close(&j["threeD"]["bottomBevel"]["height"], 1.0), "{j}");
}

#[test]
fn words_3d_text_effects_are_saved() {
    let xml = saved_xml(&read(WORD_3D));
    let props = tag(&xml, "w14:props3d");
    assert_eq!(attr(props, "w14:extrusionH").as_deref(), Some("57150"), "{props}");
    assert_eq!(attr(props, "w14:contourW").as_deref(), Some("12700"), "{props}");
    assert_eq!(attr(props, "w14:prstMaterial").as_deref(), Some("metal"), "{props}");
    let top = tag(&xml, "w14:bevelT");
    assert_eq!((attr(top, "w14:w"), attr(top, "w14:h"), attr(top, "w14:prst")), (Some("38100".into()), Some("38100".into()), Some("circle".into())));
    let bottom = tag(&xml, "w14:bevelB");
    assert_eq!(
        (attr(bottom, "w14:w"), attr(bottom, "w14:h"), attr(bottom, "w14:prst")),
        (Some("25400".into()), Some("12700".into()), Some("angle".into()))
    );
    let depth_clr = &xml[xml.find("<w14:extrusionClr").expect("extrusionClr")..];
    assert_eq!(attr(tag(depth_clr, "w14:srgbClr"), "w14:val").as_deref(), Some("FF0000"));
    let contour_clr = &xml[xml.find("<w14:contourClr").expect("contourClr")..];
    assert_eq!(attr(tag(contour_clr, "w14:srgbClr"), "w14:val").as_deref(), Some("0000FF"));
    let rig = tag(&xml, "w14:lightRig");
    assert_eq!((attr(rig, "w14:rig"), attr(rig, "w14:dir")), (Some("threePt".into()), Some("t".into())));
    assert_eq!(attr(tag(&xml, "w14:rot"), "w14:rev").as_deref(), Some("6000000"));
    assert!(xml.find("<w14:scene3d").unwrap() < xml.find("<w14:props3d").unwrap(), "scene3d before props3d");
}

#[test]
fn the_camera_is_always_orthographic_front() {
    let xml = saved_xml(&read(&WORD_3D.replace("orthographicFront", "perspectiveLeft")));
    assert_eq!(attr(tag(&xml, "w14:camera"), "w14:prst").as_deref(), Some("orthographicFront"));
}

#[test]
fn saved_in_schema_order() {
    let glow = r#"<w14:glow w14:rad="63500"><w14:srgbClr w14:val="00B050"/></w14:glow>"#;
    let lig = r#"<w14:ligatures w14:val="standard"/>"#;
    let xml = saved_xml(&read(&format!("{glow}{WORD_3D}{lig}")));
    let at = |n: &str| xml.find(n).unwrap_or_else(|| panic!("{n} written"));
    assert!(at("<w14:glow") < at("<w14:scene3d"), "glow before scene3d");
    assert!(at("<w14:scene3d") < at("<w14:props3d"), "scene3d before props3d");
    assert!(at("<w14:props3d") < at("<w14:ligatures"), "props3d before ligatures");
}

#[test]
fn a_huge_extrusion_is_clamped_not_a_panic() {
    let d = read(&WORD_3D.replace("w14:extrusionH=\"57150\"", "w14:extrusionH=\"99999999999999\""));
    let j = effects_json(&d);
    let depth = j["threeD"]["depth"].as_f64().expect("depth read");
    assert!(depth.is_finite() && depth > 4.5, "{j}");
    let _ = saved_xml(&d);
}

#[test]
fn a_plain_run_writes_no_3d() {
    let xml = saved_xml(&read(r#"<w:b/>"#));
    assert!(!xml.contains("w14:scene3d") && !xml.contains("w14:props3d"));
}
