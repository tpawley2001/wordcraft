//! Trendlines (`c:trendline`, ECMA-376 Part 1 §21.2.2.209): a curve fitted to a series' points by
//! least squares (linear, exponential, logarithmic, power, polynomial) or its moving average,
//! drawn over the series in its own line style, from the first point less `c:backward` to the last
//! plus `c:forward`, clipped to the plot area. A fitted trendline's label shows its equation and
//! R² (`c:dispEq`, `c:dispRSqr`) in Word's number format, or the file's own label text.

use super::canvas::{Rect, stroke, text_w};
use super::model::{Group, Kind, Series};
use super::parse::truthy;
use super::plot::Frame;
use super::{Chart, El, GAP, GraphicItem, LINE, PathSeg, Rgb, TextAlign, fill_colour, int, measure};

/// Most trendlines read from one series.
const MAX_TRENDLINES: usize = 4;
/// Highest polynomial order (§21.2.2.155).
const MAX_ORDER: usize = 6;
/// Longest moving-average period.
const MAX_PERIOD: usize = 255;
/// Vertices of a curved trendline.
const CURVE_STEPS: usize = 100;
/// Furthest a trendline is extended forward or backward, in x units.
const MAX_REACH: f64 = 1e9;
/// Size of a trendline label's text when neither it nor the chart sets one (Word's 10 pt).
pub(super) const LABEL_SIZE: f32 = 10.0;
/// An exponent's size as a share of the label's.
const SUP: f32 = 2.0 / 3.0;
/// A line's baseline below its top, as a share of the size (so an exponent's baseline is raised
/// by a third of the label size).
const ASCENT: f32 = 0.8;
/// Most lines of a label's own text, and longest line kept.
const MAX_LABEL_LINES: usize = 20;
const MAX_LABEL_CHARS: usize = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrendKind {
    Linear,
    Exp,
    Log,
    Power,
    Poly,
    MovingAvg,
}

/// One `c:trendline` of a series.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Trendline {
    pub(super) kind: TrendKind,
    /// Polynomial order, 2..=6.
    pub(super) order: usize,
    /// Moving-average period, 2..=255.
    pub(super) period: usize,
    pub(super) forward: f64,
    pub(super) backward: f64,
    /// Fixed y intercept of a linear trendline.
    pub(super) intercept: Option<f64>,
    /// Line colour and width from `c:spPr/a:ln`, when given (else the series').
    pub(super) stroke: (Option<Rgb>, Option<f32>),
    /// `a:ln/a:noFill`: the trendline isn't drawn.
    pub(super) hidden: bool,
    /// `c:name`: its legend entry's text.
    pub(super) name: Option<String>,
    /// `c:dispEq`: the label shows the equation (on unless the file turns it off, as Word reads it).
    pub(super) show_eq: bool,
    /// `c:dispRSqr`: the label shows R².
    pub(super) show_r2: bool,
    /// `c:trendlineLbl`.
    pub(super) label: TrendLabel,
}

/// How a trendline's label (`c:trendlineLbl`, §21.2.2.212) is drawn, as far as the file says.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct TrendLabel {
    /// Text size from `c:txPr`, points.
    pub(super) size: Option<f32>,
    pub(super) color: Option<Rgb>,
    /// `c:layout/c:manualLayout` x and y: an offset from the default place as fractions of the
    /// chart's size, or (edge mode) the label's top-left corner.
    pub(super) at: Option<LabelAt>,
    /// `c:tx`: the file's own text, a line per paragraph, drawn instead of the equation and R².
    pub(super) text: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LabelAt {
    pub(super) x: f32,
    pub(super) y: f32,
    /// `c:xMode`/`c:yMode` = `edge`.
    pub(super) edge: (bool, bool),
}

/// The trendlines of a `c:ser` (at most [`MAX_TRENDLINES`]); unknown types are skipped.
pub(super) fn parse(ser: &El, theme: &[Rgb]) -> Vec<Trendline> {
    ser.children("c:trendline").filter_map(|t| parse_one(t, theme)).take(MAX_TRENDLINES).collect()
}

