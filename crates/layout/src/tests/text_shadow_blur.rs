//! A run's blurred text shadow (`w14:shadow` with `w14:blurRad`, [MS-DOCX] 2.6.1.x; the same
//! model as DrawingML's `a:outerShdw`) fades softly across its whole blur width, as Word's PDFs
//! measure: from the colour's opacity `blur / 2` inside the moved outline, through half of it at
//! the outline, to nothing `blur / 2` outside it. A stroke thinner than the blur never reaches the
//! full opacity.
use crate::display::Paint;
use crate::wordart::{ArtLayer, art_layers};
use kurbo::{BezPath, Rect as KRect, Shape};
use wordcraft_doc::effects::Shadow;
use wordcraft_doc::props::Rgb;
use wordcraft_doc::wordart::{TextEffects, TextFill};

/// "Offset: Bottom Right" as Word writes it: blur 3 pt, 1.5 pt away at 45 degrees, black, 60 %
/// transparent.
fn shadow(blur: f32) -> Shadow {
    Shadow { color: Rgb::BLACK, transparency: 60.0, blur, distance: 1.5, angle: 45.0, ..Default::default() }
}

/// The shadow's layers alone (the letters have no fill, so draw nothing).
fn shadow_layers(letters: &BezPath, sh: Option<Shadow>) -> Vec<ArtLayer> {
    let fx = TextEffects { shadow: sh, fill: Some(TextFill::None), ..Default::default() };
    art_layers(letters, &fx, Rgb::BLACK, 1.0).into_iter().filter(|l| !l.letters).collect()
}

/// Signed distance from `(x, y)` to the outline of `r` (negative inside).
fn signed_distance(r: KRect, (x, y): (f64, f64)) -> f64 {
    let dx = (r.x0 - x).max(x - r.x1);
    let dy = (r.y0 - y).max(y - r.y1);
    let outside = dx.max(0.0).hypot(dy.max(0.0));
    if outside > 0.0 { outside } else { dx.max(dy) }
}

/// The opacity the layers composite to at `p`, for layers drawn from a rectangle (each layer's
/// path is the rectangle moved by the shadow's offset): a fill covers the rectangle, a stroke the points within half its width of
/// the outline, a band the rectangle grown or shrunk by its value; each layer's opacity is
/// composited over the rest.
fn alpha_at(layers: &[ArtLayer], p: (f64, f64)) -> f64 {
    let mut clear = 1.0;
    for l in layers {
        let r = l.path.bounding_box();
        let d = signed_distance(r, p);
        let covered = match (l.band, l.stroke) {
            (Some(g), _) => d <= f64::from(g),
            (None, Some(w)) => d.abs() <= f64::from(w) / 2.0 || d <= 0.0,
            (None, None) => d <= 0.0,
        };
        let a = match &l.paint {
            Paint::Solid(_, a) => f64::from(*a),
            other => panic!("a shadow is one colour, got {other:?}"),
        };
        if covered {
            clear *= 1.0 - a;
        }
    }
    1.0 - clear
}

/// A letter stem 10 pt wide and 40 pt tall, wider than the blur.
const STEM: KRect = KRect::new(100.0, 100.0, 110.0, 140.0);

fn moved(r: KRect) -> KRect {
    let (dx, dy) = shadow(3.0).offset();
    r + kurbo::Vec2::new(f64::from(dx), f64::from(dy))
}

/// Alpha at depth `d` points inside the moved stem's left edge, at its middle height.
fn stem_alpha(layers: &[ArtLayer], d: f64) -> f64 {
    let m = moved(STEM);
    alpha_at(layers, (m.x0 + d, m.center().y))
}

#[test]
fn a_blurred_text_shadow_ramps_from_its_opacity_inside_to_nothing_outside() {
    let layers = shadow_layers(&STEM.to_path(0.1), Some(shadow(3.0)));
    let near = |got: f64, want: f64, tol: f64| (got - want).abs() <= tol;
    // Well inside the moved stem (more than blur / 2 from its edge): the colour's opacity, no more.
    for d in [1.6, 2.5, 5.0] {
        let a = stem_alpha(&layers, d);
        assert!(near(a, 0.40, 0.03), "{d} pt inside: {a}");
    }
    // Half of it at the moved outline (just inside and just outside it).
    for d in [0.1, -0.1] {
        let a = stem_alpha(&layers, d);
        assert!(near(a, 0.20, 0.05), "{d} pt inside the outline: {a}");
    }
    // A linear ramp: 0.30 three quarters of a point inside.
    let a = stem_alpha(&layers, 0.75);
    assert!(near(a, 0.30, 0.06), "0.75 pt inside: {a}");
    // Nothing from blur / 2 outside on.
    for d in [-1.5, -1.6, -3.0] {
        let a = stem_alpha(&layers, d);
        assert!(a <= 0.03, "{} pt outside: {a}", -d);
    }
    // The ramp never darkens outwards.
    let samples: Vec<f64> = (0..=40).map(|i| stem_alpha(&layers, 2.0 - f64::from(i) * 0.1)).collect();
    assert!(samples.windows(2).all(|w| w[1] <= w[0] + 1e-9), "{samples:?}");
}

#[test]
fn a_stroke_thinner_than_the_blur_casts_a_faint_shadow() {
    let thin = KRect::new(100.0, 100.0, 101.0, 140.0);
    let layers = shadow_layers(&thin.to_path(0.1), Some(shadow(3.0)));
    let m = moved(thin);
    let a = alpha_at(&layers, (m.center().x, m.center().y));
    assert!(a < 0.40 * 0.75, "a 1 pt stroke's shadow is a haze: {a}");
    assert!(a > 0.0, "but it still shows");
}

#[test]
fn an_unblurred_text_shadow_is_one_sharp_copy_at_full_opacity() {
    let layers = shadow_layers(&STEM.to_path(0.1), Some(shadow(0.0)));
    assert_eq!(layers.len(), 1);
    assert_eq!((layers[0].stroke, layers[0].band), (None, None));
    assert!(matches!(layers[0].paint, Paint::Solid(c, a) if c == Rgb::BLACK && (a - 0.4).abs() < 1e-6));
    assert!((stem_alpha(&layers, 0.1) - 0.4).abs() < 1e-6, "sharp right up to the outline");
}

#[test]
fn hostile_blur_keeps_the_band_count_bounded() {
    for blur in [f32::MAX, f32::INFINITY, f32::NAN, 1e9, -5.0] {
        let layers = shadow_layers(&STEM.to_path(0.1), Some(shadow(blur)));
        assert!(!layers.is_empty() && layers.len() <= 12, "blur {blur}: {} layers", layers.len());
    }
}

#[test]
fn no_shadow_adds_no_layers() {
    assert!(shadow_layers(&STEM.to_path(0.1), None).is_empty());
}
