use super::canvas::{Look, Rect, clip_text, fill, point_segments, stroke, text_in, text_w, widest};
use super::format::format_value;
use super::model::{DataLabel, Kind, LabelParts, LabelPos, Series};
use super::plot::{Axes, AxisFit, has_values};
use super::{Chart, FRAC_PI_2, GAP, GraphicItem, LINE, PathSeg, Rgb, ShapeKind, TAU, TextAlign};

pub(super) fn pie(out: &mut Vec<GraphicItem>, c: &Chart, area: Rect) {
    let Some(grp) = c.groups.first() else { return };
    let Some(s) = grp.series.first() else { return };
    let vals: Vec<f64> = s.values.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
    let total: f64 = vals.iter().sum();
    let r = (area.w.min(area.h) / 2.0 - 2.0) as f64;
    if !(total > 0.0 && total.is_finite() && r >= 1.0) {
        return;
    }
    // Exploded slices (c:explosion, percent of the radius) move out along their bisector; the
    // pie shrinks so the farthest one still fits.
    let explode = |i: usize| f64::from(s.explosion.get(i).copied().unwrap_or(0)) / 100.0;
    let most = vals.iter().enumerate().filter(|(_, v)| **v > 0.0).map(|(i, _)| explode(i)).fold(0.0, f64::max);
    let r = if most > 0.0 { r / (1.0 + most) } else { r };
    let (pcx, pcy) = ((area.x + area.w / 2.0) as f64, (area.y + area.h / 2.0) as f64);
    let inner = if c.kind == Kind::Doughnut { r * c.hole as f64 } else { 0.0 };
    let mut a = c.first_angle.to_radians();
    let mut labels = Vec::new();
    for (i, v) in vals.iter().enumerate() {
        if *v <= 0.0 {
            continue;
        }
        let b = a + v / total * TAU;
        let (cx, cy) = if explode(i) > 0.0 { polar(pcx, pcy, explode(i) * r, (a + b) / 2.0) } else { (pcx, pcy) };
        // An exploded slice's arcs meet at its bisector, so the outline has a vertex there.
        let sweep = |segs: &mut Vec<PathSeg>, rad: f64, from: f64, to: f64| {
            if explode(i) > 0.0 {
                let m = (from + to) / 2.0;
                arc(segs, (cx, cy, rad), from, m);
                arc(segs, (cx, cy, rad), m, to);
            } else {
                arc(segs, (cx, cy, rad), from, to);
            }
        };
        let mut segs = Vec::new();
        if inner > 0.0 {
            segs.push(pt(polar(cx, cy, r, a)));
            sweep(&mut segs, r, a, b);
            segs.push(line_to(polar(cx, cy, inner, b)));
            sweep(&mut segs, inner, b, a);
        } else {
            segs.push(pt((cx, cy)));
            segs.push(line_to(polar(cx, cy, r, a)));
            sweep(&mut segs, r, a, b);
        }
        segs.push(PathSeg::Close);
        fill(out, segs, c.point_colour(grp, 0, i));
        if let Some(text) = label_of(s, i) {
            // Halfway across the ring (pie: two thirds out from the centre, or as `c:dLblPos`
            // says: centred, near the rim, or just outside it).
            let pos = if inner > 0.0 { None } else { label_pos(s, i) };
            let lines = text.split('\n').count().min(MAX_LABEL_LINES) as f64;
            let (at, inside) = match pos {
                _ if inner > 0.0 => ((r + inner) / 2.0, true),
                Some(LabelPos::Center) => (r * 0.5, true),
                Some(LabelPos::InsideEnd) => (r * 0.8, true),
                Some(LabelPos::OutsideEnd) => (r + (c.text_size * LINE) as f64 * lines / 2.0 + 2.0, false),
                _ => (r * 0.65, true),
            };
            let (x, y) = polar(cx, cy, at, (a + b) / 2.0);
            // An outside label is drawn above its point: lower it so it centres there.
            let y = if inside { y } else { y + (c.text_size * LINE) as f64 * lines / 2.0 };
            labels.push(DataLabel { x: x as f32, y: y as f32, text, inside });
        }
        a = b;
    }
    draw_data_labels(out, &labels, c.text_size, false, c.auto.text);
}

