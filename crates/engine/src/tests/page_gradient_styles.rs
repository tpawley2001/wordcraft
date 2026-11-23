//! Acceptance: Fill Effects › Gradient's From corner and From center shading styles are rectangular
//! path gradients, so `design.pageFill` takes a path `shape` and its `focus` rectangle (each side
//! 0-100 % in from that edge; a corner is a zero-size focus at that corner).

use serde_json::json;
use wordcraft_doc::fill::{GradientKind, PathShape};

use super::{run, s};

fn path_of(s: &crate::Session) -> (PathShape, [f32; 4]) {
    match s.doc.settings.page_gradient.as_ref().expect("a gradient").kind {
        GradientKind::Path { shape, focus } => (shape, focus),
        k => panic!("not a path gradient: {k:?}"),
    }
}

#[test]
fn from_corner_and_from_center_are_rect_paths_with_their_focus() {
    let mut s = s();
    // (focus given, focus stored)
    let cases = [
        (json!({"l": 0, "t": 0, "r": 100, "b": 100}), [0.0, 0.0, 100.0, 100.0]),
        (json!({"l": 100, "t": 0, "r": 0, "b": 100}), [100.0, 0.0, 0.0, 100.0]),
        (json!({"l": 0, "t": 100, "r": 100, "b": 0}), [0.0, 100.0, 100.0, 0.0]),
        (json!({"l": 100, "t": 100, "r": 0, "b": 0}), [100.0, 100.0, 0.0, 0.0]),
        (json!({"l": 50, "t": 50, "r": 50, "b": 50}), [50.0, 50.0, 50.0, 50.0]),
    ];
    for (focus, want) in cases {
        run(&mut s, "design.pageFill", json!({"fill": "gradient", "start": "003366", "end": "FFFFFF", "shape": "rect", "focus": focus}));
        assert_eq!(path_of(&s), (PathShape::Rect, want), "focus {focus}");
        let g = s.doc.settings.page_gradient.as_ref().unwrap();
        assert_eq!(g.stops.first().map(|x| x.color), Some(wordcraft_doc::Rgb(0x00, 0x33, 0x66)), "the start colour is at the focus");
    }
}

#[test]
fn path_focus_defaults_to_the_centre_and_is_clamped() {
    let mut s = s();
    run(&mut s, "design.pageFill", json!({"fill": "gradient", "start": "FF0000", "end": "0000FF", "shape": "rect"}));
    assert_eq!(path_of(&s), (PathShape::Rect, [50.0; 4]));
    run(&mut s, "design.pageFill", json!({"fill": "gradient", "start": "FF0000", "end": "0000FF", "shape": "circle", "focus": {"l": -20, "t": 250, "r": 0, "b": 0}}));
    assert_eq!(path_of(&s), (PathShape::Circle, [0.0, 100.0, 0.0, 0.0]));
}

#[test]
fn radial_without_a_shape_is_still_a_centred_circle() {
    let mut s = s();
    run(&mut s, "design.pageFill", json!({"fill": "gradient", "start": "FF0000", "end": "0000FF", "radial": true}));
    assert_eq!(path_of(&s), (PathShape::Circle, [50.0; 4]));
}

#[test]
fn a_three_stop_variant_keeps_each_stops_transparency() {
    // Horizontal variant 3 with From 10 % (Color 1 stops) and To 60 % (the Color 2 stop).
    let mut s = s();
    run(
        &mut s,
        "design.pageFill",
        json!({"fill": "gradient", "angle": 90, "stops": [
            {"pos": 0, "color": "112233", "transparency": 10},
            {"pos": 50, "color": "DDEEFF", "transparency": 60},
            {"pos": 100, "color": "112233", "transparency": 10}
        ]}),
    );
    let g = s.doc.settings.page_gradient.as_ref().unwrap();
    let got: Vec<(f32, f32)> = g.stops.iter().map(|x| (x.pos, x.transparency)).collect();
    assert_eq!(got, [(0.0, 10.0), (50.0, 60.0), (100.0, 10.0)]);
    assert!(matches!(g.kind, GradientKind::Linear { angle, .. } if (angle - 90.0).abs() < 0.01));
}
