//! An outer shadow's scale, skew and alignment (`a:outerShdw` `sx`, `sy`, `kx`, `ky`, `algn`, ECMA-376 Part 1
//! §20.1.8.49) survive open and save; Word's Perspective: Upper Left preset writes Word's own XML.

use wordcraft_doc::effects::{Shadow, ShadowAlign, ShapeEffects};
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

/// The `<a:outerShdw …>` start tag of `xml`.
fn outer_tag(xml: &str) -> &str {
    let at = xml.find("<a:outerShdw ").unwrap_or_else(|| panic!("no outerShdw: {xml}"));
    let end = at + xml[at..].find('>').unwrap();
    &xml[at..=end]
}

#[test]
fn perspective_upper_left_writes_words_attributes_and_reads_back() {
    let fx = ShapeEffects { shadow: Shadow::preset("perspectiveUpperLeft"), ..Default::default() };
    assert!(fx.shadow.is_some(), "the preset exists");
    let (bytes, xml) = save(fx);
    let tag = outer_tag(&xml);
    for want in [r#"blurRad="76200""#, r#"dir="13500000""#, r#"sy="23000""#, r#"kx="1200000""#, r#"algn="br""#, r#"rotWithShape="0""#] {
        assert!(tag.contains(want), "{want} missing in {tag}");
    }
    assert!(!tag.contains(" sx=") && !tag.contains(" ky="), "default scale/skew are left out: {tag}");
    assert!(xml.contains(r#"<a:alpha val="20000"/>"#), "{xml}");
    assert_eq!(effects_of(&bytes), fx);
}

#[test]
fn any_scale_skew_and_alignment_round_trip() {
    let s = Shadow {
        scale_x: -80.0,
        scale_y: -18.0,
        skew_x: 0.0,
        skew_y: 12.5,
        align: Some(ShadowAlign::TopRight),
        blur: 30.0,
        distance: 23.0,
        angle: 90.0,
        ..Shadow::default()
    };
    let fx = ShapeEffects { shadow: Some(s), ..Default::default() };
    let (bytes, xml) = save(fx);
    let tag = outer_tag(&xml);
    for want in [r#"sx="-80000""#, r#"sy="-18000""#, r#"ky="750000""#, r#"algn="tr""#] {
        assert!(tag.contains(want), "{want} missing in {tag}");
    }
    assert!(!tag.contains(" kx="), "{tag}");
    let got = effects_of(&bytes).shadow.unwrap();
    assert_eq!((got.scale_x, got.scale_y, got.skew_x, got.skew_y, got.align), (-80.0, -18.0, 0.0, 12.5, Some(ShadowAlign::TopRight)));
    assert_eq!(effects_of(&bytes), fx);
}

#[test]
fn a_plain_shadow_writes_no_scale_or_skew_and_reopens_equal() {
    let fx = ShapeEffects { shadow: Some(Shadow::default()), ..Default::default() };
    let (bytes, xml) = save(fx);
    let tag = outer_tag(&xml);
    for gone in [" sx=", " sy=", " kx=", " ky="] {
        assert!(!tag.contains(gone), "{gone} in {tag}");
    }
    assert_eq!(effects_of(&bytes), fx, "align stays None when the file's algn is the derived one");
}

#[test]
fn every_perspective_preset_round_trips() {
    for (id, _) in wordcraft_doc::effects::PERSPECTIVE_SHADOW_PRESETS {
        let fx = ShapeEffects { shadow: Shadow::preset(id), ..Default::default() };
        assert!(fx.shadow.is_some(), "{id}");
        let (bytes, _) = save(fx);
        let (got, want) = (effects_of(&bytes).shadow.unwrap(), fx.shadow.unwrap());
        assert!((got.angle - want.angle).abs() < 1e-3 && (got.skew_x - want.skew_x).abs() < 1e-3, "{id}: {got:?}");
        assert_eq!((got.scale_x, got.scale_y, got.blur, got.transparency), (want.scale_x, want.scale_y, want.blur, want.transparency), "{id}");
    }
}
