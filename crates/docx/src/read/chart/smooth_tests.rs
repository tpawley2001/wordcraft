//! Smoothed series lines (`c:smooth`, ECMA-376 Part 1 §21.2.2.194) on line and scatter charts from
//! Word. Each test draws the same chart straight (`c:smooth val="0"`) and smoothed, and checks the
//! smoothed path against the straight one's vertices: Move to the first point, then one cubic per
//! segment ending at the next point, with controls Pi + (Pi+1 - Pi-1)/6 and Pi+1 - (Pi+2 - Pi)/6
//! (the end points of a run repeat themselves).

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);
const LN: &str =
    r#"<c:spPr><a:ln w="19050"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr><c:marker><c:symbol val="none"/></c:marker>"#;

fn cache(vals: &[Option<f64>]) -> String {
    let pts: String = vals.iter().enumerate().filter_map(|(k, v)| v.map(|v| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#))).collect();
    format!(r#"<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>{pts}</c:numCache>"#, vals.len())
}

fn items(plot: &str) -> Vec<GraphicItem> {
    let x = format!(r#"<c:chartSpace {NS}><c:chart><c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#);
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

/// A line chart with one red series of `vals`; `smooth` is the series' `c:smooth` element (or "").
fn line_chart(vals: &[Option<f64>], smooth: &str) -> Vec<GraphicItem> {
    let n = vals.len();
    let cats: String = (0..n).map(|k| format!(r#"<c:pt idx="{k}"><c:v>c{k}</c:v></c:pt>"#)).collect();
    items(&format!(
        r#"<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/>{LN}<c:cat><c:strRef><c:strCache><c:ptCount val="{n}"/>{cats}</c:strCache></c:strRef></c:cat><c:val><c:numRef>{}</c:numRef></c:val>{smooth}</c:ser><c:marker val="1"/><c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="6"/><c:min val="0"/></c:scaling><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
        cache(vals)
    ))
}

/// A scatter chart (style `lineMarker`, the style Word writes for smoothed series too) with one red series.
fn scatter_chart(xs: &[f64], ys: &[f64], smooth: &str) -> Vec<GraphicItem> {
    let xs: Vec<Option<f64>> = xs.iter().copied().map(Some).collect();
    let ys: Vec<Option<f64>> = ys.iter().copied().map(Some).collect();
    items(&format!(
        r#"<c:scatterChart><c:scatterStyle val="smoothMarker"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/>{LN}<c:xVal><c:numRef>{}</c:numRef></c:xVal><c:yVal><c:numRef>{}</c:numRef></c:yVal>{smooth}</c:ser><c:axId val="1"/><c:axId val="2"/></c:scatterChart><c:valAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/><c:max val="5"/><c:min val="0"/></c:scaling><c:axPos val="b"/><c:crossAx val="2"/></c:valAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="4"/><c:min val="0"/></c:scaling><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
        cache(&xs),
        cache(&ys)
    ))
}

/// All segments of the red-stroked paths, in order.
fn red_segs(items: &[GraphicItem]) -> Vec<PathSeg> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, stroke: Some(c), fill: None, .. } if *c == RED => Some(segs.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The straight runs: each Move starts a new run of vertices.
fn straight_runs(items: &[GraphicItem]) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    for s in red_segs(items) {
        match s {
            PathSeg::Move(x, y) => out.push(vec![(f64::from(x), f64::from(y))]),
            PathSeg::Line(x, y) => out.last_mut().expect("a Line after a Move").push((f64::from(x), f64::from(y))),
            other => panic!("a straight series line has only Move and Line, not {other:?}"),
        }
    }
    out
}

/// The cubic segments Word's smoothing gives for one run of points.
fn expected(run: &[(f64, f64)]) -> Vec<[f64; 6]> {
    let n = run.len();
    let at = |i: isize| run[i.clamp(0, n as isize - 1) as usize];
    (0..n.saturating_sub(1) as isize)
        .map(|i| {
            let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
            [p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0, p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0, p2.0, p2.1]
        })
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

/// Checks the smoothed drawing against the straight one's runs.
fn assert_smoothed(straight: &[GraphicItem], smoothed: &[GraphicItem]) {
    let runs = straight_runs(straight);
    assert!(!runs.is_empty(), "the straight chart draws a red line");
    let segs = red_segs(smoothed);
    let mut k = 0;
    for run in &runs {
        match segs.get(k) {
            Some(PathSeg::Move(x, y)) => {
                assert!(close(f64::from(*x), run[0].0) && close(f64::from(*y), run[0].1), "run starts at {:?}, got {x},{y}", run[0]);
            }
            other => panic!("expected a Move to {:?} at segment {k}, got {other:?}; all: {segs:?}", run[0]),
        }
        k += 1;
        for want in expected(run) {
            match segs.get(k) {
                Some(PathSeg::Cubic(a, b, c, d, e, f)) => {
                    let got = [*a, *b, *c, *d, *e, *f].map(f64::from);
                    assert!(got.iter().zip(&want).all(|(g, w)| close(*g, *w)), "segment {k}: got {got:?}, want {want:?}");
                }
                other => panic!("expected a cubic at segment {k}, got {other:?}; all: {segs:?}"),
            }
            k += 1;
        }
    }
    assert_eq!(k, segs.len(), "no extra segments: {segs:?}");
}

const ZIGZAG: [Option<f64>; 5] = [Some(1.0), Some(4.0), Some(2.0), Some(5.0), Some(3.0)];

#[test]
fn smoothed_line_series_is_a_curve_through_its_points() {
    let straight = line_chart(&ZIGZAG, r#"<c:smooth val="0"/>"#);
    assert_eq!(straight_runs(&straight).first().map(Vec::len), Some(5));
    assert_smoothed(&straight, &line_chart(&ZIGZAG, r#"<c:smooth val="1"/>"#));
}

#[test]
fn smooth_flag_reads_as_a_word_boolean() {
    let straight = line_chart(&ZIGZAG, r#"<c:smooth val="0"/>"#);
    for on in [r#"<c:smooth/>"#, r#"<c:smooth val="true"/>"#, r#"<c:smooth val="1"/>"#] {
        assert_smoothed(&straight, &line_chart(&ZIGZAG, on));
    }
    for off in ["", r#"<c:smooth val="false"/>"#, r#"<c:smooth val="0"/>"#] {
        let segs = red_segs(&line_chart(&ZIGZAG, off));
        assert!(!segs.is_empty() && segs.iter().all(|s| matches!(s, PathSeg::Move(..) | PathSeg::Line(..))), "{off:?}: {segs:?}");
    }
}

#[test]
fn a_missing_point_splits_the_curve_and_each_run_ends_on_itself() {
    let vals = [Some(1.0), Some(4.0), None, Some(2.0), Some(5.0), Some(3.0)];
    let straight = line_chart(&vals, r#"<c:smooth val="0"/>"#);
    let runs = straight_runs(&straight);
    assert_eq!(runs.iter().map(Vec::len).collect::<Vec<_>>(), [2, 3], "the gap splits the line: {runs:?}");
    assert_smoothed(&straight, &line_chart(&vals, r#"<c:smooth val="1"/>"#));
}

#[test]
fn smoothed_scatter_series_is_a_curve_through_its_points() {
    let (xs, ys) = ([0.5, 1.0, 3.0, 4.5], [0.5, 3.5, 1.0, 3.0]);
    let straight = scatter_chart(&xs, &ys, r#"<c:smooth val="0"/>"#);
    assert_eq!(straight_runs(&straight).first().map(Vec::len), Some(4));
    assert_smoothed(&straight, &scatter_chart(&xs, &ys, r#"<c:smooth val="1"/>"#));
}
