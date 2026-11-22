//! Error bars (`c:errBars`, ECMA-376 Part 1 §21.2.2.55): a line through each point of a series
//! from its value less the minus amount to its value plus the plus amount, with an end cap at
//! each drawn end, in their own line style over the series. The amount is a fixed value, a
//! percentage of the point's value, the series' standard error or a multiple of its standard
//! deviation (drawn about the series' mean), or the file's own per-point values.

use std::collections::HashMap;

use super::model::{Group, Grouping, Kind, Series};
use super::parse::numbers;
use super::plot::{BarRect, Frame};
use super::{El, GraphicItem, MAX_POINTS, PathSeg, Rgb, fill_colour, measure};

/// Most error bars read from one series (scatter series have one for x and one for y).
const MAX_ERR_BARS: usize = 2;
/// Length of an end cap, points (7.5 px at 96 dpi).
const CAP: f64 = 5.625;
/// Default line width, points.
const WIDTH: f32 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dir {
    X,
    Y,
}

/// Which side of the point the bar covers (`c:errBarType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ends {
    Both,
    Plus,
    Minus,
}

/// How the amount is found (`c:errValType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Amount {
    Fixed,
    Percent,
    StdDev,
    StdErr,
    Custom,
}

/// One `c:errBars` of a series.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ErrBars {
    pub(super) dir: Dir,
    pub(super) ends: Ends,
    pub(super) amount: Amount,
    /// `c:val`: the fixed value, the percentage or the number of standard deviations.
    pub(super) val: f64,
    /// Per-point amounts of custom error bars (`c:plus`, `c:minus`).
    pub(super) plus: Vec<Option<f64>>,
    pub(super) minus: Vec<Option<f64>>,
    /// End caps drawn (`c:noEndCap` not set).
    pub(super) caps: bool,
    pub(super) color: Rgb,
    pub(super) width: f32,
    /// `a:ln/a:noFill`: not drawn.
    pub(super) hidden: bool,
}

/// The error bars of a `c:ser` (at most [`MAX_ERR_BARS`]); unknown types are skipped.
pub(super) fn parse(ser: &El, theme: &[Rgb]) -> Vec<ErrBars> {
    ser.children("c:errBars").filter_map(|e| parse_one(e, theme)).take(MAX_ERR_BARS).collect()
}

fn parse_one(e: &El, theme: &[Rgb]) -> Option<ErrBars> {
    let val = |name: &str| e.child(name).and_then(|c| c.attr("val")).map(str::trim);
    let dir = match val("c:errDir") {
        Some("x") => Dir::X,
        Some("y") | None => Dir::Y,
        Some(_) => return None,
    };
    let ends = match val("c:errBarType").unwrap_or("both") {
        "both" => Ends::Both,
        "plus" => Ends::Plus,
        "minus" => Ends::Minus,
        _ => return None,
    };
    let amount = match val("c:errValType").unwrap_or("fixedVal") {
        "fixedVal" => Amount::Fixed,
        "percentage" => Amount::Percent,
        "stdDev" => Amount::StdDev,
        "stdErr" => Amount::StdErr,
        "cust" => Amount::Custom,
        _ => return None,
    };
    let default = if amount == Amount::StdDev { 1.0 } else { 0.0 };
    let v = val("c:val").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).map_or(default, f64::abs);
    let caps = !matches!(val("c:noEndCap"), Some("1" | "true"));
    let custom = |name: &str| if amount == Amount::Custom { numbers(e.child(name), MAX_POINTS).0 } else { Vec::new() };
    let ln = e.child("c:spPr").and_then(|p| p.child("a:ln"));
    let color = ln.and_then(|l| fill_colour(l, theme)).unwrap_or(Rgb::BLACK);
    let width = ln.and_then(|l| l.attr("w")).and_then(|w| measure(w, 12_700.0)).map_or(WIDTH, |w| w.clamp(0.0, 20.0));
    Some(ErrBars {
        dir,
        ends,
        amount,
        val: v,
        plus: custom("c:plus"),
        minus: custom("c:minus"),
        caps,
        color,
        width,
        hidden: ln.is_some_and(|l| l.child("a:noFill").is_some()),
    })
}

/// Mean and sample standard deviation of the finite values; `None` for fewer than 2.
fn stats(vals: &[Option<f64>]) -> Option<(f64, f64, usize)> {
    let v: Vec<f64> = vals.iter().flatten().copied().filter(|v| v.is_finite()).collect();
    if v.len() < 2 {
        return None;
    }
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let s = (v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0)).sqrt();
    (mean.is_finite() && s.is_finite()).then_some((mean, s, v.len()))
}

