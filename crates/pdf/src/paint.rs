use super::{Fill, FillRule, LineCap, NormalizedF32, Paint, Path, PathBuilder, Rect, Rgb, ShapeKind, Stroke, Surface, Transform, krilla, rgb};

/// Largest page side we write (200", the PDF limit).
const MAX_SIDE: f32 = 14_400.0;

/// Add the segments of a kurbo path to a krilla path.
pub(crate) fn append_path(pb: &mut PathBuilder, path: &kurbo::BezPath) {
    let f = |v: f64| v as f32;
    for el in path.elements() {
        match *el {
            kurbo::PathEl::MoveTo(p) => pb.move_to(f(p.x), f(p.y)),
            kurbo::PathEl::LineTo(p) => pb.line_to(f(p.x), f(p.y)),
            kurbo::PathEl::QuadTo(a, p) => pb.quad_to(f(a.x), f(a.y), f(p.x), f(p.y)),
            kurbo::PathEl::CurveTo(a, b, p) => pb.cubic_to(f(a.x), f(a.y), f(b.x), f(b.y), f(p.x), f(p.y)),
            kurbo::PathEl::ClosePath => pb.close(),
        }
    }
}

pub(crate) fn clamp_side(v: f32) -> f32 {
    if v.is_finite() { v.clamp(3.0, MAX_SIDE) } else { 612.0 }
}

pub(crate) fn norm(v: f32) -> NormalizedF32 {
    NormalizedF32::new(if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 }).unwrap_or(NormalizedF32::ONE)
}

pub(crate) fn fill(c: Rgb, alpha: f32) -> Fill {
    Fill { paint: rgb::Color::new(c.0, c.1, c.2).into(), opacity: norm(alpha), rule: FillRule::NonZero }
}

/// A fill in paint `p`: a colour with its opacity, or a gradient whose stops carry theirs.
pub(crate) fn paint_fill(p: &Paint) -> Fill {
    let stops = |stops: &[(f32, Rgb, f32)]| -> Vec<krilla::paint::Stop> {
        stops
            .iter()
            .map(|(o, c, a)| krilla::paint::Stop { offset: norm(*o), color: rgb::Color::new(c.0, c.1, c.2).into(), opacity: norm(*a) })
            .collect()
    };
    let paint: krilla::paint::Paint = match p {
        Paint::Solid(c, a) => return fill(*c, *a),
        Paint::Linear { p0, p1, stops: st } => krilla::paint::LinearGradient {
            x1: p0.0,
            y1: p0.1,
            x2: p1.0,
            y2: p1.1,
            transform: Transform::default(),
            spread_method: krilla::paint::SpreadMethod::Pad,
            stops: stops(st),
            anti_alias: true,
        }
        .into(),
        Paint::Radial { c, r, stops: st } => krilla::paint::RadialGradient {
            fx: c.0,
            fy: c.1,
            fr: 0.0,
            cx: c.0,
            cy: c.1,
            cr: *r,
            transform: Transform::default(),
            spread_method: krilla::paint::SpreadMethod::Pad,
            stops: stops(st),
            anti_alias: true,
        }
        .into(),
    };
    Fill { paint, opacity: NormalizedF32::ONE, rule: FillRule::NonZero }
}

pub(crate) fn ok(v: f32) -> bool {
    v.is_finite() && v.abs() < 1e6
}

pub(crate) fn rect_path(r: &Rect) -> Option<Path> {
    if !(ok(r.x) && ok(r.y) && ok(r.w) && ok(r.h)) || r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.push_rect(krilla::geom::Rect::from_xywh(r.x, r.y, r.w, r.h)?);
    pb.finish()
}

/// `r` grown by `g` points on every side and moved by (`dx`, `dy`).
pub(crate) fn grown(r: &Rect, g: f32, dx: f32, dy: f32) -> Rect {
    Rect { x: r.x - g + dx, y: r.y - g + dy, w: r.w + 2.0 * g, h: r.h + 2.0 * g }
}

