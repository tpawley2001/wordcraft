//! A run's text reflection with a blur radius (`w14:reflection/@w14:blurRad`, [MS-DOCX] 2.6.1.x;
//! Font › Text Effects › Reflection › Blur) is drawn blurred: the mirrored letters are drawn as the
//! same widening bands the text shadow's blur uses, instead of one sharp copy.
use crate::display::Paint;
use crate::wordart::{ArtLayer, art_layers};
use kurbo::{BezPath, Rect as KRect, Shape};
use wordcraft_doc::props::Rgb;
use wordcraft_doc::wordart::{Reflection, TextEffects};

fn letters() -> BezPath {
    KRect::new(10.0, 20.0, 70.0, 50.0).to_path(0.1)
}

fn reflection_layers(blur: f32) -> Vec<ArtLayer> {
    let fx = TextEffects { reflection: Some(Reflection { transparency: 50.0, size: 50.0, distance: 2.0, blur }), ..Default::default() };
    art_layers(&letters(), &fx, Rgb(0, 0, 255), 1.0).into_iter().filter(|l| !l.letters).collect()
}

fn stops(p: &Paint) -> Vec<(f32, Rgb, f32)> {
    match p {
        Paint::Linear { stops, .. } => stops.clone(),
        other => panic!("a reflection is a fading linear gradient, got {other:?}"),
    }
}

#[test]
fn an_unblurred_text_reflection_is_one_sharp_copy() {
    let layers = reflection_layers(0.0);
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].stroke, None);
    assert_eq!(stops(&layers[0].paint), vec![(0.0, Rgb(0, 0, 255), 0.5), (1.0, Rgb(0, 0, 255), 0.0)]);
}

#[test]
fn a_blurred_text_reflection_is_the_shadow_blur_bands_of_the_mirrored_letters() {
    let sharp = reflection_layers(0.0).remove(0);
    let layers = reflection_layers(6.0);
    let bands = wordcraft_doc::effects::bands(0.0, 3.0, 1.0);
    // One fill per band plus a widening stroke for every band that grows the letters.
    let want = bands.len() + bands.iter().filter(|(g, _)| *g > 0.05).count();
    assert_eq!(layers.len(), want, "{layers:?}");
    let mut it = layers.iter();
    for (g, a) in &bands {
        let fill = it.next().expect("a fill layer per band");
        assert_eq!(fill.stroke, None);
        assert_eq!(fill.path, sharp.path, "every copy is the same mirrored letters");
        for (x, y) in stops(&fill.paint).iter().zip(stops(&sharp.paint)) {
            assert_eq!((x.0, x.1), (y.0, y.1));
            assert!((x.2 - y.2 * a).abs() < 1e-6, "stop opacity {} vs {} x {a}", x.2, y.2);
        }
        if *g > 0.05 {
            let edge = it.next().expect("a stroke layer for a growing band");
            assert_eq!(edge.path, sharp.path);
            let w = edge.stroke.expect("stroked");
            assert!((w - 2.0 * g).abs() < 1e-5, "stroke {w} vs 2 x {g}");
            assert_eq!(stops(&edge.paint), stops(&fill.paint));
        }
    }
    // Same gradient line as the sharp copy.
    match (&layers[0].paint, &sharp.paint) {
        (Paint::Linear { p0, p1, .. }, Paint::Linear { p0: q0, p1: q1, .. }) => assert_eq!((p0, p1), (q0, q1)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_hostile_text_reflection_blur_is_bounded() {
    for blur in [f32::NAN, f32::INFINITY, -5.0, 1.0e9] {
        let layers = reflection_layers(blur);
        assert!(!layers.is_empty() && layers.len() <= 24, "blur {blur}: {} layers", layers.len());
        assert!(layers.iter().all(|l| l.stroke.is_none_or(|w| w.is_finite() && w <= 2000.0)), "blur {blur}");
    }
}
