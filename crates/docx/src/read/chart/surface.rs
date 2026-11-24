//! Surface charts (ECMA-376 Part 1 §21.2.2.204 `c:surfaceChart`, §21.2.2.203 `c:surface3DChart`).
//!
//! The data is a grid: every series one row (front to back; bottom to top seen from above), every
//! category one column (left to right), the value at a point its height. The value axis' scale
//! is cut at every major unit into bands; band k (from the axis minimum up) is drawn in its
//! `c:bandFmts/c:bandFmt` colour (§21.2.2.14), else accent k. Between grid points the value is
//! interpolated linearly: each grid cell is split into two triangles, and each triangle is cut
//! where the value crosses a band boundary, so a cell may hold several bands.
//!
//! A 2-D surface chart is a contour: the grid seen from straight above, filling the plot, with the
//! category labels along the bottom and the series names along the left (no value axis: the
//! legend lists the bands). As a wireframe (`c:wireframe`, §21.2.2.231) it draws the band
//! boundaries as lines in the upper band's colour, and the grid's outline in each band's colour.
//! A 3-D surface is the grid in the chart's oblique 3-D view ([`Projection`]), each facet filled
//! in its band's colour, back facets first; as a wireframe its grid lines, each piece in its
//! band's colour. A cell with a missing corner is left out.

use super::canvas::{Rect, stroke, text_at_in, text_in, widest};
use super::format::format_value;
use super::parse::truthy;
use super::plot::{Scale, nice_scale_fit};
use super::three_d::Projection;
use super::{Chart, El, GAP, GraphicItem, MAX_TICKS, PathSeg, Rgb, TextAlign, fill_colour, int};

/// Most series (grid rows) drawn: Office's series limit.
const MAX_ROWS: usize = 255;
/// Most categories (grid columns) drawn.
const MAX_COLS: usize = 4000;
/// Most `c:bandFmt` elements read.
const MAX_BAND_FMTS: usize = 64;

/// What a surface chart type element says about its look.
pub(super) struct Surface {
    three_d: bool,
    wireframe: bool,
    /// `c:bandFmt`s: band index, fill colour, line colour.
    band_fmts: Vec<(usize, Option<Rgb>, Option<Rgb>)>,
}

impl Surface {
    pub(super) fn parse(ty: &El, theme: &[Rgb]) -> Surface {
        let wireframe = ty.child("c:wireframe").is_some_and(|w| w.attr("val").is_none_or(truthy));
        let band_fmts = ty
            .child("c:bandFmts")
            .into_iter()
            .flat_map(|b| b.children("c:bandFmt"))
            .take(MAX_BAND_FMTS)
            .filter_map(|b| {
                let idx = usize::try_from(b.child("c:idx")?.attr("val").and_then(int)?).ok()?;
                let sp = b.child("c:spPr");
                let fill = sp.filter(|p| p.child("a:noFill").is_none()).and_then(|p| fill_colour(p, theme));
                let line = sp.and_then(|p| p.child("a:ln")).filter(|l| l.child("a:noFill").is_none()).and_then(|l| fill_colour(l, theme));
                Some((idx, fill, line))
            })
            .collect();
        Surface { three_d: ty.name == "c:surface3DChart", wireframe, band_fmts }
    }
}

/// A grid point: column, row and value.
type Pt = [f64; 3];

/// The chart's data as a grid, clamped to the value scale, and the bands cut from it.
struct Grid {
    rows: usize,
    cols: usize,
    /// Row-major values, `None` where the point is missing.
    vals: Vec<Option<f64>>,
    scale: Scale,
    /// Number of bands the scale holds (at least one).
    bands: usize,
    /// Band of the highest value.
    top: usize,
}