fn parse_one(t: &El, theme: &[Rgb]) -> Option<Trendline> {
    let val = |name: &str| t.child(name).and_then(|e| e.attr("val")).map(str::trim);
    let kind = match val("c:trendlineType").unwrap_or("linear") {
        "linear" => TrendKind::Linear,
        "exp" => TrendKind::Exp,
        "log" => TrendKind::Log,
        "power" => TrendKind::Power,
        "poly" => TrendKind::Poly,
        "movingAvg" => TrendKind::MovingAvg,
        _ => return None,
    };
    let whole = |name: &str, lo: usize, hi: usize, default: usize| {
        val(name).and_then(int).map_or(default, |v| usize::try_from(v.max(0)).unwrap_or(hi).clamp(lo, hi))
    };
    let real = |name: &str| val(name).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    let reach = |name: &str| real(name).map_or(0.0, |v| v.clamp(0.0, MAX_REACH));
    let ln = t.child("c:spPr").and_then(|p| p.child("a:ln"));
    let color = ln.and_then(|l| fill_colour(l, theme));
    let width = ln.and_then(|l| l.attr("w")).and_then(|v| measure(v, 12_700.0)).map(|w| w.clamp(0.0, 20.0));
    Some(Trendline {
        kind,
        order: whole("c:order", 2, MAX_ORDER, 2),
        period: whole("c:period", 2, MAX_PERIOD, 2),
        forward: reach("c:forward"),
        backward: reach("c:backward"),
        intercept: real("c:intercept"),
        stroke: (color, width),
        hidden: ln.is_some_and(|l| l.child("a:noFill").is_some()),
        name: t.child("c:name").map(|n| n.text().trim().chars().take(MAX_LABEL_CHARS).collect::<String>()).filter(|n| !n.is_empty()),
        show_eq: t.child("c:dispEq").is_none_or(|e| e.attr("val").is_none_or(truthy)),
        show_r2: t.child("c:dispRSqr").is_none_or(|e| e.attr("val").is_none_or(truthy)),
        label: t.child("c:trendlineLbl").map(|l| parse_label(l, theme)).unwrap_or_default(),
    })
}

fn parse_label(l: &El, theme: &[Rgb]) -> TrendLabel {
    let rpr = l.child("c:txPr").and_then(|t| t.find("a:defRPr"));
    let at = l.child("c:layout").and_then(|y| y.child("c:manualLayout")).and_then(|m| {
        let edge = |mode: &str| m.child(mode).and_then(|e| e.attr("val")) == Some("edge");
        let frac = |name: &str| m.child(name).and_then(|e| e.attr("val")).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite());
        let (x, y) = (frac("c:x"), frac("c:y"));
        (x.is_some() || y.is_some()).then(|| LabelAt {
            x: x.unwrap_or(0.0).clamp(-1.0, 1.0),
            y: y.unwrap_or(0.0).clamp(-1.0, 1.0),
            edge: (edge("c:xMode"), edge("c:yMode")),
        })
    });
    let text = l.child("c:tx").and_then(|t| t.child("c:rich")).map(|rich| {
        rich.children("a:p")
            .take(MAX_LABEL_LINES)
            .map(|p| {
                let mut s = String::new();
                runs_into(p, &mut s);
                s.chars().take(MAX_LABEL_CHARS).collect()
            })
            .collect()
    });
    TrendLabel {
        size: rpr.and_then(|r| r.attr("sz")).and_then(int).map(|v| (v as f32 / 100.0).clamp(1.0, 400.0)),
        color: rpr.and_then(|r| fill_colour(r, theme)),
        at,
        text,
    }
}

/// The `a:t` texts under `e`, in order (an `a:br` as a space).
fn runs_into(e: &El, s: &mut String) {
    for c in e.els() {
        match c.name.as_str() {
            "a:t" => s.push_str(&c.text()),
            "a:br" => s.push(' '),
            _ => runs_into(c, s),
        }
    }
}

/// A fitted trendline.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Fit {
    /// y = m x + b
    Linear {
        m: f64,
        b: f64,
    },
    /// y = a e^(b x)
    Exp {
        a: f64,
        b: f64,
    },
    /// y = a ln x + b
    Log {
        a: f64,
        b: f64,
    },
    /// y = a x^b
    Power {
        a: f64,
        b: f64,
    },
    Poly(Poly),
    /// The vertices of a moving average.
    Moving(Vec<(f64, f64)>),
}

/// A polynomial in t = (x − `mid`) / `scale` (fitted that way so large x values stay well
/// conditioned), coefficients from t⁰ up.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Poly {
    pub(super) coef: Vec<f64>,
    pub(super) mid: f64,
    pub(super) scale: f64,
}

impl Poly {
    /// The coefficients in powers of x (from x⁰ up), expanded from those in t.
    pub(super) fn in_x(&self) -> Vec<f64> {
        let n = self.coef.len();
        let mut out = vec![0.0f64; n];
        let shift = -self.mid;
        for (k, ck) in self.coef.iter().enumerate() {
            // ck · ((x − mid) / scale)^k = ck / scale^k · Σ C(k, j) x^j (−mid)^(k−j)
            let lead = ck / self.scale.powi(k as i32);
            let mut binom = 1.0f64;
            for j in 0..=k {
                if let Some(o) = out.get_mut(j) {
                    *o += lead * binom * shift.powi((k - j) as i32);
                }
                binom = binom * (k - j) as f64 / (j + 1) as f64;
            }
        }
        out
    }

