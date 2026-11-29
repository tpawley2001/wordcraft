//! Bubble charts (`c:bubbleChart`, ECMA-376 Part 1 §21.2.2.20): a circle per point at its x and y
//! on two value axes, sized by its `c:bubbleSize` as Word sizes bubbles, and kept inside the plot
//! area as Word keeps them.

use super::canvas::{Rect, fill, stroke};
use super::model::{DataLabel, Group, Series};
use super::plot::Frame;
use super::polar::label_of;
use super::{Chart, GraphicItem, PAD, PathSeg, Rgb, ShapeKind};

/// How far inside the chart's edge Word measures a bubble chart's size from, points.
const BUBBLE_INSET: f32 = 5.0;
/// How many plot areas a chart's bubbles may cover, all told.
pub(super) const BUBBLE_COVER: f32 = 256.0;
/// How many corners a chart's cut bubbles may have, all told.
const MAX_CUT_CORNERS: usize = 200_000;
/// Width of a bubble's outline, points: Word draws it this thin whatever the line's `w` (measured
/// in its PDF export with 1.5 and 3 pt lines).
const BUBBLE_OUTLINE: f32 = 0.25;

/// A bubble to draw: point `i` of series `j` of chart type `g`, centred on (`x`, `y`) in axis
/// units, of size `v` and `d` points across.
pub(super) struct Bubble {
    g: usize,
    j: usize,
    i: usize,
    pub(super) x: f64,
    pub(super) y: f64,
    v: f64,
    d: f32,
}

impl Bubble {
    /// The bubble's radius, points.
    pub(super) fn radius(&self) -> f64 {
        f64::from(self.d) / 2.0
    }
}

/// The bubbles of `c` in drawing order, sized as Word sizes bubbles (measured in Word for
/// Microsoft 365). The largest size of the chart gets a diameter of `L * 3s / (3s + 1000)`, where
/// `L` is the short side of the room the title and legend leave (the chart less 5 pt a side when
/// it has neither, `area` being [`PAD`] inside its edge) and `s` is the `c:bubbleScale`. Other
/// bubbles scale from the largest by area, or by width with `c:sizeRepresents="w"`. A size of 0
/// isn't drawn, nor a negative one unless `c:showNegBubbles` is on (then at its magnitude). Points
/// without a size, an x or a y are skipped, and don't count towards the largest (Word, measured
/// with a size-64 point missing its x or its y). A series with no `c:bubbleSize` at all sizes every
/// point 1 (not checked against Word).
pub(super) fn bubble_list(c: &Chart, area: Rect) -> Vec<Bubble> {
    let Some(opts) = c.bubble else { return Vec::new() };
    let size = |s: &Series, i: usize| if s.sizes.is_empty() { Some(1.0) } else { s.sizes.get(i).copied().flatten() };
    let shown = |v: f64| v > 0.0 || (opts.negative && v < 0.0);
    let mut out = Vec::new();
    for (g, grp) in c.groups.iter().enumerate() {
        for (j, s) in grp.series.iter().enumerate() {
            for (i, (x, y)) in s.xs.iter().zip(&s.values).enumerate() {
                if let (Some(x), Some(y), Some(v)) = (*x, *y, size(s, i))
                    && x.is_finite()
                    && y.is_finite()
                    && v.is_finite()
                    && shown(v)
                {
                    out.push(Bubble { g, j, i, x, y, v, d: 0.0 });
                }
            }
        }
    }
    let largest = out.iter().map(|b| b.v.abs()).fold(0.0, f64::max);
    let side = f64::from((area.w.min(area.h) + 2.0 * (PAD - BUBBLE_INSET)).max(0.0));
    let d_max = side * 3.0 * opts.scale / (3.0 * opts.scale + 1000.0);
    if !(largest > 0.0 && largest.is_finite() && d_max > 0.0 && d_max.is_finite()) {
        return Vec::new();
    }
    for b in &mut out {
        let share = b.v.abs() / largest;
        b.d = (d_max * if opts.by_width { share } else { share.sqrt() }) as f32;
    }
    out.retain(|b| b.d.is_finite() && b.d > 0.0);
    out
}