impl Grid {
    fn of(c: &Chart) -> Option<Grid> {
        let series = &c.groups.first()?.series;
        let rows = series.len().min(MAX_ROWS);
        let cols = c.n.min(MAX_COLS);
        let mut vals = Vec::with_capacity(rows.saturating_mul(cols));
        for s in series.iter().take(rows) {
            vals.extend((0..cols).map(|i| s.values.get(i).copied().flatten().filter(|v| v.is_finite())));
        }
        let (dlo, dhi) = vals.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        if dlo > dhi {
            return None;
        }
        let scale = nice_scale_fit(dlo, dhi, true, c.val.min, c.val.max, c.val.major, None);
        if !(scale.step.is_finite() && scale.step > 0.0 && scale.hi > scale.lo) {
            return None;
        }
        let bands = (((scale.hi - scale.lo) / scale.step - 1e-9).ceil().max(1.0) as usize).min(MAX_TICKS);
        let mut g = Grid { rows, cols, vals, scale, bands, top: 0 };
        for v in g.vals.iter_mut().flatten() {
            *v = v.clamp(scale.lo, scale.hi);
        }
        g.top = g.band_of(dhi.clamp(scale.lo, scale.hi));
        Some(g)
    }

    fn at(&self, col: usize, row: usize) -> Option<Pt> {
        let v = (*self.vals.get(row * self.cols + col)?)?;
        Some([col as f64, row as f64, v])
    }

    fn band_of(&self, v: f64) -> usize {
        let k = ((v - self.scale.lo) / self.scale.step + 1e-9).floor();
        if k.is_finite() { (k.max(0.0) as usize).min(self.bands - 1) } else { 0 }
    }

    /// The value where band `k` starts.
    fn edge(&self, k: usize) -> f64 {
        self.scale.lo + k as f64 * self.scale.step
    }

    /// Band `k`'s value range; the lowest and highest bands are open-ended.
    fn range(&self, k: usize) -> (f64, f64) {
        let lo = if k == 0 { f64::NEG_INFINITY } else { self.edge(k) };
        let hi = if k + 1 >= self.bands { f64::INFINITY } else { self.edge(k + 1) };
        (lo, hi)
    }

    /// The two triangles of the cell whose front-left corner is (`col`, `row`), when it has all
    /// four corners: the back one first.
    fn triangles(&self, col: usize, row: usize) -> Option<[[Pt; 3]; 2]> {
        let (a, b) = (self.at(col, row)?, self.at(col + 1, row)?);
        let (c, d) = (self.at(col + 1, row + 1)?, self.at(col, row + 1)?);
        Some([[a, c, d], [a, b, c]])
    }

    fn cells(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..self.rows.saturating_sub(1)).flat_map(move |r| (0..self.cols.saturating_sub(1)).map(move |c| (c, r)))
    }
}

/// The colour of band `k`: its `c:bandFmt`'s fill (line, for a wireframe), else accent `k`.
fn band_colour(c: &Chart, s: &Surface, k: usize) -> Rgb {
    let own = s.band_fmts.iter().find(|b| b.0 == k).and_then(|&(_, fill, line)| if s.wireframe { line.or(fill) } else { fill.or(line) });
    own.unwrap_or_else(|| c.accent(k))
}

/// The legend of a surface chart: one entry per band from the lowest to the one holding the
/// highest value, labelled with its range in the value axis' number format.
pub(super) fn legend_entries(c: &Chart) -> Vec<(String, Rgb)> {
    let (Some(s), Some(g)) = (&c.surface, Grid::of(c)) else { return Vec::new() };
    let step = g.scale.step;
    (0..=g.top)
        .map(|k| {
            let (lo, hi) = (g.edge(k), g.edge(k + 1));
            (format!("{}-{}", format_value(lo, &c.val_fmt, step), format_value(hi, &c.val_fmt, step)), band_colour(c, s, k))
        })
        .collect()
}

/// A surface chart in `area`.
pub(super) fn draw(out: &mut Vec<GraphicItem>, c: &Chart, area: Rect) {
    let (Some(s), Some(g)) = (&c.surface, Grid::of(c)) else { return };
    if s.three_d { surface_3d(out, c, s, &g, area) } else { contour(out, c, s, &g, area) }
}

