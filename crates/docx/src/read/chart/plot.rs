use super::bubble::{self, Bubble, bubble_list};
use super::canvas::{Look, Rect, SWATCH, clip_text, fill, rect_segs, seg, stroke, swatch, text_at_in, text_in, text_w, widest, wrap};
use super::errbars;
use super::format::format_value;
use super::model::{AxisTitle, Blanks, Crosses, DataLabel, DataTable, Group, Grouping, Kind, LabelPos, Series, TickMark, TickPos};
use super::parse::{category_text, own_fill};
use super::polar::{draw_data_labels, label_of, label_pos, value_text};
use super::smooth::{stroke_by_point, stroke_series};
use super::stock::{draw_drop_lines, draw_stock};
use super::three_d::{Projection, areas_3d, bars_3d, lines_3d, walls};
use super::trendline;
use super::{Axis, Chart, El, Fill, GAP, GraphicItem, LINE, MAX_LABEL, MAX_TICKS, PathSeg, Rgb, ShapeKind, TextAlign, fill_colour, measure};

pub(super) fn label(s: &str) -> String {
    s.chars().take(MAX_LABEL).collect()
}

/// Chart area: the chart space's fill and border (white by default, outlined in `border` when the
/// chart space has no `c:spPr`).
pub(super) fn backdrop(out: &mut Vec<GraphicItem>, space: &El, theme: &[Rgb], border: Option<Rgb>, w: f32, h: f32) {
    let sp = space.child("c:spPr");
    // A gradient is painted as the file states it, under the border.
    let gradient = sp.and_then(|p| own_fill(p, theme)).filter(|f| matches!(f, Fill::Gradient(_)));
    let fill = match sp {
        _ if gradient.is_some() => None,
        Some(p) if p.child("a:noFill").is_some() => None,
        Some(p) => fill_colour(p, theme).or(Some(Rgb::WHITE)),
        None => Some(Rgb::WHITE),
    };
    let ln = sp.and_then(|p| p.child("a:ln"));
    let stroke = if sp.is_some() { ln.and_then(|l| fill_colour(l, theme)) } else { border };
    let stroke_width = ln.and_then(|l| l.attr("w")).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.75).clamp(0.0, 20.0);
    if let Some(fill) = gradient {
        out.push(GraphicItem::Fill { rect: [0.0, 0.0, w, h], fill });
    }
    if fill.is_some() || stroke.is_some() {
        out.push(GraphicItem::Shape { rect: [0.0, 0.0, w, h], kind: ShapeKind::Rectangle, fill, stroke, stroke_width });
    }
}

/// An axis scale: `lo` to `hi` in steps of `step`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scale {
    pub(super) lo: f64,
    pub(super) hi: f64,
    pub(super) step: f64,
}

impl Scale {
    pub(super) fn ticks(&self) -> Vec<f64> {
        let n = (((self.hi - self.lo) / self.step + 1e-9).floor().max(0.0) as usize).min(MAX_TICKS);
        (0..=n).map(|k| self.lo + k as f64 * self.step).filter(|t| *t <= self.hi + 1e-9).collect()
    }
}

/// A scale for data `dlo..dhi` (zero included when `zero`), as Excel and Word pick it: an end
/// away from zero sits 5% of the data span beyond the data (an end at zero stays there), rounded
/// out to a step of 1, 2, 2.5, 5 or 10 times a power of ten (about seven steps). `min`/`max`
/// from the file replace the ends. A `major` unit from the file (`c:majorUnit`) is the step, and
/// an automatic end is rounded out to a multiple of it; one that would give more than
/// [`MAX_TICKS`] steps (a hostile file) is ignored for the automatic step. The charts call
/// [`nice_scale_fit`], which is this without the size of the axis.
#[cfg(test)]
pub(super) fn nice_scale(dlo: f64, dhi: f64, zero: bool, min: Option<f64>, max: Option<f64>, major: Option<f64>) -> Scale {
    nice_scale_fit(dlo, dhi, zero, min, max, major, None)
}

/// The room a value axis has: its length on the page and its tick-label font size, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AxisFit {
    pub(super) len_pt: f64,
    pub(super) label_pt: f64,
}

/// Ticks at least this many label sizes apart, as Word spaces them (measured in its PDFs).
const TICK_ROOM: f64 = 1.85;

/// The fewest and most intervals an automatic step fitted to the axis gives (Word's charts:
/// data up to 5.0 from 1.8 never gets eleven half steps, however tall the plot, and a plot too
/// small for any step keeps at least four).
const FIT_STEPS: (f64, f64) = (4.0, 10.0);

/// `nice_scale` with the automatic step picked from the room the axis has (`fit`), as Word
/// picks it: of the steps of 1, 2 or 5 times a power of ten that give [`FIT_STEPS`] intervals
/// (the ends rounded out to the step), the smallest whose ticks are at least [`TICK_ROOM`]
/// label sizes apart along the axis, else the largest. Without a usable `fit`, with a `major`
/// unit from the file, or when no such step exists, it is `nice_scale`.
pub(super) fn nice_scale_fit(dlo: f64, dhi: f64, zero: bool, min: Option<f64>, max: Option<f64>, major: Option<f64>, fit: Option<AxisFit>) -> Scale {
    let (dlo, dhi) = if dhi > dlo { (dlo, dhi) } else { (dlo, dlo + 1.0) };
    let span = dhi - dlo;
    // With zero, the ends reach it: all-negative data still starts its bars at zero.
    let (ends_lo, ends_hi) = if zero { (dlo.min(0.0), dhi.max(0.0)) } else { (dlo, dhi) };
    let lo = min.unwrap_or(if ends_lo < 0.0 { ends_lo - 0.05 * span } else { ends_lo });
    let hi = max.unwrap_or(if ends_hi > 0.0 { ends_hi + 0.05 * span } else { ends_hi });
    if !(hi > lo && hi.is_finite() && lo.is_finite()) {
        return Scale { lo: 0.0, hi: 1.0, step: 0.2 };
    }
    // The ends with step `step`: an automatic end rounded out to a multiple of it.
    let ends = |step: f64| -> Option<Scale> {
        let lo_r = if min.is_some() { lo } else { ((lo / step) + 1e-9).floor() * step };
        let hi_r = if max.is_some() { hi } else { ((hi / step) - 1e-9).ceil() * step };
        (step.is_finite() && step > 0.0 && lo_r.is_finite() && hi_r.is_finite() && hi_r > lo_r).then_some(Scale { lo: lo_r, hi: hi_r, step })
    };
    let within = |s: &Scale| (s.hi - s.lo) / s.step <= MAX_TICKS as f64 + 1e-9;
    if let Some(s) = major.filter(|m| m.is_finite() && *m > 0.0).and_then(ends)
        && within(&s)
    {
        return s;
    }
    let fit = fit.filter(|f| f.len_pt.is_finite() && f.len_pt > 0.0 && f.label_pt.is_finite() && f.label_pt > 0.0);
    if let Some(f) = fit {
        let room = TICK_ROOM * f.label_pt;
        let first = 10f64.powf(((hi - lo) / 1000.0).log10().floor());
        let steps = (0..10).flat_map(|k| [1.0, 2.0, 5.0].map(|m| m * first * 10f64.powi(k)));
        let intervals = |s: &Scale| (s.hi - s.lo) / s.step;
        let mut coarsest = None;
        for s in steps.filter_map(ends).filter(|s| (FIT_STEPS.0 - 1e-9..=FIT_STEPS.1 + 1e-9).contains(&intervals(s))) {
            if f.len_pt / intervals(&s) >= room {
                return s;
            }
            coarsest = Some(s);
        }
        if let Some(s) = coarsest {
            return s;
        }
    }
    let raw = (hi - lo) / 7.5;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    ends(step).unwrap_or(Scale { lo: 0.0, hi: 1.0, step: 0.2 })
}

/// A logarithmic scale of base `base` for positive data `dlo..dhi`, as Word picks it: the ends
/// are the powers of the base at or just beyond the data (one power apart at least), `min`/`max`
/// from the file (when positive) replace them, and the ticks are one power of the base apart.
/// `step` is the factor between ticks; with more than [`MAX_TICKS`] powers in the range, it
/// grows to several powers so the ticks still span the axis.
pub(super) fn log_scale(base: f64, dlo: f64, dhi: f64, min: Option<f64>, max: Option<f64>) -> Scale {
    let fallback = Scale { lo: 1.0, hi: base, step: base };
    let lb = base.ln();
    let pow = |e: f64| base.powf(e);
    let (dlo, dhi) = if dlo > 0.0 && dhi >= dlo { (dlo, dhi) } else { (1.0, base) };
    let min = min.filter(|v| *v > 0.0 && v.is_finite());
    let max = max.filter(|v| *v > 0.0 && v.is_finite());
    let lo = min.unwrap_or_else(|| pow((dlo.ln() / lb + 1e-9).floor()));
    let mut hi = max.unwrap_or_else(|| pow((dhi.ln() / lb - 1e-9).ceil()));
    if max.is_none() && hi <= lo {
        hi = lo * base;
    }
    if !(lo.is_finite() && hi.is_finite() && lo > 0.0 && hi > lo) {
        return fallback;
    }
    let powers = (hi / lo).ln() / lb;
    let per = (powers / MAX_TICKS as f64 - 1e-9).ceil().max(1.0);
    let step = pow(per);
    if step.is_finite() && step > 1.0 { Scale { lo, hi, step } } else { fallback }
}

/// The ticks of log scale `s`: `lo` times each power of its step, up to `hi`.
fn log_ticks(s: Scale) -> Vec<f64> {
    let mut out = Vec::new();
    let mut t = s.lo;
    while t <= s.hi * (1.0 + 1e-9) && out.len() <= MAX_TICKS && t.is_finite() {
        out.push(t);
        t *= s.step;
    }
    out
}

