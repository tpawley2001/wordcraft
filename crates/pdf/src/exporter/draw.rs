use super::text::GlyphPaint;
use super::{
    Draw, Exporter, Fill, FillRule, LineCap, LineJoin, LineStyle, PathBuilder, Rect, Rgb, ShapeKind, Size, Stroke, StrokeDash, Surface, Transform,
    append_path, fill, grown, inner_shadow, krilla, norm, ok, paint_fill, pdf_line_cap, rect_path, rgb, shape_bevel, shape_effects, shape_path,
    shape_reflection, solid_path, vector_picture,
};
use wordcraft_doc::picfx::PicFx;
use wordcraft_layout::display::underline_waves;

impl Exporter<'_> {
    /// Paint one display item on the PDF surface in its current point-coordinate system.
    /// Nested clips and turns are pushed and popped around their child items. Shape and path
    /// outlines set their own dash and cap state, then clear their fill and stroke; ink retains
    /// round caps independently of the optional shape-outline setting.
    pub(super) fn draw(&mut self, s: &mut Surface, d: &Draw) {
        match d {
            Draw::Figure { draws, .. } => {
                for d in draws {
                    self.draw(s, d);
                }
            }
            Draw::Glyphs { face, size, glyphs, color, alpha, synth_bold, synth_italic, text, link, ranges, x_scale, missing_widths, .. } => {
                let paint = GlyphPaint { color: *color, alpha: *alpha, bold: *synth_bold, italic: *synth_italic };
                match glyphs.first().map(|g| g.1).filter(|_| x_scale.is_finite() && *x_scale > 0.0 && (x_scale - 1.0).abs() > 1e-4) {
                    // Scaled letters (`w:w`): drawn stretched across from the run's start, their
                    // positions brought back so the stretch puts each where the layout has it.
                    Some(x0) => {
                        let k = *x_scale;
                        let moved: Vec<(u32, f32, f32)> = glyphs.iter().map(|&(g, x, y)| (g, x0 + (x - x0) / k, y)).collect();
                        s.push_transform(&Transform::from_row(k, 0.0, 0.0, 1.0, x0 * (1.0 - k), 0.0));
                        self.glyphs(s, (face, missing_widths.as_ref()), *size, &moved, paint, (text, ranges));
                        s.pop();
                    }
                    None => self.glyphs(s, (face, missing_widths.as_ref()), *size, glyphs, paint, (text, ranges)),
                }
                if let Some(l) = link {
                    self.link_rect(face, *size, glyphs, l);
                }
            }
            Draw::Fill { rect, color, alpha, .. } => {
                if let Some(p) = rect_path(rect) {
                    s.set_stroke(None);
                    s.set_fill(Some(fill(*color, *alpha)));
                    s.draw_path(&p);
                    s.set_fill(None);
                }
            }
            Draw::Line { x0, y0, x1, y1, width, color, stroke, alpha, .. } => self.line(s, (*x0, *y0, *x1, *y1), *width, *color, *stroke, *alpha),
            Draw::Image { rect, media, crop, alpha, fx, .. } => self.picture(s, rect, media, crop, *alpha, *fx),
            Draw::Path { segs, fill: f, stroke, stroke_width, dash, cap } => {
                let mut pb = PathBuilder::new();
                append_path(&mut pb, &wordcraft_layout::display::seg_path(segs));
                let Some(p) = pb.finish() else { return };
                s.set_fill(f.as_ref().map(paint_fill));
                s.set_stroke(stroke.map(|c| Stroke {
                    paint: rgb::Color::new(c.0, c.1, c.2).into(),
                    // Width 0 (or none) is a hairline.
                    width: if stroke_width.is_finite() && *stroke_width > 0.0 { stroke_width.clamp(0.25, 200.0) } else { 0.75 },
                    dash: (!dash.is_empty()).then(|| StrokeDash { array: dash.clone(), offset: 0.0 }),
                    line_cap: pdf_line_cap(*cap),
                    ..Default::default()
                }));
                if f.is_some() || stroke.is_some() {
                    s.draw_path(&p);
                }
                s.set_fill(None);
                s.set_stroke(None);
            }
            Draw::ShapePicture { rect, kind, corner, media, clip, effects, stroke_width, tile } => {
                // The filled shape's shadow and glow, under the picture.
                let fx = effects.sanitized();
                if !fx.is_empty() && clip.is_empty() {
                    shape_effects(s, (*kind, *corner), rect, &fx, (true, stroke_width.is_some(), stroke_width.unwrap_or(0.0)));
                }
                // The picture stretched over the box, inside the outline (or a freeform's paths) only.
                let clip = if clip.is_empty() {
                    shape_path(*kind, rect, *corner)
                } else {
                    let mut pb = PathBuilder::new();
                    append_path(&mut pb, &wordcraft_layout::display::seg_path(clip));
                    pb.finish()
                };
                let Some(clip) = clip else { return };
                s.push_clip_path(&clip, &FillRule::NonZero);
                if !(*tile && self.tiled_picture(s, rect, media)) {
                    self.picture(s, rect, media, &[0.0; 4], 1.0, PicFx::default());
                }
                s.pop();
            }
            Draw::Ink { pts, color, width, alpha } => {
                let mut pb = PathBuilder::new();
                let mut used = 0usize;
                let mut last = (0.0, 0.0);
                for &(x, y) in pts.iter().filter(|(x, y)| ok(*x) && ok(*y)) {
                    if used > 0 {
                        pb.line_to(x, y);
                    } else {
                        pb.move_to(x, y);
                    }
                    used += 1;
                    last = (x, y);
                }
                // A tap (one usable point): a zero-length line, which round caps draw as a dot.
                if used == 1 {
                    pb.line_to(last.0, last.1);
                }
                let Some(p) = pb.finish() else { return };
                s.set_fill(None);
                s.set_stroke(Some(Stroke {
                    paint: rgb::Color::new(color.0, color.1, color.2).into(),
                    width: if width.is_finite() { width.clamp(0.25, 200.0) } else { 1.0 },
                    opacity: norm(*alpha),
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                }));
                s.draw_path(&p);
                s.set_stroke(None);
            }
            Draw::Shape { rect, kind, fill: f, stroke, stroke_width, effects, corner, dash, cap } => {
                let Some(p) = shape_path(*kind, rect, *corner) else { return };
                let can_fill = *kind != ShapeKind::Line;
                let fx = effects.sanitized();
                if !fx.is_empty() && (f.is_some() && can_fill || stroke.is_some()) {
                    shape_effects(s, (*kind, *corner), rect, &fx, (f.is_some() && can_fill, stroke.is_some(), *stroke_width));
                    if let Some(r) = fx.reflection {
                        shape_reflection(s, (*kind, *corner), rect, (f.as_ref().filter(|_| can_fill), *stroke, *stroke_width), &r);
                    }
                }
                // Soft edges: the fill fades out toward the outline (which fades with it).
                if let (Some(rad), Some(c), true) = (fx.soft_edge, f.as_ref(), can_fill) {
                    let rad = rad.min(rect.w.min(rect.h) / 2.0).max(0.0);
                    s.set_stroke(None);
                    for (g, paint) in c.soft_bands(rad) {
                        if let Some(p) = shape_path(*kind, &grown(rect, g, 0.0, 0.0), *corner) {
                            s.set_fill(Some(paint_fill(&paint)));
                            s.draw_path(&p);
                        }
                    }
                    s.set_fill(None);
                    if let Some(sh) = fx.inner_shadow {
                        inner_shadow(s, (*kind, *corner), rect, &sh);
                    }
                    return;
                }
                let fill_ok = f.is_some() && can_fill;
                let inner = fx.inner_shadow.filter(|_| fill_ok);
                let bevel = fx.bevel.filter(|_| fill_ok);
                let line = stroke.map(|c| Stroke {
                    paint: rgb::Color::new(c.0, c.1, c.2).into(),
                    width: if stroke_width.is_finite() { stroke_width.clamp(0.25, 200.0) } else { 0.75 },
                    dash: (!dash.is_empty()).then(|| StrokeDash { array: dash.clone(), offset: 0.0 }),
                    line_cap: pdf_line_cap(*cap),
                    ..Default::default()
                });
                // A can, cube or magnetic disk: its fill, its shaded faces (a solid colour only),
                // then its line along the outline and the edges inside it.
                if let Some(sd) = wordcraft_doc::preset::solid(*kind, rect.w, rect.h, *corner) {
                    s.set_stroke(None);
                    if let Some(paint) = f.as_ref().filter(|_| fill_ok) {
                        s.set_fill(Some(paint_fill(paint)));
                        s.draw_path(&p);
                        if let wordcraft_layout::display::Paint::Solid(c, a) = paint {
                            for (shade, segs) in &sd.faces {
                                if let Some(face) = solid_path(rect, segs) {
                                    s.set_fill(Some(fill(shade.apply(*c), *a)));
                                    s.draw_path(&face);
                                }
                            }
                        }
                    }
                    if let Some(sh) = inner {
                        inner_shadow(s, (*kind, *corner), rect, &sh);
                    }
                    if let Some(b) = bevel {
                        shape_bevel(s, (*kind, *corner), rect, b);
                    }
                    s.set_fill(None);
                    if let (Some(mut l), Some(o)) = (line, solid_path(rect, &sd.outline)) {
                        l.line_join = if sd.round_joins { LineJoin::Round } else { LineJoin::Miter };
                        s.set_stroke(Some(l));
                        s.draw_path(&o);
                    }
                    s.set_stroke(None);
                    return;
                }
                if inner.is_some() || bevel.is_some() {
                    // The fill, then the inner shadow and the bevel's light over it, then the outline on top.
                    s.set_stroke(None);
                    s.set_fill(f.as_ref().map(paint_fill));
                    s.draw_path(&p);
                    if let Some(sh) = inner {
                        inner_shadow(s, (*kind, *corner), rect, &sh);
                    }
                    if let Some(b) = bevel {
                        shape_bevel(s, (*kind, *corner), rect, b);
                    }
                    s.set_fill(None);
                    if line.is_some() {
                        s.set_stroke(line);
                        s.draw_path(&p);
                    }
                } else if fill_ok || stroke.is_some() {
                    s.set_fill(f.as_ref().filter(|_| can_fill).map(paint_fill));
                    s.set_stroke(line);
                    s.draw_path(&p);
                }
                s.set_fill(None);
                s.set_stroke(None);
            }
            Draw::Art { path, fx, color, alpha, .. } => {
                for l in wordcraft_layout::wordart::art_layers(path, fx, *color, *alpha) {
                    let mut pb = PathBuilder::new();
                    append_path(&mut pb, &l.path);
                    let Some(p) = pb.finish() else { continue };
                    if let Some(g) = l.band {
                        art_band(s, &p, &l, g);
                        continue;
                    }
                    let Fill { paint, opacity, .. } = paint_fill(&l.paint);
                    match l.stroke {
                        Some(w) => {
                            s.set_fill(None);
                            s.set_stroke(Some(Stroke {
                                paint,
                                width: w.clamp(0.1, 400.0),
                                opacity,
                                line_join: LineJoin::Round,
                                ..Default::default()
                            }));
                        }
                        None => {
                            s.set_stroke(None);
                            s.set_fill(Some(Fill { paint, opacity, rule: FillRule::NonZero }));
                        }
                    }
                    s.draw_path(&p);
                }
                s.set_fill(None);
                s.set_stroke(None);
            }
            Draw::Mark { .. } | Draw::MarkText { .. } => {}
            Draw::Clip { rect, items } => {
                let Some(clip) = rect_path(rect) else { return };
                s.push_clip_path(&clip, &FillRule::NonZero);
                for it in items {
                    self.draw(s, it);
                }
                s.pop();
            }
            Draw::Turned { x, y, turn, items } => {
                if !ok(*x) || !ok(*y) {
                    return;
                }
                let m = Draw::turn_matrix(*turn, *x, *y);
                let [a, b, c, d, e, f] = m;
                s.push_transform(&Transform::from_row(a, b, c, d, e, f));
                let outer = self.push_turn(m);
                for it in items {
                    self.draw(s, it);
                }
                self.turn = outer;
                s.pop();
            }
            Draw::Rotated { cx, cy, spin, items } => {
                if !ok(*cx) || !ok(*cy) {
                    return;
                }
                let m = spin.matrix(*cx, *cy);
                let [a, b, c, d, e, f] = m;
                s.push_transform(&Transform::from_row(a, b, c, d, e, f));
                let outer = self.push_turn(m);
                for it in items {
                    self.draw(s, it);
                }
                self.turn = outer;
                s.pop();
            }
        }
    }

    fn line(&mut self, s: &mut Surface, (x0, y0, x1, y1): (f32, f32, f32, f32), width: f32, c: Rgb, style: LineStyle, alpha: f32) {
        if ![x0, y0, x1, y1].iter().all(|v| ok(*v)) {
            return;
        }
        let w = if width.is_finite() { width.clamp(0.1, 100.0) } else { 0.5 };
        let paint: krilla::paint::Paint = rgb::Color::new(c.0, c.1, c.2).into();
        let stroke = |width: f32, dash: Option<StrokeDash>, cap: LineCap| Stroke {
            paint: paint.clone(),
            width,
            opacity: norm(alpha),
            dash,
            line_cap: cap,
            ..Default::default()
        };
        let seg = |s: &mut Surface, dx: f32, dy: f32| {
            let mut pb = PathBuilder::new();
            pb.move_to(x0 + dx, y0 + dy);
            pb.line_to(x1 + dx, y1 + dy);
            if let Some(p) = pb.finish() {
                s.draw_path(&p);
            }
        };
        s.set_fill(None);
        match style {
            LineStyle::Solid => {
                s.set_stroke(Some(stroke(w, None, LineCap::Butt)));
                seg(s, 0.0, 0.0);
            }
            LineStyle::Dotted
            | LineStyle::Dashed
            | LineStyle::BorderDotted
            | LineStyle::BorderDashed
            | LineStyle::BorderDotDash
            | LineStyle::BorderDotDotDash => {
                let array = style.dashes().unwrap_or(&[]).iter().map(|k| k * w).collect();
                s.set_stroke(Some(stroke(w, Some(StrokeDash { array, offset: 0.0 }), LineCap::Butt)));
                seg(s, 0.0, 0.0);
            }
            LineStyle::UnderlineDotted
            | LineStyle::UnderlineDash
            | LineStyle::UnderlineDotDash
            | LineStyle::UnderlineDotDotDash
            | LineStyle::UnderlineDashLong => {
                // Underline patterns are in points, not line widths.
                let array = style.underline_pattern().unwrap_or(&[]).to_vec();
                s.set_stroke(Some(stroke(w, Some(StrokeDash { array, offset: 0.0 }), LineCap::Butt)));
                seg(s, 0.0, 0.0);
            }
            LineStyle::UnderlineDouble { .. } => {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len = (dx * dx + dy * dy).sqrt().max(1e-3);
                for (off, t) in style.underline_double(width).into_iter().flatten() {
                    s.set_stroke(Some(stroke(t, None, LineCap::Butt)));
                    seg(s, -dy / len * off, dx / len * off);
                }
            }
            LineStyle::UnderlineWave | LineStyle::UnderlineDoubleWave | LineStyle::UnderlineWavyHeavy => {
                s.set_stroke(Some(stroke(style.underline_wave_pen(), None, LineCap::Butt)));
                for wave in underline_waves(style, (x0, y0, x1, y1), width) {
                    let mut pb = PathBuilder::new();
                    for (i, (x, y)) in wave.into_iter().enumerate() {
                        if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
                    }
                    if let Some(p) = pb.finish() {
                        s.draw_path(&p);
                    }
                }
            }
            LineStyle::Double => {
                // Two thinner lines either side of the centre line.
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len = (dx * dx + dy * dy).sqrt().max(1e-3);
                let (nx, ny) = (-dy / len * w * 0.9, dx / len * w * 0.9);
                s.set_stroke(Some(stroke(w * 0.6, None, LineCap::Butt)));
                seg(s, nx, ny);
                seg(s, -nx, -ny);
            }
            LineStyle::Triple => {
                // Three thin lines, spaced as a double's, across the line's direction.
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len = (dx * dx + dy * dy).sqrt().max(1e-3);
                let (nx, ny) = (-dy / len * w * 1.8, dx / len * w * 1.8);
                s.set_stroke(Some(stroke(w * 0.6, None, LineCap::Butt)));
                seg(s, nx, ny);
                seg(s, 0.0, 0.0);
                seg(s, -nx, -ny);
            }
            LineStyle::Wave => {
                let amp = (w * 1.2).max(0.8);
                let step = amp * 2.0;
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len = (dx * dx + dy * dy).sqrt();
                if len >= 1e-3 {
                    let (ux, uy) = (dx / len, dy / len);
                    let (nx, ny) = (-uy, ux);
                    let mut pb = PathBuilder::new();
                    pb.move_to(x0, y0);
                    let mut t = 0.0;
                    let mut up = true;
                    while t < len && t < 20_000.0 {
                        let nt = (t + step).min(len);
                        let mid_t = (t + nt) / 2.0;
                        let sign = if up { -1.0 } else { 1.0 };
                        let cx = x0 + ux * mid_t + nx * amp * sign;
                        let cy = y0 + uy * mid_t + ny * amp * sign;
                        let ex = x0 + ux * nt;
                        let ey = y0 + uy * nt;
                        pb.quad_to(cx, cy, ex, ey);
                        t = nt;
                        up = !up;
                    }
                    s.set_stroke(Some(stroke(w * 0.8, None, LineCap::Round)));
                    if let Some(p) = pb.finish() {
                        s.draw_path(&p);
                    }
                }
            }
        }
        s.set_stroke(None);
    }

    /// The page's gradient fill, painted as a shape's gradient fill is.
    pub(super) fn page_gradient(&mut self, s: &mut Surface, g: wordcraft_doc::fill::Gradient, w: f32, h: f32) {
        if !(ok(w) && ok(h) && w > 0.0 && h > 0.0) {
            return;
        }
        let Some(p) = rect_path(&Rect::new(0.0, 0.0, w, h)) else { return };
        let fill = wordcraft_doc::fill::Fill::Gradient(std::sync::Arc::new(g));
        let Some(paint) = wordcraft_layout::display::paint_for(&fill, wordcraft_geom::Rect::new(0.0, 0.0, w, h)) else { return };
        s.set_stroke(None);
        s.set_fill(Some(paint_fill(&paint)));
        s.draw_path(&p);
        s.set_fill(None);
    }

    /// The page's pattern fill: the preset's unit tile at 8 points, repeated over the page as
    /// vector marks (the same geometry the screen renderer rasterises).
    pub(super) fn page_pattern(&mut self, s: &mut Surface, p: &wordcraft_doc::PagePattern, w: f32, h: f32) {
        const TILE: f32 = 8.0;
        /// More tiles than this (a page past 1600 points a side) get the back colour only.
        const MAX_TILES: f32 = 40_000.0;
        if !(ok(w) && ok(h) && w > 0.0 && h > 0.0) {
            return;
        }
        let p = p.sanitized();
        let alpha = 1.0 - p.transparency / 100.0;
        let Some(page) = rect_path(&Rect::new(0.0, 0.0, w, h)) else { return };
        if alpha <= 0.0 {
            return;
        }
        s.set_stroke(None);
        let (cols, rows) = ((w / TILE).ceil(), (h / TILE).ceil());
        if !(cols.is_finite() && rows.is_finite()) || cols * rows > MAX_TILES {
            s.set_fill(Some(fill(p.back, alpha)));
            s.draw_path(&page);
            s.set_fill(None);
            return;
        }
        // The back and the marks are one pattern, faded once as a group so the back doesn't
        // show through translucent marks; clipped to the page, as tiles overhang it.
        let faded = alpha < 1.0;
        if faded {
            s.push_opacity(norm(alpha));
        }
        s.push_clip_path(&page, &FillRule::NonZero);
        s.set_fill(Some(fill(p.back, 1.0)));
        s.draw_path(&page);
        let tile = p.tile();
        let (cols, rows) = (cols.max(1.0) as usize, rows.max(1.0) as usize);
        let origins = || (0..rows).flat_map(move |ty| (0..cols).map(move |tx| (tx as f32 * TILE, ty as f32 * TILE)));
        // Every mark of a kind in one path: one path operation a page, not one a tile.
        let mut marks = PathBuilder::new();
        for (ox, oy) in origins() {
            for [x, y, rw, rh] in &tile.rects {
                if let Some(r) = krilla::geom::Rect::from_xywh(ox + x * TILE, oy + y * TILE, rw * TILE, rh * TILE) {
                    marks.push_rect(r);
                }
            }
            for [cx, cy, r] in &tile.dots {
                const K: f32 = 0.552_284_8;
                let (cx, cy, r) = (ox + cx * TILE, oy + cy * TILE, r * TILE);
                marks.move_to(cx + r, cy);
                marks.cubic_to(cx + r, cy + r * K, cx + r * K, cy + r, cx, cy + r);
                marks.cubic_to(cx - r * K, cy + r, cx - r, cy + r * K, cx - r, cy);
                marks.cubic_to(cx - r, cy - r * K, cx - r * K, cy - r, cx, cy - r);
                marks.cubic_to(cx + r * K, cy - r, cx + r, cy - r * K, cx + r, cy);
                marks.close();
            }
        }
        if let Some(path) = marks.finish() {
            s.set_fill(Some(fill(p.fore, 1.0)));
            s.draw_path(&path);
        }
        s.set_fill(None);
        if let Some(width) = tile.strokes.first().map(|st| st[4]) {
            let mut lines = PathBuilder::new();
            for (ox, oy) in origins() {
                for [x0, y0, x1, y1, _] in &tile.strokes {
                    lines.move_to(ox + x0 * TILE, oy + y0 * TILE);
                    lines.line_to(ox + x1 * TILE, oy + y1 * TILE);
                }
            }
            if let Some(path) = lines.finish() {
                s.set_stroke(Some(Stroke {
                    paint: rgb::Color::new(p.fore.0, p.fore.1, p.fore.2).into(),
                    width: (width * TILE).clamp(0.05, TILE),
                    opacity: norm(1.0),
                    line_cap: LineCap::Butt,
                    ..Default::default()
                }));
                s.draw_path(&path);
                s.set_stroke(None);
            }
        }
        s.pop();
        if faded {
            s.pop();
        }
    }

    /// The page's picture or texture fill: tiled at 96 dpi for a `tile` fill (when that is a sane
    /// number of tiles), else stretched over the page.
    pub(super) fn page_picture(&mut self, s: &mut Surface, pic: &wordcraft_doc::PagePicture, w: f32, h: f32) {
        const MAX_TILES: f32 = 4096.0;
        if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
            return;
        }
        let dims = self
            .doc
            .media
            .get(&pic.media)
            .and_then(|b| image::ImageReader::new(std::io::Cursor::new(b.as_slice())).with_guessed_format().ok()?.into_dimensions().ok());
        // Centred once at its natural size (an ODT page background that doesn't repeat).
        if let Some((pw, ph)) = dims.filter(|_| pic.fill_type.eq_ignore_ascii_case("center")) {
            let (iw, ih) = centred_size(pw, ph, w, h);
            self.picture(s, &Rect::new((w - iw) / 2.0, (h - ih) / 2.0, iw, ih), &pic.media, &[0.0; 4], 1.0, PicFx::default());
            return;
        }
        if let Some((pw, ph)) = dims.filter(|_| pic.fill_type.eq_ignore_ascii_case("tile")) {
            let (tw, th) = (pw as f32 * 0.75, ph as f32 * 0.75);
            if tw >= 1.0 && th >= 1.0 && (w / tw).ceil() * (h / th).ceil() <= MAX_TILES {
                let mut y = 0.0;
                while y < h {
                    let mut x = 0.0;
                    while x < w {
                        self.picture(s, &Rect::new(x, y, tw, th), &pic.media, &[0.0; 4], 1.0, PicFx::default());
                        x += tw;
                    }
                    y += th;
                }
                return;
            }
        }
        self.picture(s, &Rect::new(0.0, 0.0, w, h), &pic.media, &[0.0; 4], 1.0, PicFx::default());
    }

    /// Picture `media` repeated at its own size (96 dpi) over `rect` from its top-left corner;
    /// false (nothing drawn) when its size isn't known or the tiles would be too many.
    fn tiled_picture(&mut self, s: &mut Surface, rect: &Rect, media: &str) -> bool {
        const MAX_TILES: f32 = 4096.0;
        let Some((pw, ph)) = self.doc.media.get(media).and_then(|b| wordcraft_geom::picture::background_size(b)) else { return false };
        let (tw, th) = (pw as f32 * 0.75, ph as f32 * 0.75);
        let (w, h) = (rect.w, rect.h);
        if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && tw >= 1.0 && th >= 1.0 && (w / tw).ceil() * (h / th).ceil() <= MAX_TILES) {
            return false;
        }
        let mut y = 0.0;
        while y < h {
            let mut x = 0.0;
            while x < w {
                self.picture(s, &Rect::new(rect.x + x, rect.y + y, tw, th), media, &[0.0; 4], 1.0, PicFx::default());
                x += tw;
            }
            y += th;
        }
        true
    }

    fn picture(&mut self, s: &mut Surface, rect: &Rect, media: &str, crop: &[f32; 4], alpha: f32, fx: PicFx) {
        let Some(clip) = rect_path(rect) else { return };
        if let Some(v) = self.vector(media) {
            vector_picture(self, s, &v, rect, crop, &clip, alpha);
            return;
        }
        if self.doc.picture_is_frame(media) {
            // A picture linked to a file we don't have: an empty frame of its size, as Word prints it.
            s.set_fill(None);
            s.set_stroke(Some(Stroke { paint: rgb::Color::new(0x40, 0x40, 0x40).into(), width: 0.75, ..Default::default() }));
            s.draw_path(&clip);
            s.set_stroke(None);
            return;
        }
        let Some(img) = self.image(media, fx) else {
            s.set_stroke(None);
            s.set_fill(Some(fill(Rgb(0xD0, 0xD0, 0xD0), 1.0)));
            s.draw_path(&clip);
            s.set_fill(None);
            return;
        };
        let [cl, ct, vis_w, vis_h] = wordcraft_metafile::frame_window(*crop).map(|v| v as f32);
        let (fw, fh) = (rect.w / vis_w, rect.h / vis_h);
        let Some(size) = Size::from_wh(fw.max(0.01), fh.max(0.01)) else { return };
        let fade = alpha < 0.999;
        if fade {
            s.push_opacity(norm(alpha));
        }
        s.push_clip_path(&clip, &FillRule::NonZero);
        s.push_transform(&Transform::from_translate(rect.x - cl * fw, rect.y - ct * fh));
        s.draw_image(img, size);
        s.pop();
        s.pop();
        if fade {
            s.pop();
        }
    }
}