/// Where triangle `tri` holds values of band `k`: the triangle cut to the band's range (the value
/// is linear over a triangle, so the cut is exact).
fn band_piece(tri: &[Pt; 3], lo: f64, hi: f64) -> Vec<Pt> {
    let above = clip(tri, lo, true);
    clip(&above, hi, false)
}

/// `poly` cut to where its value is at least `t` (`keep_above`) or at most `t`.
fn clip(poly: &[Pt], t: f64, keep_above: bool) -> Vec<Pt> {
    if !t.is_finite() {
        return poly.to_vec();
    }
    let inside = |p: &Pt| if keep_above { p[2] >= t } else { p[2] <= t };
    let mut out = Vec::with_capacity(poly.len() + 2);
    let prevs = poly.iter().cycle().skip(poly.len().saturating_sub(1));
    for (cur, prev) in poly.iter().zip(prevs) {
        match (inside(prev), inside(cur)) {
            (true, true) => out.push(*cur),
            (false, true) => {
                out.push(cross(prev, cur, t));
                out.push(*cur);
            }
            (true, false) => out.push(cross(prev, cur, t)),
            (false, false) => {}
        }
    }
    out
}

/// Where the value crosses `t` between `a` and `b`.
fn cross(a: &Pt, b: &Pt, t: f64) -> Pt {
    let d = b[2] - a[2];
    let f = if d == 0.0 { 0.0 } else { ((t - a[2]) / d).clamp(0.0, 1.0) };
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, t]
}

/// The piece of segment `a`-`b` whose value lies in `lo..=hi`.
fn segment_piece(a: &Pt, b: &Pt, lo: f64, hi: f64) -> Option<(Pt, Pt)> {
    let v = |f: f64| a[2] + (b[2] - a[2]) * f;
    let d = b[2] - a[2];
    let (mut f0, mut f1) = (0.0f64, 1.0f64);
    for (t, above) in [(lo, true), (hi, false)] {
        if !t.is_finite() {
            continue;
        }
        if d == 0.0 {
            if (above && a[2] < t) || (!above && a[2] > t) {
                return None;
            }
            continue;
        }
        let f = (t - a[2]) / d;
        // Rising towards `b` with a lower bound, or falling with an upper one: keep beyond `f`.
        if (d > 0.0) == above { f0 = f0.max(f) } else { f1 = f1.min(f) }
    }
    if f1 - f0 <= 1e-9 {
        return None;
    }
    let at = |f: f64| [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, v(f)];
    Some((at(f0), at(f1)))
}

/// Adds `poly` (at least three points) to `segs` as a closed sub-path, through `to`.
fn push_poly(segs: &mut Vec<PathSeg>, poly: &[Pt], to: &impl Fn(&Pt) -> (f32, f32)) {
    if poly.len() < 3 {
        return;
    }
    for (i, p) in poly.iter().enumerate() {
        let (x, y) = to(p);
        segs.push(if i == 0 { PathSeg::Move(x, y) } else { PathSeg::Line(x, y) });
    }
    segs.push(PathSeg::Close);
}

fn push_line(segs: &mut Vec<PathSeg>, a: &Pt, b: &Pt, to: &impl Fn(&Pt) -> (f32, f32)) {
    let ((x0, y0), (x1, y1)) = (to(a), to(b));
    segs.push(PathSeg::Move(x0, y0));
    segs.push(PathSeg::Line(x1, y1));
}

/// Bands from that of the lowest to that of the highest of `pts`.
fn bands_of(g: &Grid, pts: &[Pt]) -> std::ops::RangeInclusive<usize> {
    let lo = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let hi = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
    g.band_of(lo)..=g.band_of(hi)
}

/// The labels of every `every`-th of `names`, so `room` points between neighbours fit them.
fn skip(n: usize, need: f32, room: f32) -> usize {
    if room <= 0.0 || !need.is_finite() { n.max(1) } else { ((need / room).ceil().max(1.0) as usize).min(n.max(1)) }
}