/// The minor ticks of log scale `s` of base `base`: 2, 3 … base−1 times each power from `lo`
/// (none for base 2, or when the ticks are several powers apart).
fn log_minor_ticks(s: Scale, base: f64) -> Vec<f64> {
    if (s.step - base).abs() > 1e-9 * base || base > 100.0 {
        return Vec::new();
    }
    let k_max = base.ceil() as usize;
    log_ticks(s).iter().flat_map(|t| (2..k_max).map(move |k| t * k as f64)).filter(|v| *v < s.hi * (1.0 - 1e-12)).collect()
}

/// The plot rectangle and the scales that map values and categories onto it.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub(super) plot: Rect,
    pub(super) horiz: bool,
    pub(super) n: usize,
    vs: Scale,
    /// The value axis is logarithmic of this base.
    log: Option<f64>,
    xs: Option<Scale>,
    mid: bool,
    /// The category axis (scatter: the x axis) runs the other way: columns right to left, bars
    /// top to bottom, larger x to the left.
    pub(super) cat_rev: bool,
    /// The value axis runs the other way: columns hang from the top, bars grow leftwards.
    pub(super) val_rev: bool,
    /// The value where the category axis crosses the value axis: clustered bars grow from it.
    pub(super) cross: f64,
}

impl Frame {
    /// Width of one category band.
    pub(super) fn band(&self) -> f32 {
        let len = if self.horiz { self.plot.h } else { self.plot.w };
        len / self.n.max(1) as f32
    }

    /// The place along the category direction of `t` category bands from the start of the first
    /// category: left to right for columns, bottom to top for bars (the other way when reversed).
    fn cat_pos(&self, t: f32) -> f32 {
        let t = if self.cat_rev { self.n.max(1) as f32 - t } else { t };
        if self.horiz { self.plot.bottom() - t * self.band() } else { self.plot.x + t * self.band() }
    }

    /// Start of category `i`'s band: its left edge, or for bars its top edge (category 0 at the
    /// bottom unless the axis is reversed).
    fn band_start(&self, i: usize) -> f32 {
        let k = i as f32;
        self.cat_pos(k).min(self.cat_pos(k + 1.0))
    }

    /// Whether value `v` can be drawn: any value on a linear axis, only positive ones on a
    /// logarithmic one.
    pub(super) fn plottable(&self, v: f64) -> bool {
        self.log.is_none() || v > 0.0
    }

    /// Where `v` falls along the value axis, 0 at its minimum and 1 at its maximum (beyond them
    /// outside 0..1; not finite for a value a log axis can't show).
    fn frac(&self, v: f64) -> f64 {
        match self.log {
            Some(_) => (v / self.vs.lo).ln() / (self.vs.hi / self.vs.lo).ln(),
            None => (v - self.vs.lo) / (self.vs.hi - self.vs.lo),
        }
    }

    /// A value's position along the value direction: y for columns, x for bars. On a log axis
    /// a value of zero or less sits at the axis minimum.
    pub(super) fn val(&self, v: f64) -> f32 {
        let t = if self.plottable(v) { self.frac(v) } else { 0.0 };
        let t = if t.is_finite() { t.clamp(0.0, 1.0) as f32 } else { 0.0 };
        let t = if self.val_rev { 1.0 - t } else { t };
        if self.horiz { self.plot.x + t * self.plot.w } else { self.plot.bottom() - t * self.plot.h }
    }

    /// `x` mirrored across the plot when the category (x) axis is reversed.
    fn flip_x(&self, x: f32) -> f32 {
        if self.cat_rev { self.plot.x + self.plot.right() - x } else { x }
    }

    /// x of category `i` for line and area points.
    pub(super) fn cat_x(&self, i: usize) -> f32 {
        let x = if !self.mid {
            self.plot.x + (i as f32 + 0.5) * self.band()
        } else if self.n <= 1 {
            self.plot.x + self.plot.w / 2.0
        } else {
            self.plot.x + self.plot.w * i as f32 / (self.n - 1) as f32
        };
        self.flip_x(x)
    }

    /// The place of data point (`x`, `y`), not clamped to the plot (trendlines run past it and
    /// are clipped): `x` is a scatter x value, or a category number counted from 1 (between
    /// categories when fractional).
    pub(super) fn point_at(&self, x: f64, y: f64, scatter: bool) -> Option<(f64, f64)> {
        let v = self.frac(y);
        let n = self.n.max(1) as f64;
        let c = if scatter {
            let s = self.xs?;
            (x - s.lo) / (s.hi - s.lo)
        } else if self.mid && !self.horiz {
            if self.n <= 1 { 0.5 } else { (x - 1.0) / (n - 1.0) }
        } else {
            (x - 0.5) / n
        };
        let c = if self.cat_rev { 1.0 - c } else { c };
        let v = if self.val_rev { 1.0 - v } else { v };
        let p = self.plot;
        let (left, bottom, w, h) = (f64::from(p.x), f64::from(p.bottom()), f64::from(p.w), f64::from(p.h));
        let (px, py) = if self.horiz { (left + v * w, bottom - c * h) } else { (left + c * w, bottom - v * h) };
        (px.is_finite() && py.is_finite()).then_some((px, py))
    }

    /// The value scale.
    pub(super) fn vs(&self) -> Scale {
        self.vs
    }

    /// The x scale of a scatter or bubble chart.
    pub(super) fn xs(&self) -> Option<Scale> {
        self.xs
    }

    /// x of a scatter point.
    pub(super) fn scat_x(&self, x: f64) -> f32 {
        let x = match self.xs {
            Some(s) => self.plot.x + ((x - s.lo) / (s.hi - s.lo)).clamp(0.0, 1.0) as f32 * self.plot.w,
            None => self.plot.x,
        };
        self.flip_x(x)
    }
}

/// The value on scale `vs` where an axis crossing it as `crosses` says does (`None`: at zero).
/// Zero, and a value outside the scale, give way to the nearer end.
fn cross_value(crosses: Option<Crosses>, vs: Scale) -> f64 {
    let (lo, hi) = (vs.lo.min(vs.hi), vs.lo.max(vs.hi));
    match crosses.unwrap_or(Crosses::AutoZero) {
        Crosses::AutoZero => 0.0f64.clamp(lo, hi),
        Crosses::Min => lo,
        Crosses::Max => hi,
        Crosses::At(v) => v.clamp(lo, hi),
    }
}

/// The value scale and, for scatter charts, the x scale, with their ticks and tick texts; the
/// secondary value scale when a chart type is plotted on one.
pub(super) struct Axes {
    pub(super) vs: Scale,
    /// The primary value axis is logarithmic of this base.
    vlog: Option<f64>,
    vticks: Vec<(f64, String)>,
    xs: Option<Scale>,
    xticks: Vec<(f64, String)>,
    sec: Option<(Scale, Option<f64>, Vec<(f64, String)>)>,
}

impl Axes {
    /// The axes of chart `c` drawn on `plot`: the automatic steps fit the plot's size (see
    /// [`nice_scale_fit`]), and automatic ends leave room for `bubbles` at that size (see
    /// [`fit_scale`]); without `plot`, or for 3-D chart types, the size-free rule.
    pub(super) fn of(c: &Chart, plot: Option<Rect>, bubbles: &[Bubble]) -> Axes {
        let plot = plot.filter(|_| c.groups.iter().all(|g| g.depth.is_none()));
        let fs = |a: &Axis| f64::from(a.label_size.unwrap_or(c.text_size));
        // Word wants about twice the room across as up and down between tick labels.
        let across = |p: Rect, a: &Axis| AxisFit { len_pt: f64::from(p.w), label_pt: 2.0 * fs(a) };
        let val = plot.map(|p| if c.horizontal { across(p, &c.val) } else { AxisFit { len_pt: f64::from(p.h), label_pt: fs(&c.val) } });
        let bubbles = if plot.is_some() { bubbles } else { &[] };
        let (w, h) = plot.map_or((0.0, 0.0), |p| (f64::from(p.w), f64::from(p.h)));
        Axes::fitting(c, val, plot.map(|p| across(p, &c.cat)), bubbles, (w, h))
    }

    /// The axes of chart `c` with the room its value axes (`val`) and a scatter chart's x axis
    /// (`x`) have.
    pub(super) fn with(c: &Chart, val: Option<AxisFit>, x: Option<AxisFit>) -> Axes {
        Axes::fitting(c, val, x, &[], (0.0, 0.0))
    }

    /// [`Axes::with`], with automatic axis ends widened so that each of `bubbles` fits whole in a
    /// plot `w` x `h` points, as Word widens them (measured: x 1..3 with sizes 1, 4 and 16 at
    /// 432 x 252 gets 0..3.5, and data 1..10 with the largest bubble at the top gets y -2..12).
    fn fitting(c: &Chart, val: Option<AxisFit>, x: Option<AxisFit>, bubbles: &[Bubble], (w, h): (f64, f64)) -> Axes {
        let ys: Vec<(f64, f64)> = bubbles.iter().map(|b| (b.y, b.radius())).collect();
        let (vs, vlog, vticks) = value_scale(c, false, &c.val, &c.val_fmt, val, (&ys, h));
        let sec = c.sec.as_ref().filter(|_| c.groups.iter().any(|g| g.secondary)).map(|a| value_scale(c, true, a, &c.sec_fmt, val, (&[], 0.0)));
        let xs = c.kind.xy().then(|| {
            // Like the y axis, the x axis reaches zero unless the data is a narrow band; Word's
            // bubble charts take zero for a single value too (x = 3 gets 0..3.5).
            let (xl, xh) = x_extent(c);
            let zero = (c.kind == Kind::Bubble && xl == xh) || !narrow(xl, xh);
            let discs: Vec<(f64, f64)> = bubbles.iter().map(|b| (b.x, b.radius())).collect();
            fit_scale((xl, xh), (c.cat.min, c.cat.max), &discs, w, |lo, hi| nice_scale_fit(lo, hi, zero, c.cat.min, c.cat.max, c.cat.major, x))
        });
        // Scatter x values show in the axis's own format, else their cache's (dates included).
        let xfmt = c
            .cat
            .fmt
            .clone()
            .or_else(|| c.groups.iter().flat_map(|g| &g.series).find_map(|s| s.x_fmt.clone()))
            .unwrap_or_else(|| "General".to_string());
        let xticks = xs.map(|s| s.ticks().into_iter().map(|t| (t, category_text(t, &xfmt, s.step, c.date1904))).collect()).unwrap_or_default();
        Axes { vs, vlog, vticks, xs, xticks, sec }
    }