/// For each point: the data range of its bar as (low end, centre, high end), or `None` when it
/// has no bar. `vals` are the point's own values (they give the statistics and percentages),
/// `centres` where each bar is centred (a stacked point's top).
pub(super) fn spans(e: &ErrBars, vals: &[Option<f64>], centres: &[Option<f64>]) -> Vec<Option<(f64, f64, f64)>> {
    let st = stats(vals);
    vals.iter()
        .zip(centres)
        .enumerate()
        .take(MAX_POINTS)
        .map(|(i, (v, c))| {
            let v = (*v).filter(|v| v.is_finite())?;
            let c = (*c).filter(|c| c.is_finite())?;
            let (centre, plus, minus) = match e.amount {
                Amount::Fixed => (c, e.val, e.val),
                Amount::Percent => {
                    let a = v.abs() * e.val / 100.0;
                    (c, a, a)
                }
                Amount::StdErr => {
                    let (_, s, n) = st?;
                    let a = s / (n as f64).sqrt();
                    (c, a, a)
                }
                Amount::StdDev => {
                    let (mean, s, _) = st?;
                    (mean, e.val * s, e.val * s)
                }
                Amount::Custom => {
                    let at = |a: &[Option<f64>]| a.get(i).copied().flatten().filter(|v| v.is_finite()).unwrap_or(0.0);
                    (c, at(&e.plus), at(&e.minus))
                }
            };
            let plus = if e.ends == Ends::Minus { 0.0 } else { plus };
            let minus = if e.ends == Ends::Plus { 0.0 } else { minus };
            let (lo, hi) = (centre - minus, centre + plus);
            (lo.is_finite() && hi.is_finite() && (plus != 0.0 || minus != 0.0)).then_some((lo, centre, hi))
        })
        .collect()
}

/// Where each point of the series of a bar, line or area chart type is centred: its value, or in
/// a stacked type the top of its stack (bars stack positive and negative values apart). By
/// series index.
fn stack_tops(grp: &Group, n: usize) -> Vec<Vec<Option<f64>>> {
    let (mut pos, mut neg) = (vec![0.0f64; n], vec![0.0f64; n]);
    grp.series
        .iter()
        .map(|s| {
            (0..n)
                .map(|i| {
                    let v = s.values.get(i).copied().flatten();
                    if !grp.stacked() {
                        return v;
                    }
                    let into = if grp.kind == Kind::Bar && v.is_some_and(|v| v < 0.0) { neg.get_mut(i) } else { pos.get_mut(i) };
                    let t = into?;
                    *t += v.unwrap_or(0.0);
                    // An area's missing point sits on the stack below it, a bar's or line's has none.
                    if v.is_some() || grp.kind == Kind::Area { Some(*t) } else { None }
                })
                .collect()
        })
        .collect()
}

/// Draws the error bars of a flat bar, line or area chart type (none in 100% stacked types).
/// `rects` are a bar chart type's bars, whose middles the bars go through.
pub(super) fn draw_categories(out: &mut Vec<GraphicItem>, grp: &Group, g: &Frame, rects: &[BarRect]) {
    if grp.depth.is_some() || grp.grouping == Grouping::Percent || grp.series.iter().all(|s| s.err_bars.is_empty()) {
        return;
    }
    let mids: HashMap<(usize, usize), f64> =
        rects.iter().map(|b| (b.at, f64::from(if g.horiz { (b.y0 + b.y1) / 2.0 } else { (b.x0 + b.x1) / 2.0 }))).collect();
    let tops = stack_tops(grp, g.n);
    for (j, (s, centres)) in grp.series.iter().zip(&tops).enumerate() {
        let vals: Vec<Option<f64>> = (0..g.n).map(|i| s.values.get(i).copied().flatten()).collect();
        for e in s.err_bars.iter().filter(|e| e.dir == Dir::Y && !e.hidden) {
            for (i, span) in spans(e, &vals, centres).into_iter().enumerate() {
                let Some((lo, _, hi)) = span else { continue };
                let across = if grp.kind == Kind::Bar { mids.get(&(j, i)).copied() } else { Some(f64::from(g.cat_x(i))) };
                let (Some(across), Some(a), Some(b)) = (across, along(g, lo), along(g, hi)) else { continue };
                let (pa, pb) = if g.horiz { ((a, across), (b, across)) } else { ((across, a), (across, b)) };
                bar(out, g, e, pa, pb);
            }
        }
    }
}

/// A value's place along the value direction, not clamped to the plot.
fn along(g: &Frame, v: f64) -> Option<f64> {
    let (x, y) = g.point_at(1.0, v, false)?;
    Some(if g.horiz { x } else { y })
}