    pub(super) fn eval(&self, x: f64) -> f64 {
        let t = (x - self.mid) / self.scale;
        self.coef.iter().rev().fold(0.0, |acc, c| acc * t + c)
    }
}

impl Fit {
    /// The curve's y at `x` (not a number where it has none).
    pub(super) fn eval(&self, x: f64) -> f64 {
        match self {
            Fit::Linear { m, b } => m * x + b,
            Fit::Exp { a, b } => a * (b * x).exp(),
            Fit::Log { a, b } if x > 0.0 => a * x.ln() + b,
            Fit::Power { a, b } if x > 0.0 => a * x.powf(*b),
            Fit::Poly(p) => p.eval(x),
            Fit::Log { .. } | Fit::Power { .. } | Fit::Moving(_) => f64::NAN,
        }
    }
}

/// Least-squares line through `pts` as (m, b); with `intercept` the line passes through
/// (0, intercept). `None` for fewer than 2 points or no spread in x.
pub(super) fn linear_fit(pts: &[(f64, f64)], intercept: Option<f64>) -> Option<(f64, f64)> {
    if pts.len() < 2 {
        return None;
    }
    let fit = if let Some(v) = intercept {
        let sxx: f64 = pts.iter().map(|(x, _)| x * x).sum();
        let sxy: f64 = pts.iter().map(|(x, y)| x * (y - v)).sum();
        (sxx > 0.0).then(|| (sxy / sxx, v))?
    } else {
        let n = pts.len() as f64;
        let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
        let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
        let sxx: f64 = pts.iter().map(|(x, _)| (x - mx) * (x - mx)).sum();
        let sxy: f64 = pts.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
        if sxx <= 0.0 {
            return None;
        }
        let m = sxy / sxx;
        (m, my - m * mx)
    };
    (fit.0.is_finite() && fit.1.is_finite()).then_some(fit)
}

/// y = a e^(b x) as (a, b): a line through (x, ln y); points with y ≤ 0 are skipped.
pub(super) fn exp_fit(pts: &[(f64, f64)]) -> Option<(f64, f64)> {
    let t: Vec<(f64, f64)> = pts.iter().filter(|p| p.1 > 0.0).map(|(x, y)| (*x, y.ln())).collect();
    linear_fit(&t, None).map(|(m, b)| (b.exp(), m))
}

/// y = a ln x + b as (a, b); points with x ≤ 0 are skipped.
pub(super) fn log_fit(pts: &[(f64, f64)]) -> Option<(f64, f64)> {
    let t: Vec<(f64, f64)> = pts.iter().filter(|p| p.0 > 0.0).map(|(x, y)| (x.ln(), *y)).collect();
    linear_fit(&t, None)
}

/// y = a x^b as (a, b): a line through (ln x, ln y); points with x ≤ 0 or y ≤ 0 are skipped.
pub(super) fn power_fit(pts: &[(f64, f64)]) -> Option<(f64, f64)> {
    let t: Vec<(f64, f64)> = pts.iter().filter(|p| p.0 > 0.0 && p.1 > 0.0).map(|(x, y)| (x.ln(), y.ln())).collect();
    linear_fit(&t, None).map(|(m, b)| (b.exp(), m))
}

/// Least-squares polynomial of `order` (capped at the number of points − 1) through `pts`, by
/// the normal equations. `None` for fewer than 2 points or a singular system.
pub(super) fn poly_fit(pts: &[(f64, f64)], order: usize) -> Option<Poly> {
    if pts.len() < 2 {
        return None;
    }
    let order = order.clamp(1, MAX_ORDER).min(pts.len() - 1);
    let n = pts.len() as f64;
    let mid = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let scale = pts.iter().map(|p| (p.0 - mid).abs()).fold(0.0, f64::max);
    if !(scale > 0.0 && scale.is_finite()) {
        return None;
    }
    let k = order + 1;
    // Augmented normal matrix: row r = [Σ t^(r+c) for c in 0..k, Σ y t^r].
    let mut sums = vec![0.0f64; 2 * k - 1];
    let mut rhs = vec![0.0f64; k];
    for (x, y) in pts {
        let t = (x - mid) / scale;
        let mut p = 1.0;
        for (e, s) in sums.iter_mut().enumerate() {
            *s += p;
            if let Some(r) = rhs.get_mut(e) {
                *r += y * p;
            }
            p *= t;
        }
    }
    let mut m: Vec<Vec<f64>> = (0..k).map(|r| sums.iter().skip(r).take(k).copied().chain(rhs.get(r).copied()).collect()).collect();
    let coef = solve(&mut m)?;
    Some(Poly { coef, mid, scale })
}