    /// Whether `other` has the same scales.
    fn same_scales(&self, other: &Axes) -> bool {
        self.vs == other.vs && self.xs == other.xs && self.sec.as_ref().map(|s| s.0) == other.sec.as_ref().map(|s| s.0)
    }
}

/// The scale of the primary (or `secondary`) value axis `a` over the values of the chart types
/// plotted on it, with its ticks in format `fmt` (divided by the axis' display unit), and the
/// base when the axis is logarithmic (not for 100% stacked chart types).
/// Bubbles (`discs`: centre and radius in points) on an axis `len` points long get room as
/// [`fit_scale`] gives it.
fn value_scale(
    c: &Chart,
    secondary: bool,
    a: &Axis,
    fmt: &str,
    fit: Option<AxisFit>,
    (discs, len): (&[(f64, f64)], f64),
) -> (Scale, Option<f64>, Vec<(f64, String)>) {
    let on = || c.groups.iter().filter(move |g| g.secondary == secondary);
    let (dlo, dhi) = extent(on(), c.n);
    let percent = on().any(|g| g.grouping == Grouping::Percent);
    let unit = a.disp_unit.filter(|u| u.is_finite() && *u > 0.0).unwrap_or(1.0);
    if let Some(base) = a.log_base.filter(|_| !percent) {
        let vs = log_scale(base, positive_min(on()).unwrap_or(dlo), dhi, a.min, a.max);
        let ticks = log_ticks(vs).into_iter().map(|t| (t, format_value(t / unit, fmt, t / unit))).collect();
        return (vs, Some(base), ticks);
    }
    let (vmin, vmax, major) = if percent { (Some(0.0), Some(1.0), a.major) } else { (a.min, a.max, a.major) };
    // Lines, scatters and bubbles don't need zero for a narrow range (1000..1050 stays on its own
    // scale). Word's bubble charts take zero for a single value too.
    let bubble = on().any(|g| g.kind == Kind::Bubble);
    let zero =
        !on().all(|g| matches!(g.kind, Kind::Line | Kind::Scatter | Kind::Stock | Kind::Bubble)) || (bubble && dlo == dhi) || !narrow(dlo, dhi);
    let vs = fit_scale((dlo, dhi), (vmin, vmax), discs, len, |lo, hi| nice_scale_fit(lo, hi, zero, vmin, vmax, major, fit));
    let ticks = vs.ticks().into_iter().map(|t| (t, format_value(t / unit, fmt, vs.step / unit))).collect();
    (vs, None, ticks)
}

/// `scale` (a [`nice_scale_fit`] with its options) for data `dlo..dhi`, widened until every disc
/// (centre in axis units, radius in points) fits whole on an axis `len` points long: first the
/// least room that fits them at the data's own span, then, while one still sticks out of the
/// rounded scale, room at that scale's span. An end the file fixes (`min`, `max`) stays put; the
/// drawing cuts what crosses it.
pub(super) fn fit_scale(
    (dlo, dhi): (f64, f64),
    (min, max): (Option<f64>, Option<f64>),
    discs: &[(f64, f64)],
    len: f64,
    scale: impl Fn(f64, f64) -> Scale,
) -> Scale {
    const ROUNDS: usize = 8;
    let plain = scale(dlo, dhi);
    if discs.is_empty() || !(len.is_finite() && len > 0.0) {
        return plain;
    }
    // The ends every disc needs when the axis spans `span` units.
    let room = |span: f64| {
        let k = span / len;
        discs.iter().fold((dlo, dhi), |(lo, hi), (v, r)| (lo.min(v - r * k), hi.max(v + r * k)))
    };
    let finite = |(l, h): (f64, f64)| l.is_finite() && h.is_finite();
    let (mut lo, mut hi) = (dlo, dhi);
    for _ in 0..ROUNDS {
        let next = room(hi - lo);
        if !finite(next) {
            return plain;
        }
        (lo, hi) = next;
    }
    let mut s = scale(lo, hi);
    for _ in 0..ROUNDS {
        let (l, h) = room(s.hi - s.lo);
        if !finite((l, h)) || ((min.is_some() || l >= s.lo) && (max.is_some() || h <= s.hi)) {
            break;
        }
        (lo, hi) = (lo.min(l), hi.max(h));
        s = scale(lo, hi);
    }
    s
}

/// The smallest positive value of the chart types `groups` (what a log axis can show).
fn positive_min<'a>(groups: impl Iterator<Item = &'a Group>) -> Option<f64> {
    groups.flat_map(|g| &g.series).flat_map(|s| s.values.iter().flatten().copied()).filter(|v| *v > 0.0 && v.is_finite()).reduce(f64::min)
}

/// The room around the plot for axis labels, and the category labels as they'll be drawn.
struct Margins {
    left: f32,
    /// Room for the secondary value axis' labels.
    right: f32,
    top: f32,
    bottom: f32,
    /// Category labels in lines (none for scatter charts or a deleted category axis).
    wrapped: Vec<Vec<String>>,
    /// Every `skip`-th category label is shown (`c:tickLblSkip`, else as many as fit under a
    /// column chart).
    skip: usize,
    /// Bars across: the width of the innermost category labels' column (with its gap).
    inner_w: f32,
    /// Bars across: the width of each outer category level's column, innermost first (with its
    /// gap). Column charts draw the outer levels in rows of one line each instead.
    outer_w: Vec<f32>,
}

/// Which axes of `c` run reversed (`c:orientation` = `maxMin`): the category (scatter: x) axis,
/// the value axis and the secondary value axis. 3-D charts are drawn forwards.
fn reversed(c: &Chart) -> (bool, bool, bool) {
    if c.groups.iter().any(|g| g.depth.is_some()) {
        return (false, false, false);
    }
    (c.cat.reversed, c.val.reversed, c.sec.as_ref().is_some_and(|a| a.reversed))
}

/// The margins the axis labels need around the plot in `area`. Category labels under a column
/// chart wrap to the band; labels that still don't fit show every k-th category. Each axis's
/// labels sit at the low end of the other axis (Word's automatic crossing), so a reversed axis
/// moves the other axis's labels to the opposite side. Labels set to none take no room; a data
/// table takes the room under the plot (its header row stands for the category labels) and its
/// series names the room left of it.
fn axis_margins(c: &Chart, ax: &Axes, area: Rect) -> Margins {
    let (cl, vl) = (c.look(c.cat.text), c.look(c.val.text));
    let (fc, fv) = (cl.size, vl.size);
    let scatter = c.kind.xy();
    let (cat_rev, val_rev, _) = reversed(c);
    let cat_on = !c.cat.deleted && c.cat.tick_pos != TickPos::None && c.data_table.is_none();
    let val_on = !c.val.deleted && c.val.tick_pos != TickPos::None;
    // The secondary value axis: on the right of a column chart, along the top of bars across
    // (the other side when the categories are reversed).
    let sec_look = c.sec.as_ref().map_or(vl, |a| c.look(a.text));
    let sec_on = ax.sec.is_some() && c.sec.as_ref().is_some_and(|a| !a.deleted && a.tick_pos != TickPos::None);
    // Multi-level category labels: each outer level is a column left of a bar chart's labels,
    // or a row under a column chart's.
    let levels: &[Vec<(usize, usize, String)>] = if cat_on && !scatter { &c.cat_levels } else { &[] };
    let inner_w = if cat_on && c.horizontal { widest(&c.cats, fc).min(area.w * 0.4) + GAP } else { 0.0 };
    let outer_w: Vec<f32> = if c.horizontal {
        levels.iter().map(|l| l.iter().map(|(_, _, s)| text_w(s, fc)).fold(0.0, f32::max).min(area.w * 0.2) + GAP).collect()
    } else {
        Vec::new()
    };
    let (cat_w, val_w, sec_w) = if c.horizontal {
        (inner_w + outer_w.iter().sum::<f32>(), 0.0, 0.0)
    } else {
        let val_w = if val_on { ax.vticks.iter().map(|(_, s)| text_w(s, fv)).fold(0.0, f32::max) + GAP } else { 0.0 };
        let sec_w = match &ax.sec {
            Some((_, _, ticks)) if sec_on => ticks.iter().map(|(_, s)| text_w(s, sec_look.size)).fold(0.0, f32::max) + GAP,
            _ => 0.0,
        };
        (0.0, val_w, sec_w)
    };
    let (left, right) = match (c.horizontal, val_rev, cat_rev) {
        (true, false, _) => (cat_w, 0.0),
        (true, true, _) => (0.0, cat_w),
        (false, _, false) => (val_w, sec_w),
        (false, _, true) => (sec_w, val_w),
    };
    let table = c.data_table.as_ref().map(|t| (t, c.look(t.text)));
    let left = match table {
        Some((t, look)) => left.max(table_names_w(c, t, look).min(area.w * 0.4)),
        None => left,
    };
    let band_w = (area.w - left - right).max(1.0) / c.n as f32;
    let wrapped: Vec<Vec<String>> = if cat_on && !scatter {
        let width = if c.horizontal { inner_w - GAP } else { band_w };
        c.cats.iter().map(|s| wrap(s, width, fc)).collect()
    } else {
        Vec::new()
    };
    let widest_line = wrapped.iter().flatten().map(|s| text_w(s, fc)).fold(0.0, f32::max);
    let skip = match c.cat.label_interval {
        Some(n) => usize::try_from(n).unwrap_or(1).max(1),
        None if c.horizontal => 1,
        None => ((widest_line / band_w).ceil() as usize).max(1),
    };
    let label_lines = wrapped.iter().map(Vec::len).max().unwrap_or(1) as f32;
    let (top, bottom) = if c.horizontal {
        let val_h = if val_on { vl.lh() + GAP } else { 0.0 };
        let sec_h = if sec_on { sec_look.lh() + GAP } else { 0.0 };
        if cat_rev { (val_h, sec_h) } else { (sec_h, val_h) }
    } else {
        let cat_h = if !cat_on {
            0.0
        } else if scatter {
            cl.lh() + GAP
        } else {
            let outer = if levels.is_empty() { 0.0 } else { GAP / 2.0 + levels.len() as f32 * cl.lh() };
            label_lines * cl.lh() + GAP + outer
        };
        // Half a line for the value labels at the plot's ends.
        let half = if val_on || sec_on { vl.lh().max(if sec_on { sec_look.lh() } else { 0.0 }) / 2.0 } else { 0.0 };
        match table {
            // At most half the area: rows past it are left out.
            Some((_, look)) => (half, (table_rows(c) as f32 * look.lh()).min(area.h / 2.0)),
            None if val_rev => (cat_h.max(half), half),
            None => (half, cat_h),
        }
    };
    Margins { left, right, top, bottom, wrapped, skip, inner_w, outer_w }
}