/// A shape's shadow and glow, behind it: bands of its silhouette (the same approximation of a
/// blur as the raster renderer, see [`wordcraft_doc::effects::bands`]).
pub(crate) fn shape_effects(
    s: &mut Surface,
    (kind, corner): (ShapeKind, Option<u32>),
    rect: &Rect,
    fx: &wordcraft_doc::effects::ShapeEffects,
    (filled, stroked, sw): (bool, bool, f32),
) {
    let sw = if sw.is_finite() { sw.clamp(0.25, 200.0) } else { 0.75 };
    let silhouette = |s: &mut Surface, c: Rgb, a: f32, g: f32, dx: f32, dy: f32| {
        if filled {
            let grow = g + if stroked { sw / 2.0 } else { 0.0 };
            if let Some(p) = shape_path(kind, &grown(rect, grow, dx, dy), corner) {
                s.set_stroke(None);
                s.set_fill(Some(fill(c, a)));
                s.draw_path(&p);
            }
        } else if sw + 2.0 * g > 0.05
            && let Some(p) = shape_path(kind, &grown(rect, 0.0, dx, dy), corner)
        {
            s.set_fill(None);
            s.set_stroke(Some(Stroke { paint: rgb::Color::new(c.0, c.1, c.2).into(), width: sw + 2.0 * g, opacity: norm(a), ..Default::default() }));
            s.draw_path(&p);
        }
    };
    if let Some(sh) = fx.shadow {
        // Scaled and skewed about its anchor (see `Shadow::transform`), then moved by its offset.
        let m = wordcraft_layout::display::shape_shadow_matrix(&sh, (rect.x.into(), rect.y.into(), rect.w.into(), rect.h.into()));
        let f = |v: f64| v as f32;
        s.push_transform(&Transform::from_row(f(m[0]), f(m[1]), f(m[2]), f(m[3]), f(m[4]), f(m[5])));
        for (g, a) in wordcraft_doc::effects::bands(-sh.blur / 2.0, sh.blur / 2.0, sh.opacity()) {
            silhouette(s, sh.color, a, g, 0.0, 0.0);
        }
        s.pop();
    }
    if let Some(gl) = fx.glow {
        for (g, a) in wordcraft_doc::effects::bands(0.0, gl.size, gl.opacity()) {
            silhouette(s, gl.color, a, g, 0.0, 0.0);
        }
    }
    s.set_fill(None);
    s.set_stroke(None);
}

/// A shape's reflection: its outline mirrored below it in its colour, fading out downwards, its
/// edge softened by its blur (the raster renderer's, see
/// [`wordcraft_layout::display::shape_reflection_layers`]). `fill`: the shape's
/// fill when it can be filled; otherwise the outline (`stroke`, `sw` wide) is reflected.
pub(crate) fn shape_reflection(
    s: &mut Surface,
    (kind, corner): (ShapeKind, Option<u32>),
    rect: &Rect,
    (fill, stroke, sw): (Option<&Paint>, Option<Rgb>, f32),
    r: &wordcraft_doc::wordart::Reflection,
) {
    let layers = wordcraft_layout::display::shape_reflection_layers(*rect, fill, stroke, r);
    let base = if sw.is_finite() { sw.clamp(0.25, 200.0) } else { 0.75 };
    let f = |v: f64| v as f32;
    for (m, grow, paint) in layers {
        let painted = paint_fill(&paint);
        let p = if fill.is_some() {
            // A blur band: the silhouette grown (or shrunk) by the band's amount.
            let rr = grown(rect, grow, 0.0, 0.0);
            if !(rr.w > 0.0 && rr.h > 0.0) {
                continue;
            }
            s.set_stroke(None);
            s.set_fill(Some(painted));
            shape_path(kind, &rr, corner)
        } else {
            let width = (base + 2.0 * grow).max(0.1);
            s.set_fill(None);
            s.set_stroke(Some(Stroke { paint: painted.paint, width, opacity: painted.opacity, ..Default::default() }));
            shape_path(kind, rect, corner)
        };
        let Some(p) = p else { continue };
        s.push_transform(&Transform::from_row(f(m[0]), f(m[1]), f(m[2]), f(m[3]), f(m[4]), f(m[5])));
        s.draw_path(&p);
        s.pop();
    }
    s.set_fill(None);
    s.set_stroke(None);
}

/// Outline of a basic shape in a rectangle (same geometry as the raster renderer); `corner` is a
/// rounded rectangle's ([`wordcraft_doc::connector::ShapeExtra::corner`]).
pub(crate) fn shape_path(kind: ShapeKind, r: &Rect, corner: Option<u32>) -> Option<Path> {
    let mut pb = PathBuilder::new();
    push_shape(&mut pb, kind, r, corner).then_some(())?;
    pb.finish()
}

