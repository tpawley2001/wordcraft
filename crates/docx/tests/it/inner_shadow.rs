//! A shape's inner shadow (`a:innerShdw`, ECMA-376 Part 1 §20.1.8.40) survives open and save, written in
//! CT_EffectList order (§20.1.8.26: glow, innerShdw, outerShdw, …, softEdge).

use wordcraft_doc::effects::{Glow, InnerShadow, Shadow, ShapeEffects};
use wordcraft_doc::fill::Fill;
use wordcraft_doc::para::{Float, ShapeKind};
use wordcraft_doc::props::{CharProps, Rgb};
use wordcraft_doc::{Document, InlineObject, Paragraph, para_block};

fn shape(effects: ShapeEffects) -> InlineObject {
    InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w: 100.0,
        h: 50.0,
        fill: Some(Fill::solid(Rgb(0x15, 0x60, 0x82))),
        stroke: None,
        stroke_width: 0.0,
        float: Float::default(),
        story: None,
        freeform: None,
        effects,
        extra: Default::default(),
    }
}

fn save(effects: ShapeEffects) -> (Vec<u8>, String) {
    let mut p = Paragraph::with_text("x", CharProps::default());
    p.insert_object(1, shape(effects), &CharProps::default()).unwrap();
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    let bytes = wordcraft_docx::write(&d).expect("write");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    (bytes, xml)
}

fn effects_of(bytes: &[u8]) -> ShapeEffects {
    let d = wordcraft_docx::read(bytes).expect("read");
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .find_map(|o| match o {
            InlineObject::Shape { effects, .. } => Some(*effects),
            _ => None,
        })
        .expect("a shape")
}

#[test]
fn inside_top_left_writes_words_preset_xml_and_reads_back() {
    let fx = ShapeEffects { inner_shadow: InnerShadow::preset("insideTopLeft"), ..Default::default() };
    let (bytes, xml) = save(fx);
    assert!(xml.contains(r#"<a:innerShdw blurRad="63500" dist="50800" dir="2700000"><a:srgbClr val="000000"><a:alpha val="50000"/>"#), "{xml}");
    assert!(!xml.contains("a:outerShdw"), "{xml}");
    assert_eq!(effects_of(&bytes), fx);
}

#[test]
fn inside_center_writes_blur_only() {
    let fx = ShapeEffects { inner_shadow: InnerShadow::preset("insideCenter"), ..Default::default() };
    let (bytes, xml) = save(fx);
    assert!(xml.contains(r#"<a:innerShdw blurRad="114300">"#), "{xml}");
    assert_eq!(effects_of(&bytes), fx);
}

#[test]
// Other effects (reflection, bevel) may join ShapeEffects: keep the update.
#[allow(clippy::needless_update)]
fn inner_shadow_sits_between_glow_and_outer_shadow() {
    let fx = ShapeEffects {
        shadow: Some(Shadow::default()),
        glow: Some(Glow::default()),
        soft_edge: Some(2.0),
        inner_shadow: InnerShadow::preset("insideBottom"),
        ..Default::default()
    };
    let (bytes, xml) = save(fx);
    let at = |t: &str| xml.find(t).unwrap_or_else(|| panic!("{t} missing: {xml}"));
    assert!(at("<a:glow ") < at("<a:innerShdw ") && at("<a:innerShdw ") < at("<a:outerShdw ") && at("<a:outerShdw ") < at("<a:softEdge "), "{xml}");
    assert_eq!(xml.matches("<a:innerShdw ").count(), 1, "{xml}");
    assert_eq!(effects_of(&bytes), fx);
}

#[test]
fn every_preset_round_trips() {
    for (id, _) in wordcraft_doc::effects::INNER_SHADOW_PRESETS {
        let fx = ShapeEffects { inner_shadow: InnerShadow::preset(id), ..Default::default() };
        let (bytes, _) = save(fx);
        let got = effects_of(&bytes).inner_shadow.unwrap();
        let want = fx.inner_shadow.unwrap();
        assert!((got.angle - want.angle).abs() < 1e-3, "{id}: {got:?}");
        assert_eq!((got.blur, got.distance, got.transparency, got.color), (want.blur, want.distance, want.transparency, want.color), "{id}");
    }
}