/// Draws the error bars of a scatter chart type: y bars up and down, x bars across.
pub(super) fn draw_scatter(out: &mut Vec<GraphicItem>, grp: &Group, g: &Frame) {
    for s in grp.series.iter().filter(|s| !s.err_bars.is_empty()) {
        let (xs, ys) = scatter_points(s);
        for e in s.err_bars.iter().filter(|e| !e.hidden) {
            let own = if e.dir == Dir::X { &xs } else { &ys };
            for (k, span) in spans(e, own, own).into_iter().enumerate() {
                let (Some((lo, _, hi)), Some(Some(x)), Some(Some(y))) = (span, xs.get(k), ys.get(k)) else { continue };
                let ends = if e.dir == Dir::X {
                    (g.point_at(lo, *y, true), g.point_at(hi, *y, true))
                } else {
                    (g.point_at(*x, lo, true), g.point_at(*x, hi, true))
                };
                if let (Some(pa), Some(pb)) = ends {
                    bar(out, g, e, pa, pb);
                }
            }
        }
    }
}

/// The x and y values of a scatter series' points that have both.
fn scatter_points(s: &Series) -> (Vec<Option<f64>>, Vec<Option<f64>>) {
    s.xs.iter().zip(&s.values).map(|(x, y)| if x.is_some() && y.is_some() { (*x, *y) } else { (None, None) }).unzip()
}