/// The category labels and series names, cut to the grid.
fn names(c: &Chart, g: &Grid) -> (Vec<String>, Vec<String>) {
    let cats = c.cats.iter().take(g.cols).cloned().collect();
    let sers = c
        .groups
        .first()
        .map(|grp| {
            grp.series
                .iter()
                .take(g.rows)
                .enumerate()
                .map(|(j, s)| if s.name.is_empty() { format!("Series {}", j + 1) } else { s.name.clone() })
                .collect()
        })
        .unwrap_or_default();
    (cats, sers)
}

/// A 2-D surface chart: a contour seen from above.
fn contour(out: &mut Vec<GraphicItem>, c: &Chart, s: &Surface, g: &Grid, area: Rect) {
    let (cats, sers) = names(c, g);
    let (cat_look, ser_look) = (c.look(c.cat.text), c.look(c.val.text));
    let show_cats = !c.cat.deleted;
    let left = if sers.is_empty() { 0.0 } else { (widest(&sers, ser_look.size) + 2.0 * GAP).min(area.w / 3.0) };
    let bottom = if show_cats { cat_look.lh() + GAP } else { 0.0 };
    let half = widest(&cats, cat_look.size) / 2.0;
    let plot = Rect {
        x: area.x + left,
        y: area.y + ser_look.lh() / 2.0,
        w: (area.w - left - half.min(area.w / 4.0)).max(1.0),
        h: (area.h - bottom - ser_look.lh() / 2.0).max(1.0),
    };
    let (cols, rows) = (g.cols.saturating_sub(1).max(1) as f64, g.rows.saturating_sub(1).max(1) as f64);
    let to = |p: &Pt| (plot.x + (p[0] / cols) as f32 * plot.w, plot.bottom() - (p[1] / rows) as f32 * plot.h);
    if s.wireframe {
        wire_contour(out, c, s, g, &to);
    } else {
        let mut by_band: Vec<Vec<PathSeg>> = vec![Vec::new(); g.bands];
        for (col, row) in g.cells() {
            for tri in g.triangles(col, row).into_iter().flatten() {
                for k in bands_of(g, &tri) {
                    let (lo, hi) = g.range(k);
                    if let Some(segs) = by_band.get_mut(k) {
                        push_poly(segs, &band_piece(&tri, lo, hi), &to);
                    }
                }
            }
        }
        for (k, segs) in by_band.into_iter().enumerate() {
            if !segs.is_empty() {
                // A hairline in the fill colour closes the seams between neighbouring pieces.
                let col = band_colour(c, s, k);
                out.push(GraphicItem::Path { segs, fill: Some(col), stroke: Some(col), stroke_width: 0.25 });
            }
        }
    }
    if show_cats && g.cols > 0 {
        let step = plot.w / cols as f32;
        let every = skip(g.cols, widest(&cats, cat_look.size) + GAP, step);
        for (i, name) in cats.iter().enumerate().step_by(every) {
            let x = if g.cols == 1 { plot.x } else { plot.x + i as f32 * step };
            text_at_in(out, x, plot.bottom() + GAP / 2.0, name, cat_look);
        }
    }
    if !sers.is_empty() {
        let step = plot.h / rows as f32;
        let every = skip(g.rows, ser_look.lh(), step);
        for (j, name) in sers.iter().enumerate().step_by(every) {
            let y = plot.bottom() - j as f32 * step;
            text_in(
                out,
                Rect { x: area.x, y: y - ser_look.lh() / 2.0, w: (left - GAP).max(1.0), h: ser_look.lh() },
                name,
                ser_look,
                TextAlign::Right,
            );
        }
    }
}

