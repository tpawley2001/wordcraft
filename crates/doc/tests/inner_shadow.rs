//! Shape Effects › Shadow › Inner: Word's nine inside shadows (DrawingML `a:innerShdw`, ECMA-376 Part 1 §20.1.8.40).

use wordcraft_doc::Rgb;
use wordcraft_doc::effects::{INNER_SHADOW_PRESETS, InnerShadow, ShapeEffects};

/// (id, label, angle °): the name says where the shade shows, the angle points away from it.
const TABLE: [(&str, &str, f32); 9] = [
    ("insideTopLeft", "Inside: Top Left", 45.0),
    ("insideTop", "Inside: Top", 90.0),
    ("insideTopRight", "Inside: Top Right", 135.0),
    ("insideLeft", "Inside: Left", 0.0),
    ("insideCenter", "Inside: Center", 0.0),
    ("insideRight", "Inside: Right", 180.0),
    ("insideBottomLeft", "Inside: Bottom Left", 315.0),
    ("insideBottom", "Inside: Bottom", 270.0),
    ("insideBottomRight", "Inside: Bottom Right", 225.0),
];

#[test]
fn nine_presets_in_words_grid_order() {
    let got: Vec<(&str, &str)> = INNER_SHADOW_PRESETS.to_vec();
    let want: Vec<(&str, &str)> = TABLE.iter().map(|(id, l, _)| (*id, *l)).collect();
    assert_eq!(got, want);
}

#[test]
fn edge_presets_are_black_five_point_blur_four_point_away_half_transparent() {
    for (id, _, angle) in TABLE {
        if id == "insideCenter" {
            continue;
        }
        let s = InnerShadow::preset(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(s.color, Rgb::BLACK, "{id}");
        assert_eq!(s.blur, 5.0, "{id}");
        assert_eq!(s.distance, 4.0, "{id}");
        assert_eq!(s.transparency, 50.0, "{id}");
        assert!((s.angle - angle).abs() < 1e-4, "{id}: {}", s.angle);
        assert_eq!(s, s.sanitized(), "{id}");
    }
}

#[test]
fn center_is_nine_point_blur_no_offset_opaque() {
    let s = InnerShadow::preset("insideCenter").unwrap();
    assert_eq!(s.color, Rgb::BLACK);
    assert_eq!(s.blur, 9.0);
    assert_eq!(s.distance, 0.0);
    assert_eq!(s.transparency, 0.0);
    assert_eq!(s.offset(), (0.0, 0.0));
    assert!((s.opacity() - 1.0).abs() < 1e-6);
}

#[test]
fn unknown_preset_is_none() {
    assert!(InnerShadow::preset("offsetBottomRight").is_none());
    assert!(InnerShadow::preset("").is_none());
}

#[test]
fn default_is_inside_top_left() {
    assert_eq!(InnerShadow::default(), InnerShadow::preset("insideTopLeft").unwrap());
}

#[test]
fn offset_points_along_the_angle_y_down() {
    let (dx, dy) = InnerShadow::preset("insideTopLeft").unwrap().offset();
    let d = 4.0 / std::f32::consts::SQRT_2;
    assert!((dx - d).abs() < 1e-4 && (dy - d).abs() < 1e-4, "{dx} {dy}");
    let (dx, dy) = InnerShadow::preset("insideBottom").unwrap().offset();
    assert!(dx.abs() < 1e-4 && (dy + 4.0).abs() < 1e-4, "{dx} {dy}");
}

#[test]
fn sanitizing_clamps_like_the_outer_shadow() {
    let s = InnerShadow { color: Rgb(1, 2, 3), transparency: 150.0, blur: f32::NAN, distance: -3.0, angle: 405.0 }.sanitized();
    assert_eq!(s.transparency, 100.0);
    assert_eq!(s.blur, 0.0);
    assert_eq!(s.distance, 0.0);
    assert!((s.angle - 45.0).abs() < 1e-4);
}

#[test]
fn an_inner_shadow_alone_is_an_effect_that_reaches_nowhere_outside() {
    let fx = ShapeEffects { inner_shadow: InnerShadow::preset("insideCenter"), ..Default::default() };
    assert!(!fx.is_empty());
    assert_eq!(fx.sanitized().inner_shadow, fx.inner_shadow);
    assert_eq!(fx.extent(), [0.0; 4]);
}