/// A radar chart in `area`: category spokes from the centre, concentric grid polygons at the value
/// ticks, one polygon per series (filled, or outlined with markers) and the category labels at the
/// spoke ends. The lowest tick is the centre.
pub(super) fn radar(out: &mut Vec<GraphicItem>, c: &Chart, area: Rect) {
    const MARKER: f32 = 5.0;
    if c.n == 0 {
        return;
    }
    let fs = c.text_size;
    let lh = fs * LINE;
    let plain = Look { size: fs, bold: false, color: c.auto.text };
    let labelled = c.cats.iter().any(|s| !s.is_empty());
    let side = if labelled { widest(&c.cats, fs).min(area.w * 0.25) + GAP + 2.0 } else { 0.0 };
    let vert = if labelled { lh + GAP } else { 0.0 };
    let r = ((area.w / 2.0 - side).min(area.h / 2.0 - vert) - 2.0) as f64;
    if r.is_nan() || r < 8.0 {
        return;
    }
    let (cx, cy) = ((area.x + area.w / 2.0) as f64, (area.y + area.h / 2.0) as f64);
    // The radial axis fits its steps to the diameter.
    let vs = Axes::with(c, Some(AxisFit { len_pt: 2.0 * r, label_pt: f64::from(c.val.label_size.unwrap_or(fs)) }), None).vs;
    let span = vs.hi - vs.lo;
    let angle = |i: usize| i as f64 / c.n as f64 * TAU;
    let at = |v: f64, i: usize| {
        let t = if span > 0.0 { ((v - vs.lo) / span).clamp(0.0, 1.0) } else { 0.0 };
        polar(cx, cy, r * t, angle(i))
    };
    let ticks = vs.ticks();
    if c.val.grid {
        for t in ticks.iter().skip(1) {
            let mut segs: Vec<PathSeg> = (0..c.n).map(|i| if i == 0 { pt(at(*t, i)) } else { line_to(at(*t, i)) }).collect();
            segs.push(PathSeg::Close);
            stroke(out, segs, c.auto.grid, 0.75);
        }
    }
    for i in 0..c.n {
        let end = polar(cx, cy, r, angle(i));
        stroke(out, vec![pt((cx, cy)), line_to(end)], c.auto.grid, 0.75);
    }
    let mut labels = Vec::new();
    let Some(grp) = c.groups.first() else { return };
    for (j, s) in grp.series.iter().enumerate().filter(|(_, s)| has_values(s)) {
        let col = c.series_colour(grp, j);
        // A missing value counts as the centre, as Word draws it.
        let ring: Vec<(f64, f64)> = (0..c.n).map(|i| at(s.values.get(i).copied().flatten().unwrap_or(vs.lo), i)).collect();
        let mut segs: Vec<PathSeg> = ring.iter().enumerate().map(|(i, p)| if i == 0 { pt(*p) } else { line_to(*p) }).collect();
        segs.push(PathSeg::Close);
        if c.radar_fill {
            fill(out, segs.clone(), col);
        }
        if c.segmented(grp, j) {
            let pts: Vec<Option<(f32, f32)>> = ring.iter().map(|p| Some((p.0 as f32, p.1 as f32))).collect();
            point_segments(out, &pts, true, |i| c.line_colour(grp, j, i), s.line_w);
        } else {
            stroke(out, segs, col, s.line_w);
        }
        for (i, p) in ring.iter().enumerate() {
            if c.radar_marks && s.values.get(i).copied().flatten().is_some() {
                let rect = [p.0 as f32 - MARKER / 2.0, p.1 as f32 - MARKER / 2.0, MARKER, MARKER];
                let fill = Some(c.marker_colour(grp, j, i));
                out.push(GraphicItem::Shape { rect, kind: ShapeKind::Ellipse, fill, stroke: None, stroke_width: 0.0 });
            }
            if let Some(text) = label_of(s, i) {
                labels.push(DataLabel { x: p.0 as f32, y: p.1 as f32, text, inside: false });
            }
        }
    }
    draw_data_labels(out, &labels, fs, false, c.auto.text);
    if !c.val.deleted {
        for t in &ticks {
            let y = at(*t, 0).1 as f32;
            let s = format_value(*t, &c.val_fmt, vs.step);
            let w = text_w(&s, fs) + 4.0;
            text_in(out, Rect { x: cx as f32 - GAP / 2.0 - w, y: y - lh / 2.0, w, h: lh }, &s, plain, TextAlign::Right);
        }
    }
    if labelled {
        for (i, s) in c.cats.iter().enumerate().filter(|(_, s)| !s.is_empty()) {
            let a = angle(i);
            let (x, y) = polar(cx, cy, r + GAP as f64, a);
            let (x, y) = (x as f32, y as f32);
            let w = side - GAP;
            let txt = clip_text(s, w, fs);
            let (sx, sy) = (a.sin(), a.cos());
            let (rect, align) = if sx > 0.2 {
                (Rect { x, y: y - lh / 2.0, w, h: lh }, TextAlign::Left)
            } else if sx < -0.2 {
                (Rect { x: x - w, y: y - lh / 2.0, w, h: lh }, TextAlign::Right)
            } else {
                let cw = (text_w(&txt, fs) + 4.0).max(1.0);
                (Rect { x: x - cw / 2.0, y: if sy > 0.0 { y - lh } else { y }, w: cw, h: lh }, TextAlign::Center)
            };
            text_in(out, rect, &txt, plain, align);
        }
    }
}