/// Solves the augmented square system `m` (k rows of k + 1) by Gaussian elimination with partial
/// pivoting; `None` when it is singular.
fn solve(m: &mut [Vec<f64>]) -> Option<Vec<f64>> {
    let k = m.len();
    let norm = m.iter().flatten().fold(0.0f64, |a, v| a.max(v.abs()));
    for col in 0..k {
        let piv = (col..k).max_by(|a, b| {
            let va = m.get(*a).and_then(|r| r.get(col)).map_or(0.0, |v| v.abs());
            let vb = m.get(*b).and_then(|r| r.get(col)).map_or(0.0, |v| v.abs());
            va.total_cmp(&vb)
        })?;
        m.swap(col, piv);
        let pivot_row = m.get(col)?.clone();
        let p = *pivot_row.get(col)?;
        if !p.is_finite() || p.abs() <= 1e-12 * norm {
            return None;
        }
        for row in m.iter_mut().skip(col + 1) {
            let f = row.get(col).copied().unwrap_or(0.0) / p;
            for (v, pv) in row.iter_mut().zip(&pivot_row).skip(col) {
                *v -= f * pv;
            }
        }
    }
    let mut x = vec![0.0f64; k];
    for r in (0..k).rev() {
        let row = m.get(r)?;
        let known: f64 = (r + 1..k).map(|c| row.get(c).copied().unwrap_or(0.0) * x.get(c).copied().unwrap_or(0.0)).sum();
        let v = (row.get(k).copied()? - known) / row.get(r).copied()?;
        if !v.is_finite() {
            return None;
        }
        *x.get_mut(r)? = v;
    }
    Some(x)
}

/// The moving average of `pts` (in order): from the `period`-th point on, the mean of the last
/// `period` values, at that point's x.
pub(super) fn moving_average(pts: &[(f64, f64)], period: usize) -> Vec<(f64, f64)> {
    let period = period.max(1);
    pts.windows(period).filter_map(|w| Some((w.last()?.0, w.iter().map(|p| p.1).sum::<f64>() / period as f64))).collect()
}

/// The fit of trendline `t` to `pts`, or `None` when there's too little to fit.
pub(super) fn fit(t: &Trendline, pts: &[(f64, f64)]) -> Option<Fit> {
    Some(match t.kind {
        TrendKind::Linear => {
            let (m, b) = linear_fit(pts, t.intercept)?;
            Fit::Linear { m, b }
        }
        TrendKind::Exp => {
            let (a, b) = exp_fit(pts)?;
            Fit::Exp { a, b }
        }
        TrendKind::Log => {
            let (a, b) = log_fit(pts)?;
            Fit::Log { a, b }
        }
        TrendKind::Power => {
            let (a, b) = power_fit(pts)?;
            Fit::Power { a, b }
        }
        TrendKind::Poly => Fit::Poly(poly_fit(pts, t.order)?),
        TrendKind::MovingAvg => {
            let v = moving_average(pts, t.period);
            if v.len() < 2 {
                return None;
            }
            Fit::Moving(v)
        }
    })
}

/// The curve's vertices in data units over the points' x range widened by `backward`/`forward`.
fn vertices(t: &Trendline, f: &Fit, pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    if let Fit::Moving(v) = f {
        return v.clone();
    }
    let lo = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min) - t.backward;
    let hi = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max) + t.forward;
    if !(lo.is_finite() && hi.is_finite() && hi > lo) {
        return Vec::new();
    }
    let steps = if matches!(f, Fit::Linear { .. }) { 1 } else { CURVE_STEPS };
    (0..=steps)
        .map(|k| {
            let x = lo + (hi - lo) * k as f64 / steps as f64;
            (x, f.eval(x))
        })
        .collect()
}

/// The (x, y) points of series `s` a trendline fits: scatter x values, or category numbers from
/// 1 over the frame's `n` categories.
fn data_points(s: &Series, scatter: bool, n: usize) -> Vec<(f64, f64)> {
    let pts: Vec<(f64, f64)> = if scatter {
        s.xs.iter().zip(&s.values).filter_map(|(x, y)| Some(((*x)?, (*y)?))).collect()
    } else {
        s.values.iter().take(n).enumerate().filter_map(|(i, v)| Some(((i + 1) as f64, (*v)?))).collect()
    };
    pts.into_iter().filter(|(x, y)| x.is_finite() && y.is_finite()).collect()
}