/// A can, cube or magnetic disk (`sd`, see [`wordcraft_doc::preset::solid`]) at `rect`: its
/// silhouette `p` filled with `paint`, its faces in the fill shaded (a solid colour only), the
/// inner shadow and bevel over them, then `line` along its outline and the edges inside it.
pub(crate) fn solid_shape(
    s: &mut Surface,
    sd: &wordcraft_doc::preset::Solid,
    look: (ShapeKind, Option<u32>),
    rect: &Rect,
    (p, paint, line): (&Path, Option<&Paint>, Option<Stroke>),
    (inner, bevel): (Option<wordcraft_doc::effects::InnerShadow>, Option<wordcraft_doc::effects::Bevel>),
) {
    s.set_stroke(None);
    if let Some(paint) = paint {
        s.set_fill(Some(paint_fill(paint)));
        s.draw_path(p);
        if let Paint::Solid(c, a) = paint {
            for (shade, segs) in &sd.faces {
                if let Some(face) = solid_path(rect, segs) {
                    s.set_fill(Some(fill(shade.apply(*c), *a)));
                    s.draw_path(&face);
                }
            }
        }
    }
    if let Some(sh) = inner {
        inner_shadow(s, look, rect, &sh);
    }
    if let Some(b) = bevel {
        shape_bevel(s, look, rect, b);
    }
    s.set_fill(None);
    if let (Some(mut l), Some(o)) = (line, solid_path(rect, &sd.outline)) {
        l.line_join = if sd.round_joins { super::LineJoin::Round } else { super::LineJoin::Miter };
        s.set_stroke(Some(l));
        s.draw_path(&o);
    }
    s.set_stroke(None);
}

/// A solid preset's part (see [`wordcraft_doc::preset::solid`]) placed in the shape's box `r`.
pub(crate) fn solid_path(r: &Rect, segs: &[wordcraft_doc::graphic::PathSeg]) -> Option<Path> {
    if !(ok(r.x) && ok(r.y) && ok(r.w) && ok(r.h)) {
        return None;
    }
    let mut pb = PathBuilder::new();
    push_segs(&mut pb, segs, r.x, r.y);
    pb.finish()
}

/// Add path `segs` moved by (`dx`, `dy`) to `pb`.
fn push_segs(pb: &mut PathBuilder, segs: &[wordcraft_doc::graphic::PathSeg], dx: f32, dy: f32) {
    use wordcraft_doc::graphic::PathSeg;
    for seg in segs {
        match *seg {
            PathSeg::Move(x, y) => pb.move_to(x + dx, y + dy),
            PathSeg::Line(x, y) => pb.line_to(x + dx, y + dy),
            PathSeg::Cubic(a, b, c, d, e, f) => pb.cubic_to(a + dx, b + dy, c + dx, d + dy, e + dx, f + dy),
            PathSeg::Close => pb.close(),
        }
    }
}