/// One error bar from `a` (its low end) to `b` (its high end), both on one horizontal or vertical
/// line, clipped to the plot, with caps at the drawn ends that aren't cut off.
fn bar(out: &mut Vec<GraphicItem>, g: &Frame, e: &ErrBars, a: (f64, f64), b: (f64, f64)) {
    let p = g.plot;
    let (x0, y0, x1, y1) = (f64::from(p.x), f64::from(p.y), f64::from(p.right()), f64::from(p.bottom()));
    let vertical = (a.0 - b.0).abs() < 1e-9;
    // The fixed coordinate must be inside the plot; the running one is clamped to it.
    let (fixed, lo, hi) = if vertical { (a.0, y0, y1) } else { (a.1, x0, x1) };
    let (flo, fhi) = if vertical { (x0, x1) } else { (y0, y1) };
    if !(fixed >= flo - 1e-6 && fixed <= fhi + 1e-6) {
        return;
    }
    let run = |q: (f64, f64)| if vertical { q.1 } else { q.0 };
    let (ra, rb) = (run(a), run(b));
    let (ca, cb) = (ra.clamp(lo, hi), rb.clamp(lo, hi));
    if (ca - cb).abs() < 1e-9 && (ra - rb).abs() > 1e-9 {
        // Wholly outside the plot.
        return;
    }
    let pt = |r: f64, off: f64| -> (f32, f32) { if vertical { ((fixed + off) as f32, r as f32) } else { (r as f32, (fixed + off) as f32) } };
    let mut segs = Vec::with_capacity(6);
    let (m, l) = (pt(ca, 0.0), pt(cb, 0.0));
    segs.push(PathSeg::Move(m.0, m.1));
    segs.push(PathSeg::Line(l.0, l.1));
    if e.caps {
        let low = e.ends != Ends::Plus && (ca - ra).abs() < 1e-9;
        let high = e.ends != Ends::Minus && (cb - rb).abs() < 1e-9;
        for (draw, r) in [(low, ca), (high, cb)] {
            if draw {
                let (s, t) = (pt(r, -CAP / 2.0), pt(r, CAP / 2.0));
                segs.push(PathSeg::Move(s.0, s.1));
                segs.push(PathSeg::Line(t.0, t.1));
            }
        }
    }
    out.push(GraphicItem::Path { segs, fill: None, stroke: Some(e.color), stroke_width: e.width });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(amount: Amount, ends: Ends, val: f64) -> ErrBars {
        ErrBars { dir: Dir::Y, ends, amount, val, plus: Vec::new(), minus: Vec::new(), caps: true, color: Rgb::BLACK, width: WIDTH, hidden: false }
    }

    #[test]
    fn hostile_values_draw_no_bar() {
        let vals = [Some(f64::NAN), Some(f64::INFINITY), None, Some(1e308), Some(-1e308)];
        for amount in [Amount::Fixed, Amount::Percent, Amount::StdDev, Amount::StdErr, Amount::Custom] {
            let s = spans(&bars(amount, Ends::Both, 1e308), &vals, &vals);
            assert!(s.iter().all(|s| s.is_none_or(|(lo, c, hi)| lo.is_finite() && c.is_finite() && hi.is_finite())), "{amount:?}: {s:?}");
            assert!(s.iter().take(3).all(Option::is_none), "{amount:?}: {s:?}");
        }
    }

    #[test]
    fn parse_skips_unknown_types_and_caps_the_count() {
        let x = format!(
            r#"<c:ser xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:errBars><c:errValType val="bogus"/></c:errBars>{}</c:ser>"#,
            r#"<c:errBars><c:val val="NaN"/></c:errBars>"#.repeat(5)
        );
        let ser = crate::xml::parse(x.as_bytes()).unwrap();
        let e = parse(&ser, &[]);
        assert_eq!(e.len(), MAX_ERR_BARS);
        assert_eq!((e[0].amount, e[0].ends, e[0].dir, e[0].val, e[0].caps), (Amount::Fixed, Ends::Both, Dir::Y, 0.0, true));
    }

    /// A clustered column (or bar, `horizontal`) chart of red bars 2, 4, 5, 8 with blue fixed error
    /// bars of 1, value axis 0..14: (red bar rects, blue vertices).
    fn bar_chart(horizontal: bool) -> (Vec<[f32; 4]>, Vec<(f32, f32)>) {
        let dir = if horizontal { "bar" } else { "col" };
        let pts: String = [2, 4, 5, 8].iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
        let ln = |c: &str| {
            format!(
                r#"<c:spPr><a:solidFill><a:srgbClr val="{c}"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="{c}"/></a:solidFill></a:ln></c:spPr>"#
            )
        };
        let x = format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:barChart><c:barDir val="{dir}"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/>{}<c:errBars><c:errValType val="fixedVal"/><c:val val="1"/>{}</c:errBars><c:val><c:numLit><c:ptCount val="4"/>{pts}</c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="14"/><c:min val="0"/></c:scaling><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#,
            ln("FF0000"),
            ln("0000FF")
        );
        let items = super::super::chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &[], 400.0, 300.0);
        let mut rects = Vec::new();
        let mut blue = Vec::new();
        for it in &items {
            match it {
                GraphicItem::Path { segs, fill: Some(Rgb(0xFF, 0, 0)), .. } => {
                    let v: Vec<(f32, f32)> =
                        segs.iter().filter_map(|s| if let PathSeg::Move(x, y) | PathSeg::Line(x, y) = s { Some((*x, *y)) } else { None }).collect();
                    let (x0, x1) = (v.iter().map(|p| p.0).fold(f32::MAX, f32::min), v.iter().map(|p| p.0).fold(f32::MIN, f32::max));
                    let (y0, y1) = (v.iter().map(|p| p.1).fold(f32::MAX, f32::min), v.iter().map(|p| p.1).fold(f32::MIN, f32::max));
                    rects.push([x0, y0, x1, y1]);
                }
                GraphicItem::Path { segs, stroke: Some(Rgb(0, 0, 0xFF)), .. } => {
                    blue.extend(segs.iter().filter_map(|s| if let PathSeg::Move(x, y) | PathSeg::Line(x, y) = s { Some((*x, *y)) } else { None }));
                }
                _ => {}
            }
        }
        (rects, blue)
    }

    #[test]
    fn column_error_bars_run_through_the_bar_middle_and_bar_ones_across() {
        for horizontal in [false, true] {
            let (rects, blue) = bar_chart(horizontal);
            assert_eq!(rects.len(), 4, "{rects:?}");
            for (k, r) in rects.iter().enumerate() {
                let v = [2.0f32, 4.0, 5.0, 8.0][k];
                // The value end of the bar and the length of one data unit along the value axis.
                let (end, unit, mid) =
                    if horizontal { (r[2], (r[2] - r[0]) / v, (r[1] + r[3]) / 2.0) } else { (r[1], (r[1] - r[3]) / v, (r[0] + r[2]) / 2.0) };
                let near: Vec<f32> = blue
                    .iter()
                    .filter(|p| (if horizontal { p.1 } else { p.0 } - mid).abs() < 0.5)
                    .map(|p| if horizontal { p.0 } else { p.1 })
                    .collect();
                assert!(!near.is_empty(), "horizontal {horizontal}, bar {k}: no error bar through its middle: {blue:?}");
                let lo = near.iter().copied().fold(f32::MAX, f32::min);
                let hi = near.iter().copied().fold(f32::MIN, f32::max);
                let (a, b) = (end - unit, end + unit);
                assert!((lo - a.min(b)).abs() < 0.5 && (hi - a.max(b)).abs() < 0.5, "horizontal {horizontal}, bar {k}: {lo}..{hi}, want {a}..{b}");
            }
        }
    }
}