/// The axes' scales, the margins their labels take and the plot inside `area`, or `None` when
/// no plot fits. The steps depend on the plot's size, which depends on the tick labels: lay out
/// with the size-free scales, fit the scales to that plot, and refit once if the plot that gives
/// changes them. With `bubbles`, which the scales leave room for at the plot's size, refit up to
/// a few times, until the scales keep still (what still crosses the plot's edge is cut).
fn fit_plot(c: &Chart, area: Rect, bubbles: &[Bubble]) -> Option<(Axes, Margins, Rect)> {
    let layout = |ax: &Axes| {
        let m = axis_margins(c, ax, area);
        let plot = Rect { x: area.x + m.left, y: area.y + m.top, w: area.w - m.left - m.right, h: area.h - m.top - m.bottom };
        (m, plot)
    };
    let tiny = |p: Rect| p.w < 1.0 || p.h < 1.0;
    let ax = Axes::of(c, None, bubbles);
    let (_, plot) = layout(&ax);
    if tiny(plot) {
        return None;
    }
    let mut ax = Axes::of(c, Some(plot), bubbles);
    let (mut m, mut plot) = layout(&ax);
    for _ in 0..if bubbles.is_empty() { 1 } else { 4 } {
        let refit = Axes::of(c, Some(plot), bubbles);
        if refit.same_scales(&ax) {
            break;
        }
        (m, plot) = layout(&refit);
        ax = refit;
    }
    (!tiny(plot)).then_some((ax, m, plot))
}

/// A bar, column, line, area, stock, scatter or bubble chart in `area`, or several on one frame:
/// gridlines, the chart types back to front, axes, then labels.
pub(super) fn cartesian(out: &mut Vec<GraphicItem>, c: &Chart, area: Rect) {
    if c.n == 0 {
        return;
    }
    // Axis titles take room from the plot: the vertical axis's at the left, the horizontal
    // axis's at the bottom (bars across: the value axis is the horizontal one).
    let (h_axis, v_axis) = if c.horizontal { (&c.val, &c.cat) } else { (&c.cat, &c.val) };
    let (h_title, v_title) = (h_axis.title.as_ref(), v_axis.title.as_ref());
    let full = area;
    let mut area = area;
    if let Some(t) = v_title {
        let room = title_room(t).min(area.w / 2.0);
        area.x += room;
        area.w -= room;
    }
    if let Some(t) = h_title {
        area.h -= title_room(t).min(area.h / 2.0);
    }
    // The value axis' display units label: beside a vertical axis, under a horizontal one.
    let disp = c.val.disp_label.as_ref().filter(|_| !c.val.deleted);
    let disp_lh = c.text_size * LINE;
    let disp_x = area.x;
    if disp.is_some() {
        if c.horizontal {
            area.h -= disp_lh.min(area.h / 2.0);
        } else {
            let room = disp_lh.min(area.w / 2.0);
            area.x += room;
            area.w -= room;
        }
    }
    // Bubbles are sized from the room the title and legend leave, before the axis titles'.
    let bubbles = if c.kind == Kind::Bubble { bubble_list(c, full) } else { Vec::new() };
    let Some((ax, m, plot)) = fit_plot(c, area, &bubbles) else {
        return;
    };
    // 3-D chart types: the front plane gives up room for the depth behind it.
    let depth = Projection::of(c, plot);
    let plot = depth.as_ref().map_or(plot, |p| p.front(plot));
    let (cat_rev, val_rev, sec_rev) = reversed(c);
    // Where the category axis crosses the value axis (§21.2.2.33, §21.2.2.34): as its
    // `c:crosses`/`c:crossesAt` says for columns, bars, lines and areas; at the low end of a
    // scatter chart's y axis; at zero for 3-D charts.
    let cross = if c.kind.xy() { ax.vs.lo } else { cross_value(c.cat.crosses.filter(|_| depth.is_none()), ax.vs) };
    let g = Frame { plot, horiz: c.horizontal, n: c.n, vs: ax.vs, log: ax.vlog, xs: ax.xs, mid: c.val.mid, cat_rev, val_rev, cross };
    if let Some(p) = &depth {
        walls(out, c, &g, &ax.vticks, p);
    } else {
        if let Some(fill) = &c.plot_fill {
            out.push(GraphicItem::Fill { rect: plot.arr(), fill: fill.clone() });
        }
        draw_grids(out, c, &g, &ax);
    }
    // Secondary value axis: its own scale on the same frame (Word draws gridlines from the
    // primary axis only).
    let g2 = ax.sec.as_ref().map(|(vs, log, _)| Frame { vs: *vs, log: *log, val_rev: sec_rev, cross: cross_value(None, *vs), ..g });
    let mut labels = Vec::new();
    let mut order: Vec<&Group> = c.groups.iter().collect();
    order.sort_by_key(|grp| grp.kind.layer());
    for grp in order {
        let f = if grp.secondary { g2.as_ref().unwrap_or(&g) } else { &g };
        if let (Some(p), Some(_)) = (&depth, grp.depth) {
            match grp.kind {
                Kind::Bar => bars_3d(out, c, grp, f, p, &mut labels),
                Kind::Line => lines_3d(out, c, grp, f, p, &mut labels),
                Kind::Area => areas_3d(out, c, grp, f, p, &mut labels),
                Kind::Stock | Kind::Scatter | Kind::Bubble | Kind::Pie | Kind::Doughnut | Kind::Radar | Kind::Surface => {}
            }
            continue;
        }
        match grp.kind {
            Kind::Bar => bars(out, c, grp, f, &mut labels),
            Kind::Line | Kind::Stock => {
                draw_drop_lines(out, grp, f);
                draw_stock(out, grp, f);
                lines(out, c, grp, f, &mut labels);
            }
            Kind::Area => {
                areas(out, c, grp, f, &mut labels);
                // Over the fills, which would hide them.
                draw_drop_lines(out, grp, f);
            }
            Kind::Scatter => draw_scatter(out, c, grp, f, &mut labels),
            Kind::Bubble => bubble::draw(out, c, grp, f, &bubbles, &mut labels),
            Kind::Pie | Kind::Doughnut | Kind::Radar | Kind::Surface => {}
        }
    }
    draw_axes(out, c, &g);
    if depth.is_none() {
        draw_tick_marks(out, c, &g, g2.as_ref(), &ax);
    }
    draw_data_labels(out, &labels, c.text_size, g.horiz && c.kind == Kind::Bar, c.auto.text);
    if !c.val.deleted && c.val.tick_pos != TickPos::None {
        draw_value_labels(out, c, &g, &ax.vticks, &m, area);
    }
    if let Some(g2) = g2 {
        draw_secondary_axis(out, c, &g, &g2, &ax, &m, area);
    }
    if let Some(t) = &c.data_table {
        draw_data_table(out, c, t, &g, &m, area);
    } else if !c.cat.deleted && c.cat.tick_pos != TickPos::None {
        draw_category_labels(out, c, &g, &ax.xticks, &m, area);
    }
    if let Some(d) = disp {
        let fs = c.text_size;
        let (r, s, rotation) = if g.horiz {
            // Under the value labels, ending at the axis' right end.
            let s = clip_text(d, plot.w, fs);
            let w = text_w(&s, fs) + 4.0;
            (Rect { x: plot.right() - w, y: plot.bottom() + GAP / 2.0 + disp_lh, w, h: disp_lh }, s, 0.0)
        } else {
            // Turned to read bottom to top, left of the tick labels, from the axis' top.
            let s = clip_text(d, plot.h, fs);
            let w = text_w(&s, fs) + 4.0;
            let (cx, cy) = (disp_x + disp_lh / 2.0, plot.y + w / 2.0);
            (Rect { x: cx - w / 2.0, y: cy - disp_lh / 2.0, w, h: disp_lh }, s, 270.0)
        };
        out.push(GraphicItem::Text {
            rect: r.arr(),
            text: s,
            size: fs,
            color: c.auto.text,
            bold: false,
            align: TextAlign::Center,
            font: None,
            rotation,
        });
    }
    if let Some(t) = v_title {
        // Turned to read bottom to top, left of the tick labels, centred on the plot's height.
        let lh = t.size * LINE;
        let s = clip_text(&t.text, plot.h.max(full.h * 0.5), t.size);
        let w = text_w(&s, t.size) + 4.0;
        let (cx, cy) = (full.x + lh / 2.0, plot.y + plot.h / 2.0);
        title_item(out, t, s, Rect { x: cx - w / 2.0, y: cy - lh / 2.0, w, h: lh }, 270.0);
    }
    if let Some(t) = h_title {
        // Centred under the category labels.
        let lh = t.size * LINE;
        let s = clip_text(&t.text, area.w, t.size);
        title_item(out, t, s, Rect { x: plot.x + plot.w / 2.0 - area.w / 2.0, y: full.bottom() - lh, w: area.w, h: lh }, 0.0);
    }
}