/// The x range a scatter series' trendlines reach beyond its points, so the x axis takes it in.
pub(super) fn x_reach(s: &Series) -> Vec<f64> {
    let lo = s.xs.iter().flatten().copied().filter(|x| x.is_finite()).fold(f64::INFINITY, f64::min);
    let hi = s.xs.iter().flatten().copied().filter(|x| x.is_finite()).fold(f64::NEG_INFINITY, f64::max);
    if !(lo.is_finite() && hi.is_finite()) {
        return Vec::new();
    }
    s.trendlines.iter().filter(|t| !t.hidden && t.kind != TrendKind::MovingAvg).flat_map(|t| [lo - t.backward, hi + t.forward]).collect()
}

/// Draws the trendlines of the series of a flat line, bar/column or scatter chart type (stacked
/// types have none).
pub(super) fn draw(out: &mut Vec<GraphicItem>, c: &Chart, grp: &Group, g: &Frame) {
    if !drawn_in(grp) {
        return;
    }
    let scatter = grp.kind == Kind::Scatter;
    for (j, s) in grp.series.iter().enumerate().filter(|(_, s)| !s.trendlines.is_empty()) {
        let pts = data_points(s, scatter, g.n);
        for t in s.trendlines.iter().filter(|t| !t.hidden) {
            let Some(f) = fit(t, &pts) else { continue };
            let screen: Vec<Option<(f64, f64)>> =
                vertices(t, &f, &pts).into_iter().map(|(x, y)| if y.is_finite() { g.point_at(x, y, scatter) } else { None }).collect();
            let color = t.stroke.0.unwrap_or_else(|| c.series_colour(grp, j));
            stroke(out, clip(&screen, g.plot), color, t.stroke.1.unwrap_or(s.line_w));
            if t.kind != TrendKind::MovingAvg {
                let end = screen.iter().rev().flatten().copied().find(|p| inside(*p, g.plot));
                draw_label(out, c, t, &f, &pts, end, g.plot);
            }
        }
    }
}

fn inside(p: (f64, f64), r: Rect) -> bool {
    p.0 >= f64::from(r.x) && p.0 <= f64::from(r.right()) && p.1 >= f64::from(r.y) && p.1 <= f64::from(r.bottom())
}

/// One run of a label line: its text and whether it is an exponent (superscript).
type Run = (String, bool);

/// The label of trendline `t` (fitted as `f` to `pts`): the file's text, else the equation and
/// R² lines it shows, each line centred on the others, above `end` (the trendline's last vertex
/// in the plot) and kept inside `plot`, or where its manual layout puts it.
fn draw_label(out: &mut Vec<GraphicItem>, c: &Chart, t: &Trendline, f: &Fit, pts: &[(f64, f64)], end: Option<(f64, f64)>, plot: Rect) {
    let lines: Vec<Vec<Run>> = match &t.label.text {
        Some(text) => text.iter().map(|l| vec![(l.clone(), false)]).collect(),
        None => {
            let mut lines = Vec::new();
            if t.show_eq {
                lines.extend(equation(f));
            }
            if t.show_r2 {
                lines.extend(r_squared(f, pts).map(|r| vec![(format!("R² = {}", general(r)), false)]));
            }
            lines
        }
    };
    if lines.is_empty() {
        return;
    }
    let size = t.label.size.unwrap_or(c.label_size);
    let color = t.label.color.unwrap_or(c.look.text);
    let sup = size * SUP;
    let lh = size * LINE;
    let run_w = |(s, up): &Run| text_w(s, if *up { sup } else { size });
    let widths: Vec<f32> = lines.iter().map(|l| l.iter().map(run_w).sum()).collect();
    let block_w = widths.iter().copied().fold(0.0, f32::max);
    let block_h = lh * lines.len() as f32;
    // Default place: centred over the end of the line, inside the plot.
    let (ex, ey) = end.map_or((plot.right(), plot.y), |(x, y)| (x as f32, y as f32));
    let mut x0 = (ex - block_w / 2.0).min(plot.right() - block_w).max(plot.x);
    let mut y0 = (ey - GAP - block_h).min(plot.bottom() - block_h).max(plot.y);
    if let Some(at) = t.label.at {
        let (w, h) = c.size;
        x0 = if at.edge.0 { at.x * w } else { x0 + at.x * w };
        y0 = if at.edge.1 { at.y * h } else { y0 + at.y * h };
        x0 = x0.min(w - block_w).max(0.0);
        y0 = y0.min(h - block_h).max(0.0);
    }
    for (k, (line, lw)) in lines.iter().zip(&widths).enumerate() {
        let top = y0 + lh * k as f32;
        let mut x = x0 + (block_w - lw) / 2.0;
        for run in line {
            let (rs, rtop) = if run.1 { (sup, top + ASCENT * (size - sup) - size / 3.0) } else { (size, top) };
            let w = run_w(run);
            out.push(GraphicItem::Text {
                rect: [x, rtop, w + 2.0, rs * LINE],
                text: run.0.clone(),
                size: rs,
                color,
                bold: false,
                align: TextAlign::Left,
                font: None,
                rotation: 0.0,
            });
            x += w;
        }
    }
}

