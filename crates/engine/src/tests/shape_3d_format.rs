//! Format Shape › Effects › 3-D Format and 3-D Rotation: `shape.effects {"three_d": ..}` merges
//! partial keys into the shape's `Shape3d` (camera rotation `lon`/`lat`/`rev` in 60000ths of a
//! degree, ECMA-376 §20.1.5.5; `a:sp3d`, §20.1.5.12); `"three_d": null` is Word's Reset (clears
//! the 3-D settings and the top bevel). Synthetic DOCX fixture: one anchored rectangle.

#![allow(clippy::unreachable)]

use std::io::Write;

use serde_json::{Value, json};
use wordcraft_doc::InlineObject;
use wordcraft_doc::effects::{Bevel, BevelPreset, MAX_DEPTH};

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



fn b(preset: BevelPreset, width: f32, height: f32) -> Option<Bevel> {
    Some(Bevel { preset, width, height })
}

fn three_d(s: &Session) -> wordcraft_doc::effects::Shape3d {
    effects(s).three_d.expect("the shape has 3-D settings")
}

fn reopened(s: &Session) -> Session {
    Session::new(wordcraft_docx::read(&wordcraft_docx::write(&s.doc).expect("write")).expect("read"))
}

#[test]
fn depth_merges_and_survives_a_round_trip() {
    let mut s = session("");
    pick(&mut s);
    run(&mut s, "shape.effects", json!({"three_d": {"depth": {"size": 10}}}));
    let t = three_d(&s);
    assert_eq!(t.depth, 10.0);
    assert_eq!((t.contour, t.z), (0.0, 0.0));
    assert_eq!(three_d(&reopened(&s)).depth, 10.0, "kept on save and reopen");
    // A second call merges: the depth stays, X Rotation is the camera's longitude.
    run(&mut s, "shape.effects", json!({"three_d": {"x": 40}}));
    let t = three_d(&s);
    assert_eq!(t.depth, 10.0);
    assert_eq!(t.camera.rot.map(|r| r.lon), Some(40 * 60_000));
    run(&mut s, "shape.effects", json!({"three_d": {"y": 15, "z_rot": 370}}));
    let r = three_d(&s).camera.rot.expect("rotation");
    assert_eq!((r.lon, r.lat, r.rev), (40 * 60_000, 15 * 60_000, 10 * 60_000), "angles wrap below a full turn");
}

#[test]
fn hostile_sizes_are_clamped() {
    let mut s = session("");
    pick(&mut s);
    run(&mut s, "shape.effects", json!({"three_d": {"depth": {"size": 1e9}, "contour": {"size": -5}, "distance": -1e9}}));
    let t = three_d(&s);
    assert_eq!(t.depth, MAX_DEPTH);
    assert_eq!(t.contour, 0.0);
    assert_eq!(t.z, -MAX_DEPTH);
}

#[test]
fn top_bevel_and_reset() {
    let mut s = session("");
    pick(&mut s);
    run(&mut s, "shape.effects", json!({"three_d": {"top_bevel": {"preset": "circle", "width": 6, "height": 6}, "depth": {"size": 4}}}));
    assert_eq!(effects(&s).bevel, b(BevelPreset::Circle, 6.0, 6.0));
    run(&mut s, "shape.effects", json!({"three_d": null}));
    let e = effects(&s);
    assert_eq!((e.bevel, e.three_d), (None, None), "Reset clears the 3-D settings and the top bevel");
    // One undo brings both back.
    run(&mut s, "edit.undo", json!({}));
    let e = effects(&s);
    assert!(e.bevel.is_some() && e.three_d.map(|t| t.depth) == Some(4.0), "{e:?}");
}