/// The most lines a data label is broken into (by newlines in its separator).
const MAX_LABEL_LINES: usize = 20;

/// The settings of point `i`'s label in series `s`.
fn parts_of(s: &Series, i: usize) -> &LabelParts {
    s.point_labels.get(i).and_then(Option::as_ref).unwrap_or(&s.label_parts)
}

/// Where point `i`'s label of series `s` goes, when the file says.
pub(super) fn label_pos(s: &Series, i: usize) -> Option<LabelPos> {
    parts_of(s, i).pos
}

/// The data label of point `i` of series `s`, when it shows one: the series name, category name,
/// value and percentage it shows, in that order, joined by its separator (", " by default). The
/// value is as the file has it, in the label's or else the series' number format.
pub(super) fn label_of(s: &Series, i: usize) -> Option<String> {
    if s.labels != Some(true) {
        return None;
    }
    let p = parts_of(s, i);
    if !p.shows() {
        return None;
    }
    let v = s.raw.get(i).copied().flatten()?;
    let on = |f: Option<bool>| f == Some(true);
    let mut parts: Vec<String> = Vec::new();
    if on(p.ser_name) {
        parts.push(s.name.clone());
    }
    if on(p.cat_name) {
        parts.push(s.label_cats.get(i).cloned().unwrap_or_default());
    }
    if on(p.val) {
        let fmt = p.fmt.as_deref().or(s.fmt.as_deref()).filter(|f| !f.eq_ignore_ascii_case("General"));
        parts.push(match fmt {
            Some(f) => format_value(v, f, 1.0),
            None => general_value(v),
        });
    }
    if on(p.percent) {
        let share = if s.label_total > 0.0 && s.label_total.is_finite() { v.max(0.0) / s.label_total } else { 0.0 };
        let only = !on(p.ser_name) && !on(p.cat_name) && !on(p.val);
        parts.push(match p.fmt.as_deref().filter(|f| only && !f.eq_ignore_ascii_case("General")) {
            Some(f) => format_value(share, f, 1.0),
            // Whole percent, half away from zero.
            None => format!("{:.0}%", (share * 100.0).round()),
        });
    }
    let sep = p.separator.as_deref().unwrap_or(", ");
    Some(parts.join(sep))
}

