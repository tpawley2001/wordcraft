//! A shape's perspective shadow (`a:outerShdw` `sx`, `sy`, `kx`, `ky`, `algn`) is drawn scaled and
//! skewed about its anchor, and the shape's effect extent covers it.

use super::*;
use wordcraft_doc::effects::{Shadow, ShapeEffects};
use wordcraft_doc::para::{InlineObject, ShapeKind};
use wordcraft_layout::{LayoutCache, LayoutOptions, layout};

fn draw(effects: ShapeEffects) -> Rendered {
    let mut d = Document::from_text("");
    let shape = InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w: 100.0,
        h: 60.0,
        fill: Some(wordcraft_doc::fill::Fill::solid(Rgb(0, 0, 255))),
        stroke: None,
        stroke_width: 0.0,
        float: Default::default(),
        story: None,
        freeform: None,
        effects,
        extra: Default::default(),
    };
    let at = wordcraft_doc::Pos { story: wordcraft_doc::StoryRef::Body, path: wordcraft_doc::Path::top(0), off: 0 };
    d.insert_object(&at, shape, &Default::default()).unwrap();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    render_page(&d, &l.pages[0], 1.0, &RenderOptions::default())
}

/// The box of the dark grey (shadow) pixels: `(x0, y0, x1, y1)`.
fn shadow_box(img: &Rendered) -> (u32, u32, u32, u32) {
    let px: Vec<(u32, u32)> = (0..img.width)
        .flat_map(|x| (0..img.height.min(500)).map(move |y| (x, y)))
        .filter(|(x, y)| matches!(img.pixel(*x, *y), [r, g, b, a] if a > 200 && r < 120 && r == g && g == b))
        .collect();
    let xs = px.iter().map(|p| p.0);
    let ys = px.iter().map(|p| p.1);
    (xs.clone().min().unwrap_or(0), ys.clone().min().unwrap_or(0), xs.max().unwrap_or(0), ys.max().unwrap_or(0))
}

#[test]
fn a_perspective_shadow_is_flattened_and_leans() {
    // Cast well clear of the shape (down, then mostly right of it) so all of it shows.
    let base = Shadow { transparency: 0.0, blur: 0.0, distance: 150.0, angle: 0.0, ..Shadow::default() };
    let plain = draw(ShapeEffects { shadow: Some(base), ..Default::default() });
    let persp = Shadow { scale_y: 23.0, skew_x: 20.0, align: Some(wordcraft_doc::effects::ShadowAlign::BottomRight), ..base };
    let img = draw(ShapeEffects { shadow: Some(persp), ..Default::default() });
    let (p, s) = (shadow_box(&plain), shadow_box(&img));
    let (ph, sh) = (p.3 - p.1, s.3 - s.1);
    assert!(ph > 50, "the plain shadow is the shape's height: {p:?}");
    assert!(sh * 3 < ph && sh * 6 > ph, "about 23% of it: {s:?} vs {p:?}");
    assert!(s.3.abs_diff(p.3) <= 1, "standing on the same bottom edge: {s:?} vs {p:?}");
    assert!(s.0 + 2 < p.0 && s.2.abs_diff(p.2) <= 1, "leaning left from the right corner: {s:?} vs {p:?}");
    let at_rest = |s: Shadow| ShapeEffects { shadow: Some(Shadow { distance: 0.0, ..s }), ..Default::default() }.extent_in(100.0, 60.0);
    let (room, flat) = (at_rest(persp), at_rest(base));
    assert!(room[0] > flat[0], "the extent covers the lean: {room:?} vs {flat:?}");
}
