//! Shape Format › Shape Effects › Bevel: No Bevel and Word's twelve presets (6 × 6 pt), set by
//! `shape.effects {"bevel": ..}`, kept in DOCX as `a:sp3d/a:bevelT` (ECMA-376 §20.1.5.12, §20.1.5.3)
//! after a `a:scene3d`. Synthetic DOCX fixture: one anchored rectangle.

#![allow(clippy::unreachable)]

use std::io::{Read, Write};

use serde_json::{Value, json};
use wordcraft_doc::InlineObject;
use wordcraft_doc::effects::{BEVEL_PRESETS, Bevel, BevelPreset, MAX_BEVEL};

use crate::Session;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;

/// A DOCX with one rectangle named "Box"; `sp3d` goes into its `wps:spPr` after the geometry.
fn docx(sp3d: &str) -> Vec<u8> {
    let shape = format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="2" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="914400" cy="457200"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="1" name="Box"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="4472C4"/></a:solidFill>{sp3d}</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    );
    let doc = format!(
        r#"<w:document {NS}><w:body><w:p>{shape}<w:r><w:t>Text</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let files = [
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string(),
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string(),
        ),
        ("word/document.xml", doc),
    ];
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in files {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(body.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn session(sp3d: &str) -> Session {
    Session::new(wordcraft_docx::read(&docx(sp3d)).expect("read"))
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// Select the rectangle.
fn pick(s: &mut Session) {
    let pane = run(s, "arrange.selectionPane", json!({}));
    let index = pane.as_array().unwrap().iter().position(|e| e["name"] == json!("Box")).unwrap_or_else(|| panic!("Box in {pane}"));
    run(s, "arrange.selectObject", json!({"index": index}));
}

/// The effects of the document's only shape.
fn effects(s: &Session) -> wordcraft_doc::effects::ShapeEffects {
    let mut found = None;
    s.doc.objects_in_reading_order(&mut |o| {
        if let InlineObject::Shape { effects, .. } = o {
            found.get_or_insert(*effects);
        }
    });
    found.expect("the document has its shape")
}

/// The bevel of the document's only shape.
fn bevel(s: &Session) -> Option<Bevel> {
    effects(s).bevel
}

/// `word/document.xml` of the session saved as DOCX.
fn saved_xml(s: &Session) -> String {
    let bytes = wordcraft_docx::write(&s.doc).expect("write");
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn b(preset: BevelPreset, width: f32, height: f32) -> Option<Bevel> {
    Some(Bevel { preset, width, height })
}

#[test]
fn gallery_lists_words_twelve_presets_in_order() {
    let labels: Vec<&str> = BEVEL_PRESETS.iter().map(|p| p.2).collect();
    assert_eq!(
        labels,
        ["Circle", "Relaxed Inset", "Cross", "Cool Slant", "Angle", "Soft Round", "Convex", "Slope", "Divot", "Riblet", "Hard Edge", "Art Deco"]
    );
}

#[test]
fn every_preset_id_sets_a_six_by_six_point_bevel() {
    let mut s = session("");
    pick(&mut s);
    for (preset, id, _) in BEVEL_PRESETS {
        run(&mut s, "shape.effects", json!({"bevel": id}));
        assert_eq!(bevel(&s), b(preset, 6.0, 6.0), "{id}");
        assert_eq!(Bevel::preset(id), b(preset, 6.0, 6.0), "Bevel::preset({id})");
    }
    assert_eq!(Bevel::preset("bogus"), None);
}

#[test]
fn no_bevel_and_none_remove_it_and_undo_puts_it_back() {
    let mut s = session("");
    pick(&mut s);
    run(&mut s, "shape.effects", json!({"bevel": "artDeco"}));
    run(&mut s, "shape.effects", json!({"bevel": null}));
    assert_eq!(bevel(&s), None, "null removes the bevel");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(bevel(&s), b(BevelPreset::ArtDeco, 6.0, 6.0), "undo restores it");
    run(&mut s, "shape.effects", json!({"bevel": "none"}));
    assert_eq!(bevel(&s), None, "\"none\" removes the bevel");
}

#[test]
fn an_object_sets_preset_width_and_height() {
    let mut s = session("");
    pick(&mut s);
    run(&mut s, "shape.effects", json!({"bevel": {"preset": "slope", "width": 3.0, "height": 1.5}}));
    assert_eq!(bevel(&s), b(BevelPreset::Slope, 3.0, 1.5));
    run(&mut s, "shape.effects", json!({"bevel": {"width": 9.0}}));
    assert_eq!(bevel(&s), b(BevelPreset::Circle, 9.0, 6.0), "missing keys take Bevel::default()");
}

#[test]
fn other_effects_are_left_alone() {
    let mut s = session("");
    pick(&mut s);
    run(&mut s, "shape.effects", json!({"glow": 8.0}));
    run(&mut s, "shape.effects", json!({"bevel": "cross"}));
    let glow = effects(&s).glow;
    assert_eq!(glow.map(|g| g.size), Some(8.0), "glow kept");
    assert_eq!(bevel(&s), b(BevelPreset::Cross, 6.0, 6.0));
}

#[test]
fn an_unknown_preset_is_a_parameter_error() {
    let mut s = session("");
    pick(&mut s);
    assert!(s.run("shape.effects", &json!({"bevel": "bogus"})).is_err());
    assert_eq!(bevel(&s), None);
}

#[test]
fn sanitized_clamps_and_replaces_non_finite_sizes() {
    let x = Bevel { preset: BevelPreset::Angle, width: f32::NAN, height: 2000.0 }.sanitized();
    assert_eq!(x.preset, BevelPreset::Angle);
    assert_eq!(x.width, 6.0, "non-finite -> 6 pt");
    assert_eq!(x.height, MAX_BEVEL);
    assert_eq!(Bevel { preset: BevelPreset::Angle, width: -1.0, height: 2.0 }.sanitized().width, 0.0);
}

/// Opening: w/h in EMU (12700 per point, missing = 76200), prst missing or unknown = circle.
#[test]
fn docx_bevels_open_with_their_size_and_preset() {
    let cases = [
        (r#"<a:sp3d><a:bevelT w="95250" h="31750"/></a:sp3d>"#, b(BevelPreset::Circle, 7.5, 2.5)),
        (r#"<a:sp3d><a:bevelT w="38100" h="31750"/></a:sp3d>"#, b(BevelPreset::Circle, 3.0, 2.5)),
        (r#"<a:sp3d><a:bevelT prst="hardEdge"/></a:sp3d>"#, b(BevelPreset::HardEdge, 6.0, 6.0)),
        (r#"<a:sp3d><a:bevelT w="50800" prst="bogus"/></a:sp3d>"#, b(BevelPreset::Circle, 4.0, 6.0)),
        (
            r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d><a:bevelT w="63500" h="25400" prst="relaxedInset"/></a:sp3d>"#,
            b(BevelPreset::RelaxedInset, 5.0, 2.0),
        ),
        (r#"<a:sp3d extrusionH="12700"/>"#, None),
        ("", None),
    ];
    for (xml, want) in cases {
        assert_eq!(bevel(&session(xml)), want, "{xml}");
    }
}

#[test]
fn docx_save_writes_scene3d_then_sp3d_after_the_effect_list() {
    let mut s = session("");
    pick(&mut s);
    run(&mut s, "shape.effects", json!({"glow": 5.0}));
    run(&mut s, "shape.effects", json!({"bevel": {"preset": "coolSlant", "width": 7.5, "height": 2.5}}));
    let xml = saved_xml(&s);
    assert!(xml.contains(r#"<a:bevelT w="95250" h="31750" prst="coolSlant"/>"#), "{xml}");
    let at = |tag: &str| xml.find(tag).unwrap_or_else(|| panic!("{tag} in {xml}"));
    assert!(at("<a:effectLst") < at("<a:scene3d>"), "effectLst before scene3d");
    assert!(at("<a:scene3d>") < at("<a:sp3d>"), "scene3d before sp3d");
    assert!(xml.contains(r#"<a:camera prst="orthographicFront"/>"#));
    assert!(xml.contains(r#"<a:lightRig rig="threePt" dir="t"/>"#));
}

#[test]
fn docx_save_omits_default_size_and_circle() {
    let mut s = session("");
    pick(&mut s);
    run(&mut s, "shape.effects", json!({"bevel": "circle"}));
    assert!(saved_xml(&s).contains("<a:sp3d><a:bevelT/></a:sp3d>"));
    run(&mut s, "shape.effects", json!({"bevel": "divot"}));
    assert!(saved_xml(&s).contains(r#"<a:sp3d><a:bevelT prst="divot"/></a:sp3d>"#));
}

#[test]
fn docx_round_trip_keeps_the_bevel() {
    let s = session(r#"<a:sp3d><a:bevelT w="95250" h="31750" prst="riblet"/></a:sp3d>"#);
    let again = Session::new(wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap());
    assert_eq!(bevel(&again), b(BevelPreset::Riblet, 7.5, 2.5));
}

#[test]
fn shapes_without_a_bevel_write_no_3d_elements() {
    let s = session("");
    let xml = saved_xml(&s);
    assert!(!xml.contains("a:sp3d") && !xml.contains("a:scene3d"), "{xml}");
}