/// Value `v` of series `s` in the series' number format (a data table cell's text).
pub(super) fn value_text(s: &Series, v: f64) -> String {
    match s.fmt.as_deref().filter(|f| !f.eq_ignore_ascii_case("General")) {
        Some(f) => format_value(v, f, 1.0),
        None => general_value(v),
    }
}

/// A value in the `General` format: whole numbers without decimals, others with up to six.
fn general_value(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{v:.0}");
    }
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

/// Data labels over the drawn chart. Beside labels sit above their point, or right of it for
/// horizontal bars (`beside_right`).
pub(super) fn draw_data_labels(out: &mut Vec<GraphicItem>, labels: &[DataLabel], fs: f32, beside_right: bool, text_color: Rgb) {
    let lh = fs * LINE;
    for l in labels {
        // A newline in the separator breaks the label into lines, stacked around its point.
        let lines: Vec<&str> = l.text.split('\n').take(MAX_LABEL_LINES).collect();
        let n = lines.len() as f32;
        let w = lines.iter().map(|t| text_w(t, fs)).fold(0.0f32, f32::max) + 4.0;
        let h = lh * n;
        let (x, y, align) = if l.inside {
            (l.x - w / 2.0, l.y - h / 2.0, TextAlign::Center)
        } else if beside_right {
            (l.x + GAP / 2.0, l.y - h / 2.0, TextAlign::Left)
        } else {
            (l.x - w / 2.0, l.y - h, TextAlign::Center)
        };
        let color = if l.inside { Rgb::WHITE } else { text_color };
        for (k, t) in lines.iter().enumerate() {
            let rect = Rect { x, y: y + lh * k as f32, w, h: lh };
            out.push(GraphicItem::Text { rect: rect.arr(), text: t.to_string(), size: fs, color, bold: false, align, font: None, rotation: 0.0 });
        }
    }
}

/// A point at clockwise angle `t` (radians from 12 o'clock) on a circle of radius `r`.
pub(super) fn polar(cx: f64, cy: f64, r: f64, t: f64) -> (f64, f64) {
    (cx + r * t.sin(), cy - r * t.cos())
}

pub(super) fn pt(p: (f64, f64)) -> PathSeg {
    PathSeg::Move(p.0 as f32, p.1 as f32)
}

pub(super) fn line_to(p: (f64, f64)) -> PathSeg {
    PathSeg::Line(p.0 as f32, p.1 as f32)
}

/// Cubic segments along a circle from angle `a` to `b` (the current point is at `a`). Each piece
/// spans at most a quarter turn.
pub(super) fn arc(segs: &mut Vec<PathSeg>, (cx, cy, r): (f64, f64, f64), a: f64, b: f64) {
    ellipse_arc(segs, (cx, cy, r, r), a, b);
}

/// Cubic segments along an axis-aligned ellipse with radii `rx`, `ry` from angle `a` to `b`
/// (clockwise from 12 o'clock on the circle the ellipse squashes; the current point is at `a`).
pub(super) fn ellipse_arc(segs: &mut Vec<PathSeg>, (cx, cy, rx, ry): (f64, f64, f64, f64), a: f64, b: f64) {
    let n = (((b - a).abs() / FRAC_PI_2).ceil() as usize).clamp(1, 16);
    let d = (b - a) / n as f64;
    let k = 4.0 / 3.0 * (d / 4.0).tan();
    let at = |t: f64| (cx + rx * t.sin(), cy - ry * t.cos());
    for j in 0..n {
        let t0 = a + d * j as f64;
        let t1 = t0 + d;
        let p0 = at(t0);
        let p1 = at(t1);
        let c1 = (p0.0 + k * rx * t0.cos(), p0.1 + k * ry * t0.sin());
        let c2 = (p1.0 - k * rx * t1.cos(), p1.1 - k * ry * t1.sin());
        segs.push(PathSeg::Cubic(c1.0 as f32, c1.1 as f32, c2.0 as f32, c2.1 as f32, p1.0 as f32, p1.1 as f32));
    }
}
