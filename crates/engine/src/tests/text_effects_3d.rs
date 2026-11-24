//! Format Text Effects › 3-D Format through `format.textEffects` (`three_d`), as in Word.

use serde_json::json;
use wordcraft_doc::effects::{Bevel, BevelPreset, LightRigType, MAX_BEVEL, Material};
use wordcraft_doc::props::CharProps;
use wordcraft_doc::wordart::TextEffects;
use wordcraft_doc::{Document, Paragraph, Pos, Rgb, para_block};

use crate::Session;

/// Body text "Hello world" with "Hello" selected.
fn hello() -> Session {
    let mut d = Document::new();
    d.body = vec![para_block(Paragraph::with_text("Hello world", CharProps::default()))];
    let mut s = Session::new(d);
    s.run("select.range", &json!({"anchor": Pos::body(0, 0), "focus": Pos::body(0, 5)})).unwrap();
    s
}

fn run(s: &mut Session, v: serde_json::Value) {
    s.run("format.textEffects", &v).unwrap_or_else(|e| panic!("{v}: {e}"));
}

fn fx_at(s: &Session, off: usize) -> Option<TextEffects> {
    s.doc.para_at(&Pos::body(0, 0)).unwrap().props_at(off).text_effects.as_deref().cloned()
}

#[test]
fn three_d_format_is_set_merged_and_cleared() {
    let mut s = hello();
    run(
        &mut s,
        json!({"three_d": {
            "top_bevel": {"preset": "angle", "width": 3, "height": 2},
            "depth": {"size": 4.5, "color": "FF0000"},
            "contour": {"size": 1, "color": "00B050"},
            "material": "metal",
            "lighting": "balanced"
        }}),
    );
    let fx = fx_at(&s, 0).expect("Hello has effects");
    assert_eq!(fx.bevel, Some(Bevel { preset: BevelPreset::Angle, width: 3.0, height: 2.0 }));
    let d = fx.three_d.expect("3-D settings");
    assert_eq!(d.depth, 4.5);
    assert_eq!(d.depth_color, Some(Rgb(0xFF, 0, 0)));
    assert_eq!(d.contour, 1.0);
    assert_eq!(d.contour_color, Some(Rgb(0, 0xB0, 0x50)));
    assert_eq!(d.material, Material::Metal);
    assert_eq!(d.light.rig, LightRigType::Balanced);
    assert!(fx_at(&s, 7).is_none(), "' world' is not selected");

    // A key left out keeps its value.
    run(&mut s, json!({"three_d": {"material": "plastic"}}));
    let fx = fx_at(&s, 0).unwrap();
    let d = fx.three_d.unwrap();
    assert_eq!(d.material, Material::Plastic);
    assert_eq!(d.depth, 4.5);
    assert_eq!(fx.bevel.map(|b| b.preset), Some(BevelPreset::Angle));

    // Bottom bevel with the default size.
    run(&mut s, json!({"three_d": {"bottom_bevel": {"preset": "circle"}}}));
    let d = fx_at(&s, 0).unwrap().three_d.unwrap();
    assert_eq!(d.bottom_bevel, Some(Bevel { preset: BevelPreset::Circle, ..Bevel::default() }));

    // null clears all of 3-D Format; nothing else was set, so no effects are left.
    run(&mut s, json!({"three_d": null}));
    assert!(fx_at(&s, 0).is_none(), "{:?}", fx_at(&s, 0));
}

#[test]
fn three_d_values_are_capped() {
    let mut s = hello();
    run(&mut s, json!({"three_d": {"top_bevel": {"width": 1e9}}}));
    let fx = fx_at(&s, 0).unwrap();
    assert_eq!(fx.bevel.map(|b| b.width), Some(MAX_BEVEL));
}

#[test]
fn bad_three_d_values_and_rotation_keys_are_refused() {
    let mut s = hello();
    run(&mut s, json!({"three_d": {"depth": {"size": 2}}}));
    let before = s.doc.clone();
    for v in [
        json!({"three_d": {"material": "bogus"}}),
        json!({"three_d": 5}),
        json!({"three_d": {"x": 30}}),
        json!({"three_d": {"preset": "isometricTopUp"}}),
    ] {
        assert!(s.run("format.textEffects", &v).is_err(), "{v} must be refused");
        assert!(s.doc == before, "{v} changed the document");
    }
}

#[test]
fn three_d_keeps_the_other_effects() {
    let mut s = hello();
    run(&mut s, json!({"glow": 5}));
    run(&mut s, json!({"three_d": {"depth": {"size": 2}}}));
    let fx = fx_at(&s, 0).unwrap();
    assert!(fx.glow.is_some(), "glow kept");
    assert_eq!(fx.three_d.map(|d| d.depth), Some(2.0));
}