/// The secondary value axis, on frame `g2`: its line and labels opposite the primary axis.
fn draw_secondary_axis(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, g2: &Frame, ax: &Axes, m: &Margins, area: Rect) {
    let (Some((_, _, ticks)), Some(sec)) = (&ax.sec, &c.sec) else { return };
    if sec.deleted {
        return;
    }
    let plot = g.plot;
    let look = c.look(sec.text);
    let lh = look.lh();
    let labelled = sec.tick_pos != TickPos::None;
    let (line_colour, line_w) = sec.line_style.unwrap_or((c.auto.axis, 0.75));
    // The secondary axis crosses at the last category: the side opposite the primary one.
    if g.horiz {
        // Bars across: the axis runs along the top, its labels in a row above the plot, each
        // centred on its tick (along the bottom when the categories are reversed).
        let y = if g.cat_rev { plot.bottom() } else { plot.y };
        if sec.line {
            stroke(out, seg(plot.x, y, plot.right(), y), line_colour, line_w);
        }
        let ty = if g.cat_rev { plot.bottom() + GAP / 2.0 } else { plot.y - GAP / 2.0 - lh };
        for (t, s) in ticks.iter().filter(|_| labelled) {
            text_at_in(out, g2.val(*t), ty, s, look);
        }
    } else {
        let x = if g.cat_rev { plot.x } else { plot.right() };
        if sec.line {
            stroke(out, seg(x, plot.y, x, plot.bottom()), line_colour, line_w);
        }
        for (t, s) in ticks.iter().filter(|_| labelled) {
            let y = g2.val(*t) - lh / 2.0;
            if g.cat_rev {
                text_in(out, Rect { x: area.x, y, w: (m.left - GAP).max(0.0), h: lh }, s, look, TextAlign::Right);
            } else {
                text_in(out, Rect { x: plot.right() + GAP, y, w: (m.right - GAP).max(0.0), h: lh }, s, look, TextAlign::Left);
            }
        }
    }
}

/// Gap between an axis title and the axis labels, as a share of the title's size.
const TITLE_GAP: f32 = 0.4;

/// Room an axis title takes from the plot: its line and a gap.
fn title_room(t: &AxisTitle) -> f32 {
    t.size * (LINE + TITLE_GAP)
}

fn title_item(out: &mut Vec<GraphicItem>, t: &AxisTitle, s: String, r: Rect, rotation: f32) {
    out.push(GraphicItem::Text {
        rect: r.arr(),
        text: s,
        size: t.size,
        color: t.color,
        bold: t.bold,
        align: TextAlign::Center,
        font: None,
        rotation,
    });
}

/// Most gridlines drawn along one axis (a category axis has one per category).
const MAX_GRIDLINES: usize = 1000;

/// Gridlines: the minor ones under the major ones, of the value axis (across the value ticks) and
/// of the category axis (scatter: at the x ticks; else major at the category boundaries, minor at
/// the categories' centres). Minor ticks are a fifth of the major unit, Word's automatic minor
/// unit.
fn draw_grids(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, ax: &Axes) {
    let plot = g.plot;
    // A line across the plot at `p` along the value direction, or along the category direction.
    let val_line = |p: f32| if g.horiz { seg(p, plot.y, p, plot.bottom()) } else { seg(plot.x, p, plot.right(), p) };
    let cat_line = |p: f32| if g.horiz { seg(plot.x, p, plot.right(), p) } else { seg(p, plot.y, p, plot.bottom()) };
    let (v, k) = (&c.val, &c.cat);
    if v.minor_grid {
        let minor = match ax.vlog {
            Some(base) => log_minor_ticks(ax.vs, base),
            None => minor_ticks(ax.vs),
        };
        for t in minor {
            stroke(out, val_line(g.val(t)), v.minor_style.0, v.minor_style.1);
        }
    }
    if k.minor_grid {
        match ax.xs {
            Some(xs) => minor_ticks(xs).into_iter().for_each(|t| stroke(out, cat_line(g.scat_x(t)), k.minor_style.0, k.minor_style.1)),
            None => category_marks(g, true, 1).into_iter().for_each(|p| stroke(out, cat_line(p), k.minor_style.0, k.minor_style.1)),
        }
    }
    if v.grid {
        for (t, _) in &ax.vticks {
            stroke(out, val_line(g.val(*t)), v.grid_style.0, v.grid_style.1);
        }
    }
    if k.grid {
        match ax.xs {
            Some(_) => ax.xticks.iter().for_each(|(t, _)| stroke(out, cat_line(g.scat_x(*t)), k.grid_style.0, k.grid_style.1)),
            None => category_marks(g, false, k.mark_interval.map_or(1, |n| usize::try_from(n).unwrap_or(1)))
                .into_iter()
                .for_each(|p| stroke(out, cat_line(p), k.grid_style.0, k.grid_style.1)),
        }
    }
}

/// The minor ticks of `s` (a fifth of its step) that aren't major ticks.
fn minor_ticks(s: Scale) -> Vec<f64> {
    let minor = s.step / 5.0;
    if !(minor.is_finite() && minor > 0.0) {
        return Vec::new();
    }
    let n = (((s.hi - s.lo) / minor + 1e-9).floor().max(0.0) as usize).min(MAX_TICKS * 5);
    (1..=n).filter(|k| k % 5 != 0).map(|k| s.lo + k as f64 * minor).collect()
}

/// Positions along the category direction of the category axis's tick marks (`centres`: of the
/// categories' centres instead), every `every`-th from the first category (`c:tickMarkSkip`).
/// Categories between the ticks (`crossBetween` = `between`) have their ticks at the band edges;
/// categories on the ticks (`midCat`) at the categories, with the centres halfway between them.
/// At most [`MAX_GRIDLINES`], evenly picked.
fn category_marks(g: &Frame, centres: bool, every: usize) -> Vec<f32> {
    let along = |t: f32| g.cat_pos(t);
    let pts: Vec<f32> = if g.mid && !g.horiz {
        let at: Vec<f32> = (0..g.n).map(|i| g.cat_x(i)).collect();
        if centres { at.windows(2).filter_map(|w| Some((w.first()? + w.get(1)?) / 2.0)).collect() } else { at }
    } else if centres {
        (0..g.n).map(|i| along(i as f32 + 0.5)).collect()
    } else {
        (0..=g.n).map(|i| along(i as f32)).collect()
    };
    let pts: Vec<f32> = pts.into_iter().step_by(every.max(1)).collect();
    let stride = pts.len().div_ceil(MAX_GRIDLINES).max(1);
    pts.into_iter().step_by(stride).collect()
}

/// The category axis line, the plot area's outline and the value axis line, as the file shows
/// them, each in its own colour and width (`c:spPr/a:ln`). The category axis crosses the value
/// axis at the frame's crossing value; the value axis lies along the low end of the categories.
fn draw_axes(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame) {
    let plot = g.plot;
    if !c.cat.deleted && c.cat.line {
        let p = g.val(g.cross);
        let segs = if g.horiz { seg(p, plot.y, p, plot.bottom()) } else { seg(plot.x, p, plot.right(), p) };
        let (colour, width) = c.cat.line_style.unwrap_or((c.auto.axis, 0.75));
        stroke(out, segs, colour, width);
    }
    if let Some(color) = c.plot_border {
        stroke(out, rect_segs(plot.x, plot.y, plot.right(), plot.bottom()), color, 0.75);
    }
    if !c.val.deleted && c.val.line {
        let segs = match (g.horiz, g.cat_rev) {
            (true, false) => seg(plot.x, plot.bottom(), plot.right(), plot.bottom()),
            (true, true) => seg(plot.x, plot.y, plot.right(), plot.y),
            (false, false) => seg(plot.x, plot.y, plot.x, plot.bottom()),
            (false, true) => seg(plot.right(), plot.y, plot.right(), plot.bottom()),
        };
        let (colour, width) = c.val.line_style.unwrap_or((c.auto.axis, 0.75));
        stroke(out, segs, colour, width);
    }
}

/// Length of a tick mark (a `cross` mark reaches this far on each side of the axis line).
const TICK_LEN: f32 = 4.5;

