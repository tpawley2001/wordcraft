//! Acceptance: the Fill Effects From corner / From center page gradients (rectangular path
//! gradients) survive a save and reopen with their focus and colour order (VML `gradientRadial`,
//! `focusposition`; ECMA-376 Part 4 §19.1.2.6).

use wordcraft_doc::Document;
use wordcraft_doc::fill::{Gradient, GradientFlip, GradientKind, PathShape};
use wordcraft_doc::props::Rgb;
use wordcraft_doc::wordart::GradStop;

fn gradient(focus: [f32; 4], a: Rgb, b: Rgb) -> Gradient {
    Gradient {
        stops: vec![GradStop { pos: 0.0, color: a, transparency: 0.0 }, GradStop { pos: 100.0, color: b, transparency: 0.0 }],
        kind: GradientKind::Path { shape: PathShape::Rect, focus },
        tile: None,
        rot_with_shape: false,
        flip: GradientFlip::None,
    }
}

#[test]
fn corner_and_centre_page_gradients_round_trip() {
    let (a, b) = (Rgb(0x00, 0x33, 0x66), Rgb(0xFF, 0xFF, 0xFF));
    for focus in [[0.0, 0.0, 100.0, 100.0], [100.0, 0.0, 0.0, 100.0], [0.0, 100.0, 100.0, 0.0], [100.0, 100.0, 0.0, 0.0], [50.0, 50.0, 50.0, 50.0]] {
        let mut d = Document::new();
        d.settings.page_gradient = Some(gradient(focus, a, b));
        let r = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
        let g = r.settings.page_gradient.as_ref().expect("gradient kept");
        assert_eq!(g.stops.iter().map(|s| s.color).collect::<Vec<_>>(), [a, b], "colour order for {focus:?}");
        let GradientKind::Path { focus: got, .. } = g.kind else { panic!("not a path gradient for {focus:?}: {:?}", g.kind) };
        for (x, y) in got.iter().zip(focus) {
            assert!((x - y).abs() < 0.5, "focus {focus:?} came back {got:?}");
        }
    }
}