/// A wireframe contour: each band boundary in the colour of the band above it, and the grid's
/// outline in the colour of the band each piece of it is in.
fn wire_contour(out: &mut Vec<GraphicItem>, c: &Chart, s: &Surface, g: &Grid, to: &impl Fn(&Pt) -> (f32, f32)) {
    let mut by_band: Vec<Vec<PathSeg>> = vec![Vec::new(); g.bands];
    for (col, row) in g.cells() {
        for tri in g.triangles(col, row).into_iter().flatten() {
            let r = bands_of(g, &tri);
            for k in (*r.start() + 1)..=*r.end() {
                let t = g.edge(k);
                let pts: Vec<Pt> = [(0, 1), (1, 2), (2, 0)]
                    .iter()
                    .filter_map(|&(i, j)| {
                        let (a, b) = (tri.get(i)?, tri.get(j)?);
                        ((a[2] >= t) != (b[2] >= t)).then(|| cross(a, b, t))
                    })
                    .collect();
                if let (Some(a), Some(b), Some(segs)) = (pts.first(), pts.get(1), by_band.get_mut(k)) {
                    push_line(segs, a, b, to);
                }
            }
        }
    }
    // The outline: the front and back rows, the left and right columns.
    let (last_col, last_row) = (g.cols.saturating_sub(1), g.rows.saturating_sub(1));
    let mut edges = Vec::new();
    for col in 0..last_col {
        edges.push(((col, 0), (col + 1, 0)));
        edges.push(((col, last_row), (col + 1, last_row)));
    }
    for row in 0..last_row {
        edges.push(((0, row), (0, row + 1)));
        edges.push(((last_col, row), (last_col, row + 1)));
    }
    mesh_pieces(g, edges.into_iter(), &mut by_band, to);
    for (k, segs) in by_band.into_iter().enumerate() {
        stroke(out, segs, band_colour(c, s, k), 1.0);
    }
}

/// Adds each grid edge, cut into pieces by band, to its band's lines.
fn mesh_pieces(
    g: &Grid,
    edges: impl Iterator<Item = ((usize, usize), (usize, usize))>,
    by_band: &mut [Vec<PathSeg>],
    to: &impl Fn(&Pt) -> (f32, f32),
) {
    for ((c0, r0), (c1, r1)) in edges {
        let (Some(a), Some(b)) = (g.at(c0, r0), g.at(c1, r1)) else { continue };
        for k in bands_of(g, &[a, b]) {
            let (lo, hi) = g.range(k);
            if let (Some((p, q)), Some(segs)) = (segment_piece(&a, &b, lo, hi), by_band.get_mut(k)) {
                push_line(segs, &p, &q, to);
            }
        }
    }
}

