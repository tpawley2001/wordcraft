//! A blurred text shadow on screen: its bands of the moved letters, grown and shrunk, composite
//! to a soft ramp (the colour's opacity well inside, about half at the moved outline, nothing
//! `blur / 2` outside) without erasing what is under them.

use super::*;
use wordcraft_doc::effects::Shadow;
use wordcraft_doc::wordart::{TextEffects, TextFill};
use wordcraft_geom::Rect;

const SCALE: f32 = 4.0;
/// The letter (a 10 pt stem) and the shadow's offset: 1.5 pt at 45 degrees.
const STEM: (f64, f64, f64, f64) = (20.0, 20.0, 30.0, 60.0);

fn render(under: Rgb) -> Rendered {
    let page = Rect::new(0.0, 0.0, 60.0, 80.0);
    let shadow = Shadow { color: Rgb::BLACK, transparency: 60.0, blur: 3.0, distance: 1.5, angle: 45.0, ..Default::default() };
    let fx = TextEffects { shadow: Some(shadow), fill: Some(TextFill::None), ..Default::default() };
    let items = [
        Draw::Fill { rect: page, color: under, alpha: 1.0, text_bg: false },
        Draw::Art {
            path: kurbo::Rect::new(STEM.0, STEM.1, STEM.2, STEM.3).to_path(0.1),
            fx: Box::new(fx),
            color: Rgb::BLACK,
            alpha: 1.0,
            text_bg: None,
        },
    ];
    render_items(&Document::new(), &items, page, SCALE, &RenderOptions::default())
}

/// The shadow's opacity at `d` points inside the moved stem's left edge (negative: outside), from
/// how far it darkens the white page.
fn alpha(r: &Rendered, d: f64) -> f64 {
    let off = 1.5 / std::f64::consts::SQRT_2;
    let (x, y) = (STEM.0 + off + d, (STEM.1 + STEM.3) / 2.0);
    let p = r.pixel((x * f64::from(SCALE)) as u32, (y * f64::from(SCALE)) as u32);
    1.0 - f64::from(p[0]) / 255.0
}

#[test]
fn a_blurred_text_shadow_fades_across_its_blur_width() {
    let r = render(Rgb::WHITE);
    let deep = alpha(&r, 3.0);
    assert!((deep - 0.40).abs() <= 0.03, "well inside: {deep}");
    let edge = alpha(&r, 0.0);
    assert!((edge - 0.20).abs() <= 0.05, "at the moved outline: {edge}");
    let out = alpha(&r, -1.6);
    assert!(out <= 0.03, "blur / 2 outside: {out}");
    assert!(alpha(&r, 0.75) > edge && alpha(&r, 0.75) < deep, "a ramp, not a step");
}

#[test]
fn a_blurred_text_shadow_does_not_erase_what_is_under_it() {
    // The shrunk bands cut their outline out of their own layer only: a red page stays red there.
    let r = render(Rgb(255, 0, 0));
    let off = 1.5 / std::f64::consts::SQRT_2;
    for d in [0.5, 1.0, 1.4] {
        let x = (STEM.0 + off + d) * f64::from(SCALE);
        let p = r.pixel(x as u32, (40.0 * SCALE) as u32);
        assert!(p[0] > 100 && p[3] == 255, "{d} pt inside: {p:?}");
    }
}
