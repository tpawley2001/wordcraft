//! Word's Perspective shadow presets and the outer shadow's scale/skew limits.

use wordcraft_doc::effects::{PERSPECTIVE_SHADOW_PRESETS, Shadow, ShadowAlign, ShapeEffects};
use wordcraft_doc::props::Rgb;

#[test]
fn five_presets_in_words_order() {
    let labels: Vec<_> = PERSPECTIVE_SHADOW_PRESETS.iter().map(|(_, l)| *l).collect();
    assert_eq!(
        labels,
        ["Perspective: Upper Left", "Perspective: Upper Right", "Perspective: Below", "Perspective: Lower Left", "Perspective: Lower Right"]
    );
    for (id, _) in PERSPECTIVE_SHADOW_PRESETS {
        assert!(Shadow::preset(id).is_some(), "{id}");
    }
}

#[test]
fn upper_left_is_words_measured_shadow() {
    let s = Shadow::preset("perspectiveUpperLeft").unwrap();
    assert_eq!((s.color, s.transparency, s.blur, s.distance, s.angle, s.rot_with_shape), (Rgb::BLACK, 80.0, 6.0, 0.0, 225.0, false));
    assert_eq!((s.scale_x, s.scale_y, s.skew_x, s.skew_y, s.align), (100.0, 23.0, 20.0, 0.0, Some(ShadowAlign::BottomRight)));
}

#[test]
fn defaults_leave_the_shadow_untransformed() {
    let s = Shadow::default();
    assert_eq!((s.scale_x, s.scale_y, s.skew_x, s.skew_y, s.align), (100.0, 100.0, 0.0, 0.0, None));
    assert_eq!(ShadowAlign::default(), ShadowAlign::Bottom);
    for (a, x) in [(ShadowAlign::TopLeft, "tl"), (ShadowAlign::Center, "ctr"), (ShadowAlign::BottomRight, "br"), (ShadowAlign::Bottom, "b")] {
        assert_eq!(a.to_ooxml(), x);
        assert_eq!(ShadowAlign::from_ooxml(x), Some(a));
    }
    assert_eq!(ShadowAlign::from_ooxml("middle"), None);
}

#[test]
fn hostile_scale_and_skew_are_clamped() {
    let s = Shadow { scale_x: f32::NAN, scale_y: 1e9, skew_x: 120.0, skew_y: f32::INFINITY, ..Shadow::default() };
    let got = ShapeEffects { shadow: Some(s), ..Default::default() }.sanitized().shadow.unwrap();
    assert_eq!(got.scale_x, 100.0);
    assert!(got.scale_y <= 10_000.0);
    assert!(got.skew_x <= 89.0);
    assert_eq!(got.skew_y, 0.0);
}
