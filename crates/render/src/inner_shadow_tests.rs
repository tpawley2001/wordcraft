//! Shape Effects › Shadow › Inner: the shade falls inside the shape, on the side its name says,
//! and nothing is painted outside the outline.

use super::*;
use wordcraft_doc::effects::{InnerShadow, ShapeEffects};
use wordcraft_geom::Rect;

const SCALE: f32 = 2.0;

fn render(inner: Option<InnerShadow>) -> Rendered {
    let page = Rect::new(0.0, 0.0, 120.0, 70.0);
    let items = [
        Draw::Fill { rect: page, color: Rgb::WHITE, alpha: 1.0, text_bg: false },
        Draw::Shape {
            rect: Rect::new(10.0, 10.0, 100.0, 50.0),
            kind: ShapeKind::Rectangle,
            fill: Some(wordcraft_layout::display::Paint::Solid(Rgb(0xC0, 0xD0, 0xE0), 1.0)),
            stroke: None,
            stroke_width: 0.0,
            dash: Vec::new(),
            cap: Default::default(),
            corner: None,
            effects: ShapeEffects { inner_shadow: inner, ..Default::default() },
        },
    ];
    render_items(&Document::new(), &items, page, SCALE, &RenderOptions::default())
}

fn at(r: &Rendered, x: f32, y: f32) -> u32 {
    let p = r.pixel((x * SCALE) as u32, (y * SCALE) as u32);
    u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])
}

#[test]
fn inside_top_left_darkens_the_top_left_inner_edge_only_inside() {
    let plain = render(None);
    let shaded = render(InnerShadow::preset("insideTopLeft"));
    let (top_left, bottom_right) = (at(&shaded, 11.5, 11.5), at(&shaded, 108.5, 58.5));
    assert!(top_left < bottom_right, "darker just inside the top-left corner: {top_left} vs {bottom_right}");
    assert!(top_left < at(&plain, 11.5, 11.5), "the shade shows over the fill");
    // Outside the outline nothing changes.
    for (x, y) in [(8.0, 8.0), (60.0, 8.5), (8.5, 35.0), (112.0, 62.0), (60.0, 61.5), (111.5, 35.0)] {
        assert_eq!(shaded.pixel((x * SCALE) as u32, (y * SCALE) as u32), plain.pixel((x * SCALE) as u32, (y * SCALE) as u32), "({x}, {y})");
    }
}

#[test]
fn inside_center_shades_every_edge_and_leaves_the_middle() {
    let plain = render(None);
    let shaded = render(InnerShadow::preset("insideCenter"));
    for (x, y) in [(11.0, 35.0), (109.0, 35.0), (60.0, 11.0), (60.0, 59.0)] {
        assert!(at(&shaded, x, y) < at(&plain, x, y), "({x}, {y}) shaded");
    }
    assert_eq!(at(&shaded, 60.0, 35.0), at(&plain, 60.0, 35.0), "the middle is the fill");
}