/// The axes' tick marks (`c:majorTickMark`, `c:minorTickMark`), in the axis line's colour and
/// width: on the value axis at its ticks, on the secondary value axis at its own, on the category
/// axis at its band edges (scatter: at its x ticks), minor marks where the minor gridlines go. A
/// deleted axis or one without a line has none.
fn draw_tick_marks(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, g2: Option<&Frame>, ax: &Axes) {
    let plot = g.plot;
    let value_minor = |vs: Scale, log: Option<f64>| match log {
        Some(base) => log_minor_ticks(vs, base),
        None => minor_ticks(vs),
    };
    let v = &c.val;
    if !v.deleted && v.line {
        // Column charts: the axis on the left, "out" leftwards; bars across: along the bottom, "out" down.
        let (at, out_dir) = if g.horiz { (plot.bottom(), 1.0) } else { (plot.x, -1.0) };
        let major: Vec<f32> = ax.vticks.iter().map(|(t, _)| g.val(*t)).collect();
        let minor: Vec<f32> = value_minor(ax.vs, ax.vlog).into_iter().map(|t| g.val(t)).collect();
        tick_marks(out, !g.horiz, at, out_dir, c.auto.axis, v.major_tick, &major);
        tick_marks(out, !g.horiz, at, out_dir, c.auto.axis, v.minor_tick, &minor);
    }
    if let (Some(g2), Some((vs, log, ticks)), Some(sec)) = (g2, &ax.sec, &c.sec)
        && !sec.deleted
        && sec.line
    {
        // Column charts: on the right, "out" rightwards; bars across: along the top, "out" up.
        let (at, out_dir) = if g.horiz { (plot.y, -1.0) } else { (plot.right(), 1.0) };
        let major: Vec<f32> = ticks.iter().map(|(t, _)| g2.val(*t)).collect();
        let minor: Vec<f32> = value_minor(*vs, *log).into_iter().map(|t| g2.val(t)).collect();
        tick_marks(out, !g.horiz, at, out_dir, c.auto.axis, sec.major_tick, &major);
        tick_marks(out, !g.horiz, at, out_dir, c.auto.axis, sec.minor_tick, &minor);
    }
    let k = &c.cat;
    if !k.deleted && k.line {
        // Column charts: along the bottom, "out" down; bars across: on the left, "out" leftwards.
        let (at, out_dir) = if g.horiz { (plot.x, -1.0) } else { (plot.bottom(), 1.0) };
        let (major, minor): (Vec<f32>, Vec<f32>) = match ax.xs {
            Some(xs) => (ax.xticks.iter().map(|(t, _)| g.scat_x(*t)).collect(), minor_ticks(xs).into_iter().map(|t| g.scat_x(t)).collect()),
            None => (category_marks(g, false, k.mark_interval.map_or(1, |n| usize::try_from(n).unwrap_or(1))), category_marks(g, true, 1)),
        };
        tick_marks(out, g.horiz, at, out_dir, c.auto.axis, k.major_tick, &major);
        tick_marks(out, g.horiz, at, out_dir, c.auto.axis, k.minor_tick, &minor);
    }
}

/// Tick marks of `kind` at positions `along` an axis line at `at` (x of a `vertical` axis line,
/// else y), "out" being the `out_dir` (-1 or 1) side of the line.
fn tick_marks(out: &mut Vec<GraphicItem>, vertical: bool, at: f32, out_dir: f32, colour: Rgb, kind: TickMark, along: &[f32]) {
    let (a, b) = match kind {
        TickMark::None => return,
        TickMark::Out => (at + out_dir * TICK_LEN, at),
        TickMark::In => (at, at - out_dir * TICK_LEN),
        TickMark::Cross => (at - TICK_LEN, at + TICK_LEN),
    };
    for &p in along {
        let segs = if vertical { seg(a, p, b, p) } else { seg(p, a, p, b) };
        stroke(out, segs, colour, 0.75);
    }
}

/// Value tick labels: under the plot for bars (above it when the categories are reversed), else
/// right-aligned in the left margin of `area` (left-aligned right of the plot when reversed).
fn draw_value_labels(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, ticks: &[(f64, String)], m: &Margins, area: Rect) {
    let look = c.look(c.val.text);
    let lh = look.lh();
    let plot = g.plot;
    for (t, s) in ticks {
        let p = g.val(*t);
        match (g.horiz, g.cat_rev) {
            (true, false) => text_at_in(out, p, plot.bottom() + GAP / 2.0, s, look),
            (true, true) => text_at_in(out, p, plot.y - GAP / 2.0 - lh, s, look),
            (false, false) => text_in(out, Rect { x: area.x, y: p - lh / 2.0, w: m.left - GAP, h: lh }, s, look, TextAlign::Right),
            (false, true) => {
                text_in(out, Rect { x: plot.right() + GAP, y: p - lh / 2.0, w: (m.right - GAP).max(0.0), h: lh }, s, look, TextAlign::Left)
            }
        }
    }
}

/// Category labels: scatter x ticks under the plot, bar labels in the left margin, column
/// labels under their bands; above the plot (right of it for bars) when the values are reversed.
/// Bar and column labels sit next to the category axis where it crosses the value axis, or at
/// the low end of the value axis when `c:tickLblPos` is `low`. (`high`, which Word draws at the
/// far end, is drawn next to the axis.) Every `m.skip`-th category is labelled, counted from the
/// first.
fn draw_category_labels(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, xticks: &[(f64, String)], m: &Margins, area: Rect) {
    let look = c.look(c.cat.text);
    let lh = look.lh();
    let plot = g.plot;
    let shown = m.wrapped.iter().enumerate().filter(|(i, _)| i % m.skip.max(1) == 0);
    // How far the axis the labels go next to lies from the value axis' low end, where the
    // margins hold their room.
    let low = g.val(g.vs.lo);
    let at = if c.cat.tick_pos == TickPos::Low { low } else { g.val(g.cross) };
    let shift = at - low;
    if c.kind.xy() {
        let y = if g.val_rev { plot.y - GAP / 2.0 - lh } else { plot.bottom() + GAP / 2.0 };
        for (t, s) in xticks {
            text_at_in(out, g.scat_x(*t), y, s, look);
        }
    } else if g.horiz {
        let outer: f32 = m.outer_w.iter().sum();
        let inner_w = (m.inner_w - GAP).max(0.0);
        for (i, lines) in shown {
            let top = g.band_start(i) + g.band() / 2.0 - lines.len() as f32 * lh / 2.0;
            for (k, s) in lines.iter().enumerate() {
                let y = top + k as f32 * lh;
                if g.val_rev {
                    text_in(out, Rect { x: plot.right() + GAP + shift, y, w: inner_w, h: lh }, s, look, TextAlign::Left);
                } else {
                    text_in(out, Rect { x: area.x + shift + outer, y, w: inner_w, h: lh }, s, look, TextAlign::Right);
                }
            }
        }
        draw_outer_levels(out, c, g, m, at, if g.val_rev { plot.right() + shift + m.inner_w } else { area.x + shift + outer });
    } else {
        let band = g.band();
        for (i, lines) in shown {
            // Under the axis, or above it with the last line next to it.
            let top = if g.val_rev { at - GAP / 2.0 - lines.len() as f32 * lh } else { at + GAP / 2.0 };
            for (k, s) in lines.iter().enumerate() {
                let y = top + k as f32 * lh;
                text_in(out, Rect { x: g.cat_x(i) - band / 2.0, y, w: band, h: lh }, s, look, TextAlign::Center);
            }
        }
        let lines = m.wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1) as f32;
        let inner = GAP / 2.0 + lines * lh + GAP / 2.0;
        draw_outer_levels(out, c, g, m, at, if g.val_rev { at - inner } else { at + inner });
    }
}

/// The outer levels of multi-level category labels (`c:multiLvlStrCache`), each label centred
/// on its group's span: rows under a column chart's labels from `start` down (up from it when
/// the values are reversed), or columns left of a bar chart's labels from `start` leftwards
/// (rightwards when reversed). Thin lines in the axis colour run from the axis at `at` past each
/// level's row or column at its groups' edges.
fn draw_outer_levels(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, m: &Margins, at: f32, start: f32) {
    if c.cat_levels.is_empty() {
        return;
    }
    let look = c.look(c.cat.text);
    let lh = look.lh();
    let band = g.band();
    let n = g.n;
    let colour = c.cat.line_style.map_or(c.auto.axis, |(colour, _)| colour);
    // Away from the plot: down (up when reversed) under columns, left (right) of bars.
    let away = if g.horiz == g.val_rev { 1.0 } else { -1.0 };
    let mut near = start;
    for (r, level) in c.cat_levels.iter().enumerate() {
        let size = if g.horiz { m.outer_w.get(r).copied().unwrap_or(0.0) } else { lh };
        let far = near + away * size;
        for (a, b, text) in level {
            let (a, b) = (*a, (*b).min(n));
            if a >= b {
                continue;
            }
            let last = b - 1;
            let (lo, hi) = if g.horiz {
                let (p, q) = (g.band_start(a), g.band_start(last));
                (p.min(q), p.max(q) + band)
            } else {
                let (p, q) = (g.cat_x(a), g.cat_x(last));
                (p.min(q) - band / 2.0, p.max(q) + band / 2.0)
            };
            if g.horiz {
                let w = (size - GAP).max(0.0);
                let x = near.min(far) + if g.val_rev { GAP } else { 0.0 };
                let s = clip_text(text, w.max(1.0), look.size);
                text_in(out, Rect { x, y: (lo + hi) / 2.0 - lh / 2.0, w, h: lh }, &s, look, TextAlign::Center);
            } else {
                let s = clip_text(text, (hi - lo).max(1.0), look.size);
                text_in(out, Rect { x: lo, y: near.min(far), w: hi - lo, h: lh }, &s, look, TextAlign::Center);
            }
            if c.cat.line {
                for p in [lo, hi] {
                    let segs = if g.horiz { seg(at, p, far, p) } else { seg(p, at, p, far) };
                    stroke(out, segs, colour, 0.75);
                }
            }
        }
        near = far;
    }
}