/// A centred page picture's size: its natural size (pixels at 96 dpi), scaled down by one factor
/// for both sides when it is more than four pages wide or tall, so it keeps its shape.
fn centred_size(pw: u32, ph: u32, w: f32, h: f32) -> (f32, f32) {
    let (nw, nh) = (pw as f32 * 0.75, ph as f32 * 0.75);
    if !(nw > 0.0 && nh > 0.0) {
        return (0.0, 0.0);
    }
    let k = ((w * 4.0) / nw).min((h * 4.0) / nh).min(1.0);
    (nw * k, nh * k)
}

/// One band of a blurred text shadow ([`wordcraft_layout::wordart::ArtLayer::band`]) as a single
/// shape at the band's opacity: the fill with a round-joined stroke added (grown), or the fill
/// through a luminosity mask that is white inside the outline and black under the stroke (shrunk).
fn art_band(s: &mut Surface, p: &krilla::geom::Path, l: &wordcraft_layout::wordart::ArtLayer, g: f32) {
    let (paint, a) = l.band_parts();
    let width = (2.0 * g.abs()).clamp(0.1, 400.0);
    let round = |paint: Fill| Stroke { paint: paint.paint, width, opacity: paint.opacity, line_join: LineJoin::Round, ..Default::default() };
    s.push_opacity(norm(a));
    let solid = paint_fill(&paint);
    if g < 0.0 {
        let mut sb = s.stream_builder();
        let mut m = sb.surface();
        m.set_stroke(None);
        m.set_fill(Some(fill(Rgb::WHITE, 1.0)));
        m.draw_path(p);
        m.set_fill(None);
        m.set_stroke(Some(round(fill(Rgb::BLACK, 1.0))));
        m.draw_path(p);
        m.finish();
        let mask = krilla::mask::Mask::new(sb.finish(), krilla::mask::MaskType::Luminosity);
        s.push_mask(mask);
        s.set_stroke(None);
        s.set_fill(Some(solid));
        s.draw_path(p);
        s.pop();
    } else {
        s.set_stroke(None);
        s.set_fill(Some(solid.clone()));
        s.draw_path(p);
        s.set_fill(None);
        s.set_stroke(Some(round(solid)));
        s.draw_path(p);
    }
    s.set_fill(None);
    s.set_stroke(None);
    s.pop();
}

#[cfg(test)]
mod centred_tests {
    #[test]
    fn a_centred_picture_too_big_keeps_its_shape() {
        // Fits: natural size.
        assert_eq!(super::centred_size(400, 200, 612.0, 792.0), (300.0, 150.0));
        // Very wide: scaled by one factor to four pages wide, height in proportion.
        let (w, h) = super::centred_size(40_000, 1_000, 100.0, 100.0);
        assert!((w - 400.0).abs() < 0.01 && (h - 10.0).abs() < 0.01, "{w} x {h}");
        assert_eq!(super::centred_size(0, 10, 100.0, 100.0), (0.0, 0.0));
    }
}