/// The fitted equation as Word writes it, as one line of runs (exponents as superscript runs);
/// `None` for a moving average.
fn equation(f: &Fit) -> Option<Vec<Run>> {
    // Terms in order: a coefficient, the text after it and the exponent after that.
    let terms: Vec<(f64, &str, String)> = match f {
        Fit::Linear { m, b } => vec![(*m, "x", String::new()), (*b, "", String::new())],
        Fit::Exp { a, b } => vec![(*a, "e", format!("{}x", general(*b)))],
        Fit::Log { a, b } => vec![(*a, "ln(x)", String::new()), (*b, "", String::new())],
        Fit::Power { a, b } => vec![(*a, "x", general(*b))],
        Fit::Poly(p) => {
            let c = p.in_x();
            c.iter().enumerate().rev().map(|(k, v)| (*v, if k == 0 { "" } else { "x" }, if k >= 2 { k.to_string() } else { String::new() })).collect()
        }
        Fit::Moving(_) => return None,
    };
    let keep_all = matches!(f, Fit::Exp { .. } | Fit::Power { .. } | Fit::Log { .. });
    let mut runs: Vec<Run> = vec![("y = ".to_string(), false)];
    let mut first = true;
    for (v, after, exp) in terms {
        if !keep_all && general(v) == "0" {
            continue;
        }
        let Some((cur, false)) = runs.last_mut() else {
            runs.push((String::new(), false));
            continue;
        };
        if first {
            cur.push_str(&general(v));
        } else {
            cur.push_str(if v < 0.0 { " - " } else { " + " });
            cur.push_str(&general(v.abs()));
        }
        cur.push_str(after);
        first = false;
        if !exp.is_empty() {
            runs.push((exp, true));
            runs.push((String::new(), false));
        }
    }
    if first {
        runs = vec![("y = 0".to_string(), false)];
    }
    runs.retain(|r| !r.0.is_empty());
    Some(runs)
}

/// R²: the squared correlation between the points' y values and the trendline's at the same x,
/// over the points the fit used (Word's number for every type, exp and power included).
fn r_squared(f: &Fit, pts: &[(f64, f64)]) -> Option<f64> {
    let used = |(x, y): &(f64, f64)| match f {
        Fit::Exp { .. } => *y > 0.0,
        Fit::Log { .. } => *x > 0.0,
        Fit::Power { .. } => *x > 0.0 && *y > 0.0,
        _ => true,
    };
    let pairs: Vec<(f64, f64)> = pts.iter().filter(|p| used(p)).map(|(x, y)| (*y, f.eval(*x))).filter(|(_, v)| v.is_finite()).collect();
    if pairs.len() < 2 {
        return None;
    }
    let n = pairs.len() as f64;
    let (ma, mb) = (pairs.iter().map(|p| p.0).sum::<f64>() / n, pairs.iter().map(|p| p.1).sum::<f64>() / n);
    let sab: f64 = pairs.iter().map(|(a, b)| (a - ma) * (b - mb)).sum();
    let saa: f64 = pairs.iter().map(|(a, _)| (a - ma) * (a - ma)).sum();
    let sbb: f64 = pairs.iter().map(|(_, b)| (b - mb) * (b - mb)).sum();
    let r2 = sab * sab / (saa * sbb);
    r2.is_finite().then_some(r2.clamp(0.0, 1.0))
}

/// `v` as a General number in a chart label: up to 5 significant digits before the point (at most
/// 4 decimals), trailing zeros dropped; scientific below 0.00005 or above 99999.
pub(super) fn general(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let a = v.abs();
    if a != 0.0 && (a < 0.00005 || a.round() > 99_999.0) {
        let e = a.log10().floor();
        let mut m = v / 10f64.powf(e);
        let mut e = e as i32;
        if (m.abs() * 10_000.0).round() >= 100_000.0 {
            m /= 10.0;
            e += 1;
        }
        let mant = trim(format!("{m:.4}"));
        return format!("{mant}E{}{:02}", if e < 0 { '-' } else { '+' }, e.unsigned_abs());
    }
    let k = if a < 1.0 { 1 } else { a.log10().floor() as i32 + 1 };
    let d = usize::try_from((5 - k).clamp(0, 4)).unwrap_or(0);
    let s = trim(format!("{v:.d$}"));
    if s == "-0" { "0".to_string() } else { s }
}