/// Add a shape's outline (see [`shape_path`]) to `pb`; false (nothing added) when `r` is unusable.
pub(crate) fn push_shape(pb: &mut PathBuilder, kind: ShapeKind, r: &Rect, corner: Option<u32>) -> bool {
    let flat_ok = kind.is_open() && r.w.max(r.h) > 0.0 && r.w.min(r.h) >= 0.0;
    if !(ok(r.x) && ok(r.y) && ok(r.w) && ok(r.h)) || !(flat_ok || r.w > 0.0 && r.h > 0.0) {
        return false;
    }
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let (cx, cy) = (x0 + r.w / 2.0, y0 + r.h / 2.0);
    let poly = |pb: &mut PathBuilder, pts: &[(f32, f32)]| {
        for (i, (x, y)) in pts.iter().enumerate() {
            if i == 0 {
                pb.move_to(*x, *y);
            } else {
                pb.line_to(*x, *y);
            }
        }
        pb.close();
    };
    const K: f32 = 0.552_284_8;
    let ellipse = |pb: &mut PathBuilder, cx: f32, cy: f32, rx: f32, ry: f32| {
        pb.move_to(cx + rx, cy);
        pb.cubic_to(cx + rx, cy + ry * K, cx + rx * K, cy + ry, cx, cy + ry);
        pb.cubic_to(cx - rx * K, cy + ry, cx - rx, cy + ry * K, cx - rx, cy);
        pb.cubic_to(cx - rx, cy - ry * K, cx - rx * K, cy - ry, cx, cy - ry);
        pb.cubic_to(cx + rx * K, cy - ry, cx + rx, cy - ry * K, cx + rx, cy);
        pb.close();
    };
    match kind {
        // A freeform is drawn from its own paths; without them, its frame.
        ShapeKind::Rectangle | ShapeKind::TextBox | ShapeKind::Freeform => poly(pb, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]),
        ShapeKind::RoundedRectangle => {
            let rad = wordcraft_doc::connector::corner_radius(corner, r.w, r.h);
            let k = rad * (1.0 - K);
            pb.move_to(x0 + rad, y0);
            pb.line_to(x1 - rad, y0);
            pb.cubic_to(x1 - k, y0, x1, y0 + k, x1, y0 + rad);
            pb.line_to(x1, y1 - rad);
            pb.cubic_to(x1, y1 - k, x1 - k, y1, x1 - rad, y1);
            pb.line_to(x0 + rad, y1);
            pb.cubic_to(x0 + k, y1, x0, y1 - k, x0, y1 - rad);
            pb.line_to(x0, y0 + rad);
            pb.cubic_to(x0, y0 + k, x0 + k, y0, x0 + rad, y0);
            pb.close();
        }
        ShapeKind::Ellipse => ellipse(pb, cx, cy, r.w / 2.0, r.h / 2.0),
        ShapeKind::FlowchartOr => {
            ellipse(pb, cx, cy, r.w / 2.0, r.h / 2.0);
            pb.move_to(x0, cy);
            pb.line_to(x1, cy);
            pb.move_to(cx, y0);
            pb.line_to(cx, y1);
        }
        ShapeKind::Hexagon
        | ShapeKind::Octagon
        | ShapeKind::Pentagon
        | ShapeKind::Parallelogram
        | ShapeKind::Trapezoid
        | ShapeKind::Plus
        | ShapeKind::Chevron
        | ShapeKind::Decagon
        | ShapeKind::FlowchartPreparation => {
            let unit = wordcraft_doc::preset::polygon(kind, r.w, r.h).unwrap_or_default();
            let pts: Vec<(f32, f32)> = unit.iter().map(|(x, y)| (x0 + x * r.w, y0 + y * r.h)).collect();
            poly(pb, &pts)
        }
        ShapeKind::Can | ShapeKind::Cube | ShapeKind::FlowchartMagneticDisk => match wordcraft_doc::preset::solid(kind, r.w, r.h, corner) {
            Some(sd) => push_segs(pb, &sd.silhouette, x0, y0),
            None => poly(pb, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]),
        },
        ShapeKind::Triangle => poly(pb, &[(cx, y0), (x1, y1), (x0, y1)]),
        ShapeKind::RightTriangle => poly(pb, &[(x0, y0), (x1, y1), (x0, y1)]),
        ShapeKind::Diamond => poly(pb, &[(cx, y0), (x1, cy), (cx, y1), (x0, cy)]),
        // DrawingML's `line`: top-left to bottom-right (flips give the other directions).
        ShapeKind::Line => {
            pb.move_to(x0, y0);
            pb.line_to(x1, y1);
        }
        // Connectors are drawn as paths (`Draw::Path`); this is their frame's diagonal.
        ShapeKind::StraightConnector | ShapeKind::ElbowConnector | ShapeKind::CurvedConnector => {
            pb.move_to(x0, y0);
            pb.line_to(x1, y1);
        }
        ShapeKind::Arrow | ShapeKind::ArrowLeft | ShapeKind::ArrowUp | ShapeKind::ArrowDown | ShapeKind::ArrowLeftRight | ShapeKind::ArrowUpDown => {
            let pts: Vec<(f32, f32)> =
                wordcraft_doc::wrap::arrow_outline(kind, r.w, r.h).iter().map(|&(u, v)| (x0 + u * r.w, y0 + v * r.h)).collect();
            poly(pb, &pts)
        }
        ShapeKind::Star
        | ShapeKind::Star4
        | ShapeKind::Star6
        | ShapeKind::Star7
        | ShapeKind::Star8
        | ShapeKind::Star10
        | ShapeKind::Star12
        | ShapeKind::Star16
        | ShapeKind::Star24
        | ShapeKind::Star32 => {
            let pts: Vec<(f32, f32)> =
                wordcraft_doc::wrap::star_outline(kind).unwrap_or_default().iter().map(|&(u, v)| (x0 + u * r.w, y0 + v * r.h)).collect();
            poly(pb, &pts);
        }
        ShapeKind::Heart => {
            let (w, h) = (r.w, r.h);
            pb.move_to(cx, y0 + h * 0.3);
            pb.cubic_to(cx, y0, x0, y0, x0, y0 + h * 0.3);
            pb.cubic_to(x0, y0 + h * 0.6, cx - w * 0.1, y0 + h * 0.75, cx, y1);
            pb.cubic_to(cx + w * 0.1, y0 + h * 0.75, x1, y0 + h * 0.6, x1, y0 + h * 0.3);
            pb.cubic_to(x1, y0, cx, y0, cx, y0 + h * 0.3);
            pb.close();
        }
        // The outer rectangle and the hole wound the other way: a hole under either fill rule.
        ShapeKind::Frame => {
            poly(pb, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
            let t = wordcraft_doc::connector::frame_width(corner, r.w, r.h);
            let (i0, j0, i1, j1) = (x0 + t, y0 + t, x1 - t, y1 - t);
            if i1 > i0 && j1 > j0 {
                poly(pb, &[(i0, j0), (i0, j1), (i1, j1), (i1, j0)]);
            }
        }
    }
    true
}

