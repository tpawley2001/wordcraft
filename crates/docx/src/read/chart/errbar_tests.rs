//! `c:errBars` (ECMA-376 Part 1 §21.2.2.55) drawn over a chart from Word. A red series with the values
//! 2, 4, 5, 8 and blue error bars; the value axis is fixed at 0..14 so nothing is clipped. The red
//! series' own vertices give the data -> point mapping. Mean 4.75, sample standard deviation 2.5,
//! standard error 2.5 / sqrt(4) = 1.25 (python statistics.stdev).

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);
const BLUE: Rgb = Rgb(0, 0, 0xFF);
const YS: [f64; 4] = [2.0, 4.0, 5.0, 8.0];

fn ln(color: &str) -> String {
    format!(r#"<c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:ln></c:spPr>"#)
}

fn num_cache(vals: &[f64]) -> String {
    let pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(r#"<c:numRef><c:f>Sheet1!$B$2:$B$5</c:f><c:numCache><c:ptCount val="{}"/>{pts}</c:numCache></c:numRef>"#, vals.len())
}

fn num_lit(vals: &[f64]) -> String {
    let pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(r#"<c:numLit><c:ptCount val="{}"/>{pts}</c:numLit>"#, vals.len())
}

const SCALING: &str = r#"<c:scaling><c:orientation val="minMax"/><c:max val="14"/><c:min val="0"/></c:scaling>"#;

/// A line chart (categories 1..4) or a scatter chart (x 1..4) whose one series carries `bars`.
fn chart(scatter: bool, bars: &str) -> Vec<GraphicItem> {
    let xs = [1.0, 2.0, 3.0, 4.0];
    let plot = if scatter {
        format!(
            r#"<c:scatterChart><c:scatterStyle val="lineMarker"/><c:ser><c:idx val="0"/><c:order val="0"/>{}<c:marker><c:symbol val="none"/></c:marker>{bars}<c:xVal>{}</c:xVal><c:yVal>{}</c:yVal></c:ser><c:axId val="1"/><c:axId val="2"/></c:scatterChart><c:valAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/><c:max val="5"/><c:min val="0"/></c:scaling><c:axPos val="b"/><c:crossAx val="2"/></c:valAx><c:valAx><c:axId val="2"/>{SCALING}<c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
            ln("FF0000"),
            num_cache(&xs),
            num_cache(&YS)
        )
    } else {
        let cats: String = (1..=4).map(|k| format!(r#"<c:pt idx="{}"><c:v>{k}</c:v></c:pt>"#, k - 1)).collect();
        format!(
            r#"<c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="0"/><c:order val="0"/>{}<c:marker><c:symbol val="none"/></c:marker>{bars}<c:cat><c:strRef><c:strCache><c:ptCount val="4"/>{cats}</c:strCache></c:strRef></c:cat><c:val>{}</c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/>{SCALING}<c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
            ln("FF0000"),
            num_cache(&YS)
        )
    };
    let x = format!(r#"<c:chartSpace {NS}><c:chart><c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#);
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

/// An `c:errBars` element: `body` is errDir/errBarType/errValType/noEndCap/plus/minus/val, then a blue line.
fn bars(body: &str) -> String {
    format!(r#"<c:errBars>{body}{}</c:errBars>"#, ln("0000FF"))
}

/// The vertices of the stroked paths in `color`.
fn vertices(items: &[GraphicItem], color: Rgb) -> Vec<(f64, f64)> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, stroke: Some(c), .. } if *c == color => Some(segs),
            _ => None,
        })
        .flatten()
        .filter_map(|s| match s {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) => Some((f64::from(*x), f64::from(*y))),
            _ => None,
        })
        .collect()
}

/// The red series' points on the page, in order.
fn series(items: &[GraphicItem]) -> Vec<(f64, f64)> {
    let red = vertices(items, RED);
    assert!(red.len() >= 4, "the series is drawn as a red line: {red:?}");
    red
}

/// Page y -> data value, through the red series' first and last points.
fn to_data(items: &[GraphicItem]) -> impl Fn(f64) -> f64 {
    let red = series(items);
    let (p1, p4) = (red[0], red[red.len() - 1]);
    let ay = (p4.1 - p1.1) / (YS[3] - YS[0]);
    move |sy| YS[0] + (sy - p1.1) / ay
}

/// For each point: the data range the blue vertices near its x cover, and whether any vertex sits
/// off the bar's own x (a cap).
fn ranges(items: &[GraphicItem]) -> Vec<(f64, f64, bool)> {
    let f = to_data(items);
    let blue = vertices(items, BLUE);
    series(items)
        .iter()
        .take(4)
        .map(|&(px, _)| {
            let near: Vec<_> = blue.iter().filter(|(x, _)| (x - px).abs() < 4.0).collect();
            assert!(!near.is_empty(), "no error bar at x {px:.1}: {blue:?}");
            let lo = near.iter().map(|p| f(p.1)).fold(f64::INFINITY, f64::min);
            let hi = near.iter().map(|p| f(p.1)).fold(f64::NEG_INFINITY, f64::max);
            let capped = near.iter().any(|(x, _)| (x - px).abs() > 1.0);
            (lo, hi, capped)
        })
        .collect()
}

fn assert_ranges(items: &[GraphicItem], want: [(f64, f64); 4], caps: bool, what: &str) {
    let got = ranges(items);
    for ((lo, hi, capped), (wlo, whi)) in got.iter().zip(want) {
        assert!((lo - wlo).abs() < 0.05 && (hi - whi).abs() < 0.05, "{what}: bar {lo:.3}..{hi:.3}, want {wlo}..{whi}; {got:?}");
        assert_eq!(*capped, caps, "{what}: end caps drawn = {capped}; {got:?}");
    }
}

#[test]
fn no_error_bars_draw_nothing_blue() {
    assert!(vertices(&chart(false, ""), BLUE).is_empty());
}

#[test]
fn a_zero_fixed_value_draws_nothing() {
    let x = bars(r#"<c:errBarType val="both"/><c:errValType val="fixedVal"/><c:val val="0"/>"#);
    assert!(vertices(&chart(false, &x), BLUE).is_empty());
}

#[test]
fn fixed_value_both_ways_with_caps() {
    let x = bars(r#"<c:errDir val="y"/><c:errBarType val="both"/><c:errValType val="fixedVal"/><c:val val="1"/>"#);
    assert_ranges(&chart(false, &x), YS.map(|v| (v - 1.0, v + 1.0)), true, "fixed 1");
}

#[test]
fn fixed_value_without_end_caps() {
    let x = bars(r#"<c:errBarType val="both"/><c:errValType val="fixedVal"/><c:noEndCap val="1"/><c:val val="1"/>"#);
    assert_ranges(&chart(false, &x), YS.map(|v| (v - 1.0, v + 1.0)), false, "noEndCap");
}

#[test]
fn percentage_plus_only() {
    let x = bars(r#"<c:errBarType val="plus"/><c:errValType val="percentage"/><c:val val="50"/>"#);
    assert_ranges(&chart(false, &x), YS.map(|v| (v, 1.5 * v)), true, "50% plus");
}

#[test]
fn standard_error_minus_only() {
    let x = bars(r#"<c:errBarType val="minus"/><c:errValType val="stdErr"/>"#);
    assert_ranges(&chart(false, &x), YS.map(|v| (v - 1.25, v)), true, "stdErr minus");
}

#[test]
fn standard_deviation_bars_sit_about_the_series_mean() {
    let x = bars(r#"<c:errBarType val="both"/><c:errValType val="stdDev"/><c:val val="1"/>"#);
    assert_ranges(&chart(false, &x), [(2.25, 7.25); 4], true, "stdDev 1");
}

#[test]
fn custom_plus_and_minus_values() {
    let x = bars(&format!(
        r#"<c:errBarType val="both"/><c:errValType val="cust"/><c:plus>{}</c:plus><c:minus>{}</c:minus>"#,
        num_lit(&[1.0, 2.0, 3.0, 4.0]),
        num_lit(&[0.5; 4])
    ));
    assert_ranges(&chart(false, &x), [(1.5, 3.0), (3.5, 6.0), (4.5, 8.0), (7.5, 12.0)], true, "custom");
}

#[test]
fn scatter_x_error_bars_run_horizontally() {
    let x = bars(r#"<c:errDir val="x"/><c:errBarType val="both"/><c:errValType val="fixedVal"/><c:noEndCap val="1"/><c:val val="0.5"/>"#);
    let items = chart(true, &x);
    let red = series(&items);
    let ax = (red[3].0 - red[0].0) / 3.0;
    let blue = vertices(&items, BLUE);
    for (k, &(px, py)) in red.iter().take(4).enumerate() {
        let near: Vec<_> = blue.iter().filter(|(_, y)| (y - py).abs() < 0.5).collect();
        assert!(!near.is_empty(), "point {k}: no horizontal bar at y {py:.1}: {blue:?}");
        let lo = near.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let hi = near.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        assert!((lo - (px - 0.5 * ax)).abs() < 0.5 && (hi - (px + 0.5 * ax)).abs() < 0.5, "point {k}: {lo:.1}..{hi:.1} around {px:.1}");
    }
}