/// A 3-D surface chart: the grid in the chart's 3-D view, its facets filled back to front (or,
/// as a wireframe, its grid lines), with value labels up the left of the front plane, category
/// labels along the front edge and series names along the side edge.
fn surface_3d(out: &mut Vec<GraphicItem>, c: &Chart, s: &Surface, g: &Grid, area: Rect) {
    let (cats, sers) = names(c, g);
    let (cat_look, val_look) = (c.look(c.cat.text), c.look(c.val.text));
    let ticks: Vec<(f64, String)> =
        if c.val.deleted { Vec::new() } else { g.scale.ticks().into_iter().map(|t| (t, format_value(t, &c.val_fmt, g.scale.step))).collect() };
    let labels: Vec<String> = ticks.iter().map(|t| t.1.clone()).collect();
    let left = if labels.is_empty() { 0.0 } else { (widest(&labels, val_look.size) + GAP).min(area.w / 4.0) };
    let right = (widest(&sers, cat_look.size) + GAP).min(area.w / 4.0);
    let half = val_look.lh() / 2.0;
    let plot = Rect { x: area.x + left, y: area.y + half, w: (area.w - left - right).max(1.0), h: (area.h - half - cat_look.lh() - GAP).max(1.0) };
    let Some(p) = Projection::of(c, plot) else { return };
    let front = p.front(plot);
    let (cols, rows) = (g.cols.saturating_sub(1).max(1) as f64, g.rows.saturating_sub(1).max(1) as f64);
    let span = g.scale.hi - g.scale.lo;
    let y_of = |v: f64| front.bottom() - (((v - g.scale.lo) / span).clamp(0.0, 1.0) as f32) * front.h;
    let to = |pt: &Pt| {
        let (dx, dy) = p.along((pt[1] / rows) as f32);
        (front.x + (pt[0] / cols) as f32 * front.w + dx, y_of(pt[2]) + dy)
    };
    let back = p.along(1.0);
    if c.val.grid {
        let sx = if back.0 >= 0.0 { front.x } else { front.right() };
        for (t, _) in &ticks {
            let y = y_of(*t);
            let segs = vec![
                PathSeg::Move(sx, y),
                PathSeg::Line(sx + back.0, y + back.1),
                PathSeg::Move(front.x + back.0, y + back.1),
                PathSeg::Line(front.right() + back.0, y + back.1),
            ];
            stroke(out, segs, c.auto.grid, 0.75);
        }
    }
    if s.wireframe {
        let mut by_band: Vec<Vec<PathSeg>> = vec![Vec::new(); g.bands];
        let across = (0..g.rows).flat_map(|r| (0..g.cols.saturating_sub(1)).map(move |c| ((c, r), (c + 1, r))));
        let deep = (0..g.rows.saturating_sub(1)).flat_map(|r| (0..g.cols).map(move |c| ((c, r), (c, r + 1))));
        mesh_pieces(g, across.chain(deep), &mut by_band, &to);
        for (k, segs) in by_band.into_iter().enumerate() {
            stroke(out, segs, band_colour(c, s, k), 1.0);
        }
    } else {
        // Back rows first; along a row, what lies the way the depth axis leans is nearer.
        let mut cells: Vec<(usize, usize)> = g.cells().collect();
        let lean_left = back.0 < 0.0;
        cells.sort_by(|a, b| b.1.cmp(&a.1).then(if lean_left { b.0.cmp(&a.0) } else { a.0.cmp(&b.0) }));
        for (col, row) in cells {
            for tri in g.triangles(col, row).into_iter().flatten() {
                for k in bands_of(g, &tri) {
                    let (lo, hi) = g.range(k);
                    let mut segs = Vec::new();
                    push_poly(&mut segs, &band_piece(&tri, lo, hi), &to);
                    if !segs.is_empty() {
                        let col = band_colour(c, s, k);
                        out.push(GraphicItem::Path { segs, fill: Some(col), stroke: Some(col), stroke_width: 0.25 });
                    }
                }
            }
        }
    }
    for (t, s) in &ticks {
        let y = y_of(*t);
        text_in(out, Rect { x: area.x, y: y - val_look.lh() / 2.0, w: (left - GAP).max(1.0), h: val_look.lh() }, s, val_look, TextAlign::Right);
    }
    if !c.cat.deleted && g.cols > 0 {
        let step = front.w / cols as f32;
        let every = skip(g.cols, widest(&cats, cat_look.size) + GAP, step);
        for (i, name) in cats.iter().enumerate().step_by(every) {
            text_at_in(out, front.x + i as f32 * step, front.bottom() + GAP / 2.0, name, cat_look);
        }
    }
    if !sers.is_empty() {
        let (ex, ey) = if back.0 >= 0.0 { (front.right(), front.bottom()) } else { (front.x, front.bottom()) };
        let every = skip(g.rows, cat_look.lh(), back.1.abs() / rows as f32);
        for (j, name) in sers.iter().enumerate().step_by(every) {
            let (dx, dy) = p.along((j as f64 / rows) as f32);
            let (x, y) = (ex + dx, ey + dy - cat_look.lh() / 2.0);
            let w = right.max(1.0);
            let rect =
                if back.0 >= 0.0 { Rect { x: x + GAP / 2.0, y, w, h: cat_look.lh() } } else { Rect { x: x - GAP / 2.0 - w, y, w, h: cat_look.lh() } };
            let align = if back.0 >= 0.0 { TextAlign::Left } else { TextAlign::Right };
            text_in(out, rect, name, cat_look, align);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::chart_items;
    use super::*;

    const NS: &str =
        r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

    /// A surface chart of `kind` whose rows are `rows` (`None`: a missing point).
    fn chart(kind: &str, head: &str, rows: &[&[Option<f64>]]) -> Vec<GraphicItem> {
        let sers: String = rows
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let pts: String = r.iter().enumerate().filter_map(|(i, v)| v.map(|v| format!(r#"<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>"#))).collect();
                format!(r#"<c:ser><c:idx val="{k}"/><c:val><c:numLit><c:ptCount val="{}"/>{pts}</c:numLit></c:val></c:ser>"#, r.len())
            })
            .collect();
        let x = format!(
            r#"<c:chartSpace {NS}><c:chart><c:view3D><c:rotX val="15"/><c:rotY val="20"/></c:view3D><c:plotArea><{kind}>{head}{sers}</{kind}><c:valAx><c:scaling><c:max val="30"/><c:min val="0"/></c:scaling><c:majorUnit val="10"/></c:valAx></c:plotArea><c:legend/></c:chart></c:chartSpace>"#
        );
        chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &wordcraft_doc::THEME_COLORS, 400.0, 300.0)
    }

    fn accent(k: usize) -> Rgb {
        wordcraft_doc::THEME_COLORS[4 + k]
    }

    #[test]
    fn a_3d_wireframe_draws_band_coloured_lines_only() {
        let rows: [&[Option<f64>]; 3] =
            [&[Some(0.0), Some(5.0), Some(12.0)], &[Some(8.0), Some(15.0), Some(22.0)], &[Some(14.0), Some(25.0), Some(29.0)]];
        let items = chart("c:surface3DChart", "<c:wireframe/>", &rows);
        let mut lines = Vec::new();
        for it in &items {
            if let GraphicItem::Path { fill, stroke: Some(c), .. } = it {
                assert!(!(0..6).any(|k| *fill == Some(accent(k))), "no filled facets in a wireframe");
                lines.push(*c);
            }
        }
        assert!((0..3).all(|k| lines.contains(&accent(k))), "each band's lines in its accent: {lines:?}");
    }

    /// Leftmost point of the filled pieces.
    fn fill_left(items: &[GraphicItem]) -> f32 {
        let mut left = f32::INFINITY;
        for it in items {
            if let GraphicItem::Path { segs, fill: Some(_), .. } = it {
                for s in segs {
                    if let PathSeg::Move(x, _) | PathSeg::Line(x, _) = s {
                        left = left.min(*x);
                    }
                }
            }
        }
        left
    }

    #[test]
    fn a_cell_with_a_missing_corner_is_left_unfilled() {
        let full: [&[Option<f64>]; 2] = [&[Some(1.0), Some(5.0), Some(12.0)], &[Some(8.0), Some(15.0), Some(22.0)]];
        let gap: [&[Option<f64>]; 2] = [&[None, Some(5.0), Some(12.0)], &[Some(8.0), Some(15.0), Some(22.0)]];
        let (a, b) = (fill_left(&chart("c:surfaceChart", "", &full)), fill_left(&chart("c:surfaceChart", "", &gap)));
        assert!(a.is_finite() && b.is_finite(), "both draw cells: {a} {b}");
        assert!(b > a + 10.0, "the first column's cell is not filled: {a} -> {b}");
    }

    #[test]
    fn a_segment_is_cut_to_a_band() {
        let (a, b) = ([0.0, 0.0, 0.0], [1.0, 0.0, 20.0]);
        let (p, q) = segment_piece(&a, &b, 5.0, 10.0).unwrap_or_default();
        assert!(p[0] < q[0] && p[2] >= 5.0 - 1e-9 && q[2] <= 10.0 + 1e-9, "{p:?} {q:?}");
        assert!(segment_piece(&a, &b, 30.0, 40.0).is_none(), "outside the segment's values");
    }
}