/// The series a data table lists, in order: each with its group and place in it.
fn table_series(c: &Chart) -> impl Iterator<Item = (&Group, usize, &Series)> {
    c.groups.iter().flat_map(|g| g.series.iter().enumerate().map(move |(j, s)| (g, j, s)))
}

/// Rows of a data table: the category header and one per series.
fn table_rows(c: &Chart) -> usize {
    1 + c.groups.iter().map(|g| g.series.len()).sum::<usize>()
}

/// A series' name in a legend or data table: its own, else "Series n" by its place among all.
fn series_name(g: &Group, j: usize, s: &Series) -> String {
    if s.name.is_empty() { format!("Series {}", g.first + j + 1) } else { s.name.clone() }
}

/// Width of a data table's name column: its keys, the series names and padding.
fn table_names_w(c: &Chart, t: &DataTable, look: Look) -> f32 {
    let keys = if t.keys { SWATCH + GAP } else { 0.0 };
    let names = table_series(c).map(|(g, j, s)| text_w(&series_name(g, j, s), look.size)).fold(0.0, f32::max);
    keys + names + 2.0 * GAP
}

/// A data table (`c:dTable`) under the plot: a header row of the categories over the plot's
/// bands, then a row per series with its key (`showKeys`) and name left of the plot and its
/// values, in the series' number format, under the categories. The borders are drawn as the
/// table's flags ask. Rows past the room the margins hold are left out.
fn draw_data_table(out: &mut Vec<GraphicItem>, c: &Chart, t: &DataTable, g: &Frame, m: &Margins, area: Rect) {
    let look = c.look(t.text);
    let lh = look.lh();
    let plot = g.plot;
    let band = g.band();
    let names_w = table_names_w(c, t, look).min(plot.x - area.x).max(0.0);
    let (x0, top) = (plot.x - names_w, plot.bottom());
    let rows = table_rows(c).min((m.bottom / lh + 1e-3).floor() as usize);
    if rows == 0 {
        return;
    }
    let bottom = top + rows as f32 * lh;
    for (i, cat) in c.cats.iter().enumerate().take(g.n) {
        let r = Rect { x: g.band_start(i), y: top, w: band, h: lh };
        text_in(out, r, &clip_text(cat, band, look.size), look, TextAlign::Center);
    }
    for (r, (grp, j, s)) in table_series(c).take(rows - 1).enumerate() {
        let y = top + (r + 1) as f32 * lh;
        let mut x = x0 + GAP;
        if t.keys {
            swatch(out, x, y + (lh - SWATCH) / 2.0, c.series_colour(grp, j));
            x += SWATCH + GAP;
        }
        // The column fits the widest name and a gap: a name is cut only when the column is.
        let w = (plot.x - x).max(1.0);
        text_in(out, Rect { x, y, w, h: lh }, &clip_text(&series_name(grp, j, s), w, look.size), look, TextAlign::Left);
        for i in 0..g.n {
            let Some(v) = s.raw.get(i).copied().flatten() else { continue };
            let r = Rect { x: g.band_start(i), y, w: band, h: lh };
            text_in(out, r, &clip_text(&value_text(s, v), band, look.size), look, TextAlign::Center);
        }
    }
    let (colour, width) = t.line;
    if t.horz {
        for r in 1..rows {
            let y = top + r as f32 * lh;
            stroke(out, seg(x0, y, plot.right(), y), colour, width);
        }
    }
    if t.vert {
        for i in 0..=g.n {
            let x = plot.x + i as f32 * band;
            stroke(out, seg(x, top, x, bottom), colour, width);
        }
    }
    if t.outline {
        // The header row's box over the plot, the series rows' box with their names.
        stroke(out, rect_segs(plot.x, top, plot.right(), top + lh), colour, width);
        if rows > 1 {
            stroke(out, rect_segs(x0, top + lh, plot.right(), bottom), colour, width);
        }
    }
}

/// Whether data `lo..hi` is a narrow band away from zero: its span is under a sixth of the end
/// farther from zero (the mirror image for negative data).
pub(super) fn narrow(lo: f64, hi: f64) -> bool {
    if lo > 0.0 {
        (hi - lo) / hi < 1.0 / 6.0
    } else if hi < 0.0 {
        (hi - lo) / lo.abs() < 1.0 / 6.0
    } else {
        false
    }
}

/// Lowest and highest value of the chart types `groups` over `n` categories; stacked series add
/// up per category.
fn extent<'a>(groups: impl Iterator<Item = &'a Group>, n: usize) -> (f64, f64) {
    let mut pts: Vec<f64> = Vec::new();
    for grp in groups {
        if grp.stacked() {
            for i in 0..n {
                let (mut p, mut q) = (0.0, 0.0);
                for s in &grp.series {
                    match s.values.get(i).copied().flatten() {
                        Some(v) if v >= 0.0 => p += v,
                        Some(v) => q += v,
                        None => {}
                    }
                }
                pts.push(p);
                pts.push(q);
            }
        } else {
            pts.extend(grp.series.iter().flat_map(|s| s.values.iter().flatten().copied()));
        }
    }
    let lo = pts.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = pts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if lo.is_finite() && hi.is_finite() { (lo, hi) } else { (0.0, 0.0) }
}

/// Range of scatter x values (index + 1 where missing).
fn x_extent(c: &Chart) -> (f64, f64) {
    let mut xs: Vec<f64> = c.groups.iter().flat_map(|g| &g.series).flat_map(|s| s.xs.iter().flatten().copied()).collect();
    // Trendlines reaching forward or backward widen the axis to take them in.
    xs.extend(c.groups.iter().flat_map(|g| &g.series).flat_map(trendline::x_reach));
    let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if lo.is_finite() && hi.is_finite() { (lo, hi) } else { (0.0, 1.0) }
}

fn bars(out: &mut Vec<GraphicItem>, c: &Chart, grp: &Group, g: &Frame, labels: &mut Vec<DataLabel>) {
    let mut rects = bar_rects(c, grp, g);
    for b in &mut rects {
        let (j, i) = b.at;
        let s = grp.series.get(j);
        // A gradient-filled series paints each bar with its gradient (a point's own colour wins).
        match s.and_then(|s| s.shading.as_ref()).filter(|_| !s.is_some_and(|s| s.points.get(i).is_some_and(|p| p.fill.is_some()))) {
            Some(shading) => out.push(GraphicItem::Fill { rect: [b.x0, b.y0, b.x1 - b.x0, b.y1 - b.y0], fill: shading.clone() }),
            None => fill(out, rect_segs(b.x0, b.y0, b.x1, b.y1), b.color),
        }
        labels.extend(b.label.take());
    }
    if let Some((color, w)) = grp.ser_lines {
        series_lines(out, &rects, g.horiz, color, w);
    }
    trendline::draw(out, c, grp, g);
    errbars::draw_categories(out, grp, g, &rects);
}

/// Series lines of a stacked bar chart type: for each series, one line from the outer end of its
/// segment in a bar to the same end of its segment in the next category's bar, between the facing
/// edges of the two bars. `rects` come series by series, categories in order.
fn series_lines(out: &mut Vec<GraphicItem>, rects: &[BarRect], horiz: bool, color: Rgb, w: f32) {
    for pair in rects.windows(2) {
        let [a, b] = pair else { continue };
        if a.at.0 != b.at.0 || a.at.1.checked_add(1) != Some(b.at.1) {
            continue;
        }
        if horiz {
            let (ya, yb) = if b.y1 <= a.y0 { (a.y0, b.y1) } else { (a.y1, b.y0) };
            stroke(out, seg(a.end, ya, b.end, yb), color, w);
        } else {
            let (xa, xb) = if b.x0 >= a.x1 { (a.x1, b.x0) } else { (a.x0, b.x1) };
            stroke(out, seg(xa, a.end, xb, b.end), color, w);
        }
    }
}

/// One bar of a bar or column chart: its rectangle (the front face of a 3-D bar), colour, depth
/// row and data label.
pub(super) struct BarRect {
    pub(super) x0: f32,
    pub(super) y0: f32,
    pub(super) x1: f32,
    pub(super) y1: f32,
    pub(super) color: Rgb,
    /// Row along the depth axis (a 3-D chart's series one behind another), 0 at the front.
    pub(super) row: usize,
    /// (series index, point index).
    pub(super) at: (usize, usize),
    pub(super) label: Option<DataLabel>,
    /// Value-axis position of the bar's outer end, away from the base (a positive column's top).
    pub(super) end: f32,
}