/// A decimal number without trailing zeros or point.
fn trim(s: String) -> String {
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Word's legend name for trendline `t` of the series named `series`.
pub(super) fn legend_name(t: &Trendline, series: &str) -> String {
    if let Some(n) = &t.name {
        return n.clone();
    }
    match t.kind {
        TrendKind::Linear => format!("Linear ({series})"),
        TrendKind::Exp => format!("Expon. ({series})"),
        TrendKind::Log => format!("Log. ({series})"),
        TrendKind::Power => format!("Power ({series})"),
        TrendKind::Poly => format!("Poly. ({series})"),
        TrendKind::MovingAvg => format!("{} per. Mov. Avg. ({series})", t.period),
    }
}

/// Whether the trendlines of group `g` are drawn (not on stacked or 3-D types).
pub(super) fn drawn_in(g: &Group) -> bool {
    !(g.stacked() || g.depth.is_some())
}

/// A polyline (a gap at `None`) clipped to `r`, as path segments.
fn clip(pts: &[Option<(f64, f64)>], r: Rect) -> Vec<PathSeg> {
    let mut segs = Vec::new();
    let mut pen: Option<(f64, f64)> = None;
    for w in pts.windows(2) {
        let [Some(a), Some(b)] = w else { continue };
        let Some((p, q)) = clip_segment(*a, *b, r) else { continue };
        let joined = pen.is_some_and(|e| (e.0 - p.0).abs() < 1e-6 && (e.1 - p.1).abs() < 1e-6);
        if !joined {
            segs.push(PathSeg::Move(p.0 as f32, p.1 as f32));
        }
        segs.push(PathSeg::Line(q.0 as f32, q.1 as f32));
        pen = Some(q);
    }
    segs
}

/// The part of segment `a`–`b` inside `r` (Liang–Barsky), if any.
fn clip_segment(a: (f64, f64), b: (f64, f64), r: Rect) -> Option<((f64, f64), (f64, f64))> {
    let (x0, y0) = (f64::from(r.x), f64::from(r.y));
    let (x1, y1) = (f64::from(r.right()), f64::from(r.bottom()));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-dx, a.0 - x0), (dx, x1 - a.0), (-dy, a.1 - y0), (dy, y1 - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t0.is_nan() || t1.is_nan() || t0 > t1 {
        return None;
    }
    let at = |t: f64| (a.0 + t * dx, a.1 + t * dy);
    Some((at(t0), at(t1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PTS: [(f64, f64); 4] = [(1.0, 2.0), (2.0, 4.0), (3.0, 5.0), (4.0, 8.0)];

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn fits_match_least_squares() {
        let (m, b) = linear_fit(&PTS, None).unwrap();
        assert!(close(m, 1.9) && close(b, 0.0), "{m} {b}");
        let (m, b) = linear_fit(&PTS, Some(1.0)).unwrap();
        assert!(close(m, 1.566_666_7) && close(b, 1.0), "{m} {b}");
        let (a, b) = exp_fit(&PTS).unwrap();
        assert!(close(a, std::f64::consts::SQRT_2) && close(b, 0.438_202_66), "{a} {b}");
        let (a, b) = log_fit(&PTS).unwrap();
        assert!(close(a, 3.929_367_2) && close(b, 1.628_064_9), "{a} {b}");
        let (a, b) = power_fit(&PTS).unwrap();
        assert!(close(a, 1.990_122_7) && close(b, 0.948_862_4), "{a} {b}");
        let p = poly_fit(&PTS, 2).unwrap();
        for x in [0.0, 1.0, 2.5, 7.0] {
            assert!(close(p.eval(x), 0.25 * x * x + 0.65 * x + 1.25), "{x}: {}", p.eval(x));
        }
        assert_eq!(moving_average(&PTS, 2), vec![(2.0, 3.0), (3.0, 4.5), (4.0, 6.5)]);
        assert_eq!(moving_average(&PTS, 5), Vec::new());
    }

    #[test]
    fn exp_skips_points_at_or_below_zero() {
        let mut pts = PTS.to_vec();
        pts.push((5.0, 0.0));
        pts.push((6.0, -3.0));
        assert_eq!(exp_fit(&pts), exp_fit(&PTS));
        // Only one positive point left: nothing to fit.
        assert_eq!(exp_fit(&[(1.0, 2.0), (2.0, -1.0)]), None);
    }

    #[test]
    fn one_point_or_no_spread_draws_no_line() {
        let t = |kind| Trendline {
            kind,
            order: 2,
            period: 2,
            forward: 0.0,
            backward: 0.0,
            intercept: None,
            stroke: (None, None),
            hidden: false,
            name: None,
            show_eq: true,
            show_r2: true,
            label: TrendLabel::default(),
        };
        for kind in [TrendKind::Linear, TrendKind::Exp, TrendKind::Log, TrendKind::Power, TrendKind::Poly, TrendKind::MovingAvg] {
            assert_eq!(fit(&t(kind), &[(1.0, 2.0)]), None, "{kind:?}");
            assert_eq!(fit(&t(kind), &[]), None, "{kind:?}");
        }
        assert_eq!(linear_fit(&[(2.0, 1.0), (2.0, 5.0)], None), None);
        assert_eq!(poly_fit(&[(2.0, 1.0), (2.0, 5.0), (2.0, 3.0)], 2), None);
    }

    #[test]
    fn poly_order_is_capped_by_the_points() {
        // Two points: a straight line through both.
        let p = poly_fit(&[(1.0, 1.0), (3.0, 5.0)], 6).unwrap();
        assert_eq!(p.coef.len(), 2);
        assert!(close(p.eval(2.0), 3.0));
        // Large x values (dates) stay well conditioned.
        let pts: Vec<(f64, f64)> = (0..10).map(|k| (45_000.0 + f64::from(k), f64::from(k * k))).collect();
        let p = poly_fit(&pts, 6).unwrap();
        assert!(close(p.eval(45_005.0), 25.0), "{}", p.eval(45_005.0));
    }

    #[test]
    fn parse_caps_order_period_and_count() {
        let x = format!(
            r#"<c:ser xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">{}{}<c:trendline><c:trendlineType val="spline"/></c:trendline>{}</c:ser>"#,
            r#"<c:trendline><c:trendlineType val="poly"/><c:order val="7"/></c:trendline>"#,
            r#"<c:trendline><c:trendlineType val="movingAvg"/><c:period val="99999"/><c:forward val="-3"/><c:backward val="NaN"/></c:trendline>"#,
            r#"<c:trendline><c:trendlineType val="linear"/><c:order val="-5"/></c:trendline>"#.repeat(5)
        );
        let ser = crate::xml::parse(x.as_bytes()).unwrap();
        let t = parse(&ser, &[]);
        assert_eq!(t.len(), MAX_TRENDLINES);
        assert_eq!((t[0].kind, t[0].order), (TrendKind::Poly, 6));
        assert_eq!((t[1].kind, t[1].period, t[1].forward, t[1].backward), (TrendKind::MovingAvg, MAX_PERIOD, 0.0, 0.0));
        assert_eq!((t[2].kind, t[2].order), (TrendKind::Linear, 2));
    }

    #[test]
    fn general_numbers_round_as_word_shows_them() {
        for (v, want) in [
            (1.965_714_285_7, "1.9657"),
            (0.120_000_000_000_001_23, "0.12"),
            (1.000_955_6, "1.001"),
            (0.018_571_4, "0.0186"),
            (592.413_33, "592.41"),
            (11_525.905_71, "11526"),
            (11.0, "11"),
            (-0.000_01, "-1E-05"),
            (-0.000_06, "-0.0001"),
            (-0.000_04 + 0.000_04, "0"),
        ] {
            assert_eq!(general(v), want, "{v}");
        }
    }

    #[test]
    fn poly_coefficients_expand_back_to_powers_of_x() {
        let pts: Vec<(f64, f64)> = (0..8).map(|k| f64::from(k) + 40.0).map(|x| (x, 0.5 * x * x * x - 3.0 * x + 7.0)).collect();
        let c = poly_fit(&pts, 3).unwrap().in_x();
        let want = [7.0, -3.0, 0.0, 0.5];
        assert!(c.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3), "{c:?}");
    }

    #[test]
    fn clipping_keeps_the_part_inside() {
        let r = Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        let segs = clip(&[Some((-5.0, 5.0)), Some((5.0, 5.0)), Some((15.0, 5.0)), None, Some((20.0, 20.0)), Some((30.0, 30.0))], r);
        assert_eq!(segs, vec![PathSeg::Move(0.0, 5.0), PathSeg::Line(5.0, 5.0), PathSeg::Line(10.0, 5.0)]);
    }
}