/// A bevel's lighting over the shape's fill, inside its outline (the raster renderer's bands,
/// see [`wordcraft_doc::effects::bevel_bands`]).
pub(crate) fn shape_bevel(s: &mut Surface, (kind, corner): (ShapeKind, Option<u32>), rect: &Rect, bevel: wordcraft_doc::effects::Bevel) {
    s.set_stroke(None);
    for b in wordcraft_doc::effects::bevel_bands(bevel, rect.w, rect.h) {
        let inner = grown(rect, -b.inset, 0.0, 0.0);
        let Some(clip) = shape_path(kind, &inner, corner) else { continue };
        let mut pb = PathBuilder::new();
        if !(push_shape(&mut pb, kind, &inner, corner) && push_shape(&mut pb, kind, &grown(rect, -b.inset, b.dx, b.dy), corner)) {
            continue;
        }
        let Some(band) = pb.finish() else { continue };
        let c = if b.light { Rgb(0xFF, 0xFF, 0xFF) } else { Rgb(0, 0, 0) };
        s.push_clip_path(&clip, &FillRule::NonZero);
        s.set_fill(Some(Fill { rule: FillRule::EvenOdd, ..fill(c, b.alpha) }));
        s.draw_path(&band);
        s.pop();
    }
    s.set_fill(None);
}

/// A shape's inner shadow, over its fill and under its outline: bands of the region outside the
/// outline, moved by the shadow's offset, clipped to the outline (even-odd: a big box with the
/// moved outline cut out), as the raster renderer draws it.
pub(crate) fn inner_shadow(s: &mut Surface, (kind, corner): (ShapeKind, Option<u32>), rect: &Rect, sh: &wordcraft_doc::effects::InnerShadow) {
    let Some(clip) = shape_path(kind, rect, corner) else { return };
    let (dx, dy) = sh.offset();
    let reach = sh.blur + sh.distance + 2.0;
    let outer = grown(rect, reach, 0.0, 0.0);
    let Some(outer_box) = krilla::geom::Rect::from_xywh(outer.x, outer.y, outer.w, outer.h) else { return };
    s.push_clip_path(&clip, &FillRule::NonZero);
    s.set_stroke(None);
    for (g, a) in wordcraft_doc::effects::inner_shadow_bands(sh) {
        let mut pb = PathBuilder::new();
        pb.push_rect(outer_box);
        let hole = grown(rect, g, dx, dy);
        if hole.w > 0.0 && hole.h > 0.0 {
            push_shape(&mut pb, kind, &hole, corner);
        }
        let Some(band) = pb.finish() else { continue };
        s.set_fill(Some(Fill { rule: FillRule::EvenOdd, ..fill(sh.color, a) }));
        s.draw_path(&band);
    }
    s.set_fill(None);
    s.pop();
}

/// Map the document cap to the PDF backend for both shape and path outlines.
pub(crate) fn pdf_line_cap(cap: wordcraft_doc::connector::LineCap) -> LineCap {
    match cap {
        wordcraft_doc::connector::LineCap::Flat => LineCap::Butt,
        wordcraft_doc::connector::LineCap::Square => LineCap::Square,
        wordcraft_doc::connector::LineCap::Round => LineCap::Round,
    }
}