/// The bars of a bar chart type, series by series, in drawing order for a flat chart.
pub(super) fn bar_rects(c: &Chart, grp: &Group, g: &Frame) -> Vec<BarRect> {
    let stacked = grp.stacked();
    // A 3-D chart of series in rows: each series has the whole slot, in its own row.
    let rows = grp.depth.is_some_and(|d| d.rows) && !stacked;
    let slots = if stacked || rows { 1 } else { grp.series.len().max(1) };
    let ov = if stacked || rows { 0.0 } else { grp.overlap };
    let ns = slots as f32;
    let band = g.band();
    let thick = band / (ns - (ns - 1.0) * ov + grp.gap);
    let group = thick * (ns - (ns - 1.0) * ov);
    let mut pos = vec![0.0f64; g.n];
    let mut neg = vec![0.0f64; g.n];
    let mut out = Vec::new();
    for (j, s) in grp.series.iter().enumerate().filter(|(_, s)| has_values(s)) {
        let slot = if stacked || rows { 0 } else { j };
        let slot = (if g.horiz { slots.saturating_sub(1 + slot) } else { slot }) as f32;
        for i in 0..g.n {
            let Some(v) = s.values.get(i).copied().flatten().filter(|v| g.plottable(*v)) else { continue };
            // Clustered bars grow from where the category axis crosses (a value below it hangs
            // down from there); stacked ones from zero.
            let (v0, v1) = if !stacked {
                (g.cross, v)
            } else if v >= 0.0 {
                let Some(p) = pos.get_mut(i) else { continue };
                let b = *p;
                *p += v;
                (b, *p)
            } else {
                let Some(q) = neg.get_mut(i) else { continue };
                let b = *q;
                *q += v;
                (b, *q)
            };
            let a = g.band_start(i) + (band - group) / 2.0 + slot * thick * (1.0 - ov);
            let (p0, p1) = (g.val(v0), g.val(v1));
            let end = p1;
            let (p0, p1) = (p0.min(p1), p0.max(p1));
            let (x0, y0, x1, y1) = if g.horiz { (p0, a, p1, a + thick) } else { (a, p0, a + thick, p1) };
            let label = label_of(s, i).map(|text| {
                let mid = a + thick / 2.0;
                // `c:dLblPos`: stacked bars allow ctr, inEnd and inBase (default ctr), clustered
                // ones outEnd too (their default).
                let pos = match label_pos(s, i) {
                    Some(p @ (LabelPos::Center | LabelPos::InsideEnd | LabelPos::InsideBase)) => p,
                    Some(LabelPos::OutsideEnd) if !stacked => LabelPos::OutsideEnd,
                    _ if stacked => LabelPos::Center,
                    _ => LabelPos::OutsideEnd,
                };
                // The bar's end and base along the value direction (end = far from zero; a
                // clustered bar's end is the value's place, its base the axis crossing).
                let (end, base) = if !stacked {
                    (g.val(v1), g.val(v0))
                } else if g.horiz {
                    if v >= 0.0 { (p1, p0) } else { (p0, p1) }
                } else if v >= 0.0 {
                    (p0, p1)
                } else {
                    (p1, p0)
                };
                let lines = text.split('\n').count() as f32;
                // Half a label in from the end or base, so the label sits inside the bar.
                let half = if g.horiz { (text_w(&text, c.text_size) + 4.0) / 2.0 } else { c.text_size * LINE * lines / 2.0 };
                let inward = |p: f32, toward: f32| if toward >= p { p + half } else { p - half };
                let along = match pos {
                    LabelPos::OutsideEnd => end,
                    LabelPos::InsideEnd => inward(end, base),
                    LabelPos::InsideBase => inward(base, end),
                    _ => (p0 + p1) / 2.0,
                };
                let (x, y) = if g.horiz { (along, mid) } else { (mid, along) };
                DataLabel { x, y, text, inside: pos != LabelPos::OutsideEnd }
            });
            // Inverted negative bars (a value of 0 isn't negative); the point's own flag wins.
            let inverted = v < 0.0 && s.point_invert.get(i).copied().flatten().unwrap_or(s.invert);
            let color = if inverted { s.invert_fill.unwrap_or(Rgb::WHITE) } else { c.point_colour(grp, j, i) };
            out.push(BarRect { x0, y0, x1, y1, color, row: if rows { j } else { 0 }, at: (j, i), label, end });
        }
    }
    out
}

/// Whether a series has any point to draw.
pub(super) fn has_values(s: &Series) -> bool {
    s.values.iter().any(Option::is_some)
}

/// Line series; stacked ones are drawn at the running total of the series up to them. Stock
/// series without a line (`a:ln/a:noFill`) only place their data labels.
fn lines(out: &mut Vec<GraphicItem>, c: &Chart, grp: &Group, g: &Frame, labels: &mut Vec<DataLabel>) {
    for (j, pts) in line_points(grp, g) {
        if let Some(s) = grp.series.get(j) {
            for (i, p) in pts.iter().enumerate() {
                if let (Some((x, y)), Some(text)) = (p, label_of(s, i)) {
                    labels.push(DataLabel { x: *x, y: *y, text, inside: false });
                }
            }
            if grp.kind != Kind::Stock || s.line {
                if c.segmented(grp, j) {
                    stroke_by_point(out, &pts, grp.blanks == Blanks::Span, s.smooth, |i| c.line_colour(grp, j, i), s.line_w);
                } else {
                    stroke_series(out, joined(pts, grp.blanks), s.smooth, c.series_colour(grp, j), s.line_w);
                }
            }
        }
    }
    trendline::draw(out, c, grp, g);
    errbars::draw_categories(out, grp, g, &[]);
}

/// A series' points as the line joins them: spanning empty cells leaves them out, so the points
/// either side are joined; otherwise an empty cell breaks the line.
pub(super) fn joined(pts: Vec<Option<(f32, f32)>>, blanks: Blanks) -> impl Iterator<Item = Option<(f32, f32)>> {
    pts.into_iter().filter(move |p| blanks != Blanks::Span || p.is_some())
}

/// The points of each line series with values (by series index); stacked ones at the running
/// total of the series up to them.
pub(super) fn line_points(grp: &Group, g: &Frame) -> Vec<(usize, Vec<Option<(f32, f32)>>)> {
    let mut total = vec![0.0f64; g.n];
    let mut out = Vec::new();
    for (j, s) in grp.series.iter().enumerate().filter(|(_, s)| has_values(s)) {
        let pts: Vec<Option<(f32, f32)>> = (0..g.n)
            .map(|i| {
                let v = s.values.get(i).copied().flatten()?;
                let y = match total.get_mut(i) {
                    Some(t) if grp.stacked() => {
                        *t += v;
                        *t
                    }
                    _ => v,
                };
                g.plottable(y).then(|| (g.cat_x(i), g.val(y)))
            })
            .collect();
        out.push((j, pts));
    }
    out
}

fn areas(out: &mut Vec<GraphicItem>, c: &Chart, grp: &Group, g: &Frame, labels: &mut Vec<DataLabel>) {
    for (j, top, base) in area_bands(grp, g) {
        let mut segs = Vec::with_capacity(2 * g.n + 1);
        for (i, t) in top.iter().enumerate() {
            let (x, y) = (g.cat_x(i), g.val(*t));
            segs.push(if i == 0 { PathSeg::Move(x, y) } else { PathSeg::Line(x, y) });
        }
        for (i, b) in base.iter().enumerate().rev() {
            segs.push(PathSeg::Line(g.cat_x(i), g.val(*b)));
        }
        segs.push(PathSeg::Close);
        fill(out, segs, c.series_colour(grp, j));
        area_labels(grp, j, &top, &base, g, labels);
    }
    errbars::draw_categories(out, grp, g, &[]);
}

/// The top and base value of each category for every area series with values (by series index):
/// stacked series sit on the ones before them.
pub(super) fn area_bands(grp: &Group, g: &Frame) -> Vec<(usize, Vec<f64>, Vec<f64>)> {
    let mut base = vec![0.0f64; g.n];
    let mut out = Vec::new();
    for (j, s) in grp.series.iter().enumerate().filter(|(_, s)| has_values(s)) {
        let vals = (0..g.n).map(|i| s.values.get(i).copied().flatten().unwrap_or(0.0));
        let top: Vec<f64> = base.iter().zip(vals).map(|(b, v)| b + v).collect();
        let next = if grp.stacked() { top.clone() } else { base.clone() };
        out.push((j, top, std::mem::replace(&mut base, next)));
    }
    out
}

/// Data labels of area series `j`, halfway between its base and top.
pub(super) fn area_labels(grp: &Group, j: usize, top: &[f64], base: &[f64], g: &Frame, labels: &mut Vec<DataLabel>) {
    let Some(s) = grp.series.get(j) else { return };
    for (i, (t, b)) in top.iter().zip(base).enumerate() {
        if let Some(text) = label_of(s, i) {
            labels.push(DataLabel { x: g.cat_x(i), y: g.val((t + b) / 2.0), text, inside: true });
        }
    }
}

/// Scatter series as lines, or as small markers when the series has no line.
fn draw_scatter(out: &mut Vec<GraphicItem>, c: &Chart, grp: &Group, g: &Frame, labels: &mut Vec<DataLabel>) {
    const MARKER: f32 = 6.0;
    for (j, s) in grp.series.iter().enumerate() {
        let pts: Vec<Option<(f32, f32)>> =
            s.xs.iter()
                .zip(&s.values)
                .map(|(x, y)| match (x, y) {
                    (Some(x), Some(y)) if g.plottable(*y) => Some((g.scat_x(*x), g.val(*y))),
                    _ => None,
                })
                .collect();
        for (i, p) in pts.iter().enumerate() {
            if let (Some((x, y)), Some(text)) = (p, label_of(s, i)) {
                labels.push(DataLabel { x: *x, y: *y - MARKER / 2.0, text, inside: false });
            }
        }
        if s.line {
            if c.segmented(grp, j) {
                stroke_by_point(out, &pts, grp.blanks == Blanks::Span, s.smooth, |i| c.line_colour(grp, j, i), s.line_w);
            } else {
                stroke_series(out, joined(pts, grp.blanks), s.smooth, c.series_colour(grp, j), s.line_w);
            }
            continue;
        }
        for (i, (x, y)) in pts.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i, p))) {
            let rect = [x - MARKER / 2.0, y - MARKER / 2.0, MARKER, MARKER];
            out.push(GraphicItem::Shape { rect, kind: ShapeKind::Ellipse, fill: Some(c.marker_colour(grp, j, i)), stroke: None, stroke_width: 0.0 });
        }
    }
    trendline::draw(out, c, grp, g);
    errbars::draw_scatter(out, grp, g);
}
