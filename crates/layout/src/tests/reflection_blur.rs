//! A shape's reflection with a blur radius (`a:reflection/@blurRad`, ECMA-376 Part 1 §20.1.8.50)
//! is drawn blurred: a stack of grown/shrunk copies of the mirrored silhouette, like the shadow's
//! blur, instead of one sharp copy.
use crate::display::{Paint, shape_reflection, shape_reflection_layers};
use wordcraft_doc::props::Rgb;
use wordcraft_doc::wordart::Reflection;
use wordcraft_geom::Rect;

fn refl(blur: f32) -> Reflection {
    Reflection { transparency: 50.0, size: 50.0, distance: 4.0, blur }
}

fn top_alpha(p: &Paint) -> f32 {
    match p {
        Paint::Linear { stops, .. } => stops[0].2,
        other => panic!("a reflection is a fading linear gradient, got {other:?}"),
    }
}

#[test]
fn an_unblurred_reflection_is_one_sharp_copy() {
    let rect = Rect::new(10.0, 20.0, 60.0, 40.0);
    let fill = Paint::solid(Rgb(0, 0, 255));
    let layers = shape_reflection_layers(rect, Some(&fill), None, &refl(0.0));
    let (m, paint) = shape_reflection(rect, Some(&fill), None, &refl(0.0)).expect("a reflection");
    assert_eq!(layers, vec![(m, 0.0, paint)]);
}

#[test]
fn a_blurred_reflection_is_the_shadow_blur_bands_of_the_mirrored_copy() {
    let rect = Rect::new(10.0, 20.0, 60.0, 40.0);
    let fill = Paint::solid(Rgb(0, 0, 255));
    let (m, sharp) = shape_reflection(rect, Some(&fill), None, &refl(6.0)).expect("a reflection");
    let bands = wordcraft_doc::effects::bands(-3.0, 3.0, 1.0);
    let layers = shape_reflection_layers(rect, Some(&fill), None, &refl(6.0));
    assert_eq!(layers.len(), bands.len());
    assert!(layers.len() > 1, "a 6 pt blur is more than one copy");
    for ((lm, grow, paint), (g, a)) in layers.iter().zip(&bands) {
        assert_eq!(*lm, m, "every copy is mirrored the same way");
        assert!((grow - g).abs() < 1e-6, "copy grown by the band's amount");
        // Same gradient line and colours; each stop's opacity scaled by the band's.
        match (paint, &sharp) {
            (Paint::Linear { p0, p1, stops }, Paint::Linear { p0: q0, p1: q1, stops: s }) => {
                assert_eq!((p0, p1), (q0, q1));
                assert_eq!(stops.len(), s.len());
                for (x, y) in stops.iter().zip(s) {
                    assert_eq!((x.0, x.1), (y.0, y.1));
                    assert!((x.2 - y.2 * a).abs() < 1e-6, "stop opacity {} vs {} x {}", x.2, y.2, a);
                }
            }
            other => panic!("unexpected paints {other:?}"),
        }
    }
    // Inside every copy the bands add back up to the sharp reflection's opacity.
    let covered = layers.iter().fold(0.0f32, |acc, (_, _, p)| {
        let a = top_alpha(p) / top_alpha(&sharp).max(1e-6);
        acc + (1.0 - acc) * a
    });
    assert!((covered - 1.0).abs() < 1e-3, "coverage at the centre {covered}");
}

#[test]
fn a_blur_on_an_invisible_reflection_draws_nothing() {
    let rect = Rect::new(10.0, 20.0, 60.0, 40.0);
    assert!(shape_reflection_layers(rect, None, None, &refl(6.0)).is_empty());
    let none = Reflection { size: 0.0, ..refl(6.0) };
    assert!(shape_reflection_layers(rect, Some(&Paint::solid(Rgb(0, 0, 255))), None, &none).is_empty());
}

#[test]
fn a_hostile_blur_radius_is_bounded() {
    let rect = Rect::new(10.0, 20.0, 60.0, 40.0);
    let fill = Paint::solid(Rgb(0, 0, 255));
    for blur in [f32::NAN, f32::INFINITY, -5.0, 1.0e9] {
        let layers = shape_reflection_layers(rect, Some(&fill), None, &refl(blur));
        assert!(!layers.is_empty() && layers.len() <= 12, "blur {blur}: {} copies", layers.len());
        assert!(layers.iter().all(|(_, g, _)| g.is_finite() && g.abs() <= 1000.0), "blur {blur}");
    }
}