/// The bubbles of chart type `grp`: a circle per bubble of [`bubble_list`], centred on its x and
/// y.
///
/// Word keeps bubbles inside the plot area: automatic axes leave room for them (see
/// [`super::plot::fit_scale`]), a bubble crossing an end the file fixes is cut at the plot's edge,
/// and a point outside a fixed range isn't drawn (all measured in Word's PDF export). A cut bubble
/// is a path, not an ellipse. Drawing stops once the bubbles cover [`BUBBLE_COVER`] plot areas,
/// which bounds the overdraw of a hostile file (100,000 points, each up to half the chart's short
/// side), and bubbles stop being cut after [`MAX_CUT_CORNERS`].
///
/// A bubble is outlined when its point or series has a visible line. A negative bubble is drawn
/// inverted, as Office always does (MS-OI29500 §21.2.2.86, whatever `c:invertIfNegative` says):
/// white, outlined in its line colour or else black.
pub(super) fn draw(out: &mut Vec<GraphicItem>, c: &Chart, grp: &Group, g: &Frame, bubbles: &[Bubble], labels: &mut Vec<DataLabel>) {
    let Some(xs) = g.xs() else { return };
    let vs = g.vs();
    let plot = g.plot;
    let budget = f64::from(BUBBLE_COVER) * f64::from(plot.w) * f64::from(plot.h);
    let (mut covered, mut corners) = (0.0, 0);
    let mine = bubbles.iter().filter(|b| c.groups.get(b.g).is_some_and(|x| std::ptr::eq(x, grp)));
    for b in mine {
        if b.x < xs.lo || b.x > xs.hi || b.y < vs.lo || b.y > vs.hi || !g.plottable(b.y) {
            continue;
        }
        covered += std::f64::consts::FRAC_PI_4 * f64::from(b.d) * f64::from(b.d);
        if covered > budget {
            break;
        }
        let Some(s) = grp.series.get(b.j) else { continue };
        let (cx, cy, d) = (g.scat_x(b.x), g.val(b.y), b.d);
        let line = s.outlines.get(b.i).copied().flatten();
        let (fill_col, outline) = if b.v < 0.0 { (Rgb::WHITE, Some(line.unwrap_or(Rgb::BLACK))) } else { (c.point_colour(grp, b.j, b.i), line) };
        let r = d / 2.0;
        if cx - r >= plot.x && cy - r >= plot.y && cx + r <= plot.right() && cy + r <= plot.bottom() {
            let stroke_width = if outline.is_some() { BUBBLE_OUTLINE } else { 0.0 };
            out.push(GraphicItem::Shape {
                rect: [cx - r, cy - r, d, d],
                kind: ShapeKind::Ellipse,
                fill: Some(fill_col),
                stroke: outline,
                stroke_width,
            });
        } else {
            let ring = circle(cx, cy, r);
            corners += ring.len();
            if corners > MAX_CUT_CORNERS {
                continue;
            }
            let cut = clip_polygon(&ring, plot);
            if cut.len() < 3 {
                continue;
            }
            fill_poly(out, &cut, fill_col);
            if let Some(col) = outline {
                stroke(out, clip_ring(&ring, plot), col, BUBBLE_OUTLINE);
            }
        }
        if let Some(text) = label_of(s, b.i) {
            labels.push(DataLabel { x: cx, y: (cy - r).max(plot.y), text, inside: false });
        }
    }
}

/// A circle as a closed polygon, with enough corners that it strays under 0.1 pt from the circle.
fn circle(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    let n = ((r.max(0.0).sqrt() * 8.0).ceil() as usize).clamp(8, 256);
    (0..n)
        .map(|k| {
            let t = k as f32 / n as f32 * std::f32::consts::TAU;
            (cx + r * t.cos(), cy + r * t.sin())
        })
        .collect()
}

/// The part of the convex polygon `poly` inside `rect`, cut against each edge of `rect` in turn.
fn clip_polygon(poly: &[(f32, f32)], rect: Rect) -> Vec<(f32, f32)> {
    // How far a point is inside each edge (negative: outside).
    let edges: [fn((f32, f32), Rect) -> f32; 4] = [|p, r| p.0 - r.x, |p, r| r.right() - p.0, |p, r| p.1 - r.y, |p, r| r.bottom() - p.1];
    let mut pts = poly.to_vec();
    for inside in edges {
        let Some(&last) = pts.last() else { break };
        let mut next = Vec::with_capacity(pts.len() + 4);
        let mut prev = last;
        for &p in &pts {
            let (a, b) = (inside(prev, rect), inside(p, rect));
            if (a >= 0.0) != (b >= 0.0) {
                let t = a / (a - b);
                next.push((prev.0 + t * (p.0 - prev.0), prev.1 + t * (p.1 - prev.1)));
            }
            if b >= 0.0 {
                next.push(p);
            }
            prev = p;
        }
        pts = next;
    }
    pts
}

/// The parts of the closed polygon `ring`'s outline inside `rect`, as open paths.
fn clip_ring(ring: &[(f32, f32)], rect: Rect) -> Vec<PathSeg> {
    let mut segs = Vec::new();
    let mut pen: Option<(f32, f32)> = None;
    for (k, &p) in ring.iter().enumerate() {
        let q = ring.get(k + 1).or(ring.first()).copied().unwrap_or(p);
        let Some((a, b)) = clip_segment(p, q, rect) else {
            pen = None;
            continue;
        };
        if pen != Some(a) {
            segs.push(PathSeg::Move(a.0, a.1));
        }
        segs.push(PathSeg::Line(b.0, b.1));
        pen = Some(b);
    }
    segs
}

/// The part of the segment `p`..`q` inside `rect`, if any (parametric clipping against the four
/// edges).
fn clip_segment(p: (f32, f32), q: (f32, f32), rect: Rect) -> Option<((f32, f32), (f32, f32))> {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (den, num) in [(-dx, p.0 - rect.x), (dx, rect.right() - p.0), (-dy, p.1 - rect.y), (dy, rect.bottom() - p.1)] {
        if den == 0.0 {
            if num < 0.0 {
                return None;
            }
            continue;
        }
        let t = num / den;
        if den < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
    }
    (t0 <= t1).then_some(((p.0 + t0 * dx, p.1 + t0 * dy), (p.0 + t1 * dx, p.1 + t1 * dy)))
}

/// A filled polygon.
fn fill_poly(out: &mut Vec<GraphicItem>, pts: &[(f32, f32)], color: Rgb) {
    let mut segs: Vec<PathSeg> = pts.iter().enumerate().map(|(k, &(x, y))| if k == 0 { PathSeg::Move(x, y) } else { PathSeg::Line(x, y) }).collect();
    segs.push(PathSeg::Close);
    fill(out, segs, color);
}
