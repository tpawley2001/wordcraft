//! A value axis with `c:scaling/c:logBase` (ECMA-376 Part 1 §21.2.2.95) and `c:dispUnits`
//! (§21.2.2.46) on a chart from Word. A line chart with one red series; the tests read the red
//! series' vertices and the axis' tick-label texts.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);

/// A line chart of `vals`; `scaling` goes inside the value axis' `c:scaling`, `extra` after its `c:crossAx`.
fn chart(vals: &[f64], scaling: &str, extra: &str) -> Vec<GraphicItem> {
    let n = vals.len();
    let cats: String = (0..n).map(|k| format!(r#"<c:pt idx="{k}"><c:v>c{k}</c:v></c:pt>"#)).collect();
    let pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    let plot = format!(
        r#"<c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="0"/><c:order val="0"/><c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr><c:marker><c:symbol val="none"/></c:marker><c:cat><c:strRef><c:strCache><c:ptCount val="{n}"/>{cats}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="{n}"/>{pts}</c:numCache></c:numRef></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling>{scaling}<c:orientation val="minMax"/></c:scaling><c:axPos val="l"/><c:numFmt formatCode="General" sourceLinked="0"/><c:tickLblPos val="nextTo"/><c:crossAx val="1"/>{extra}</c:valAx>"#
    );
    let x = format!(r#"<c:chartSpace {NS}><c:chart><c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#);
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

fn red(items: &[GraphicItem]) -> Vec<(f64, f64)> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, stroke: Some(c), .. } if *c == RED => Some(segs),
            _ => None,
        })
        .flatten()
        .filter_map(|s| match s {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) => Some((f64::from(*x), f64::from(*y))),
            _ => None,
        })
        .collect()
}

fn texts(items: &[GraphicItem]) -> Vec<String> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// The texts that read as numbers (the value axis' tick labels; categories are c0, c1...).
fn numbers(items: &[GraphicItem]) -> Vec<f64> {
    texts(items).iter().filter_map(|t| t.replace(',', "").parse::<f64>().ok()).collect()
}

fn assert_even(items: &[GraphicItem], what: &str) {
    let ys: Vec<f64> = red(items).iter().map(|p| p.1).collect();
    assert!(ys.len() >= 3, "{what}: series drawn: {ys:?}");
    let d0 = ys[1] - ys[0];
    assert!(d0.abs() > 5.0, "{what}: points apart: {ys:?}");
    for w in ys.windows(2) {
        assert!(((w[1] - w[0]) - d0).abs() < 0.5, "{what}: a log axis spaces 1, b, b², b³ evenly: {ys:?}");
    }
}

fn has(items: &[GraphicItem], want: &[f64], what: &str) {
    let got = numbers(items);
    for w in want {
        assert!(got.iter().any(|g| (g - w).abs() < 1e-9), "{what}: no tick label {w}; labels {got:?}");
    }
}

#[test]
fn base_ten_log_axis_spaces_decades_evenly() {
    let items = chart(&[1.0, 10.0, 100.0, 1000.0], r#"<c:logBase val="10"/>"#, "");
    assert_even(&items, "log10");
    has(&items, &[1.0, 10.0, 100.0, 1000.0], "log10");
    assert!(!numbers(&items).iter().any(|v| (*v - 500.0).abs() < 1e-9), "no linear 500 label: {:?}", numbers(&items));
}

#[test]
fn base_two_log_axis() {
    let items = chart(&[1.0, 2.0, 4.0, 8.0], r#"<c:logBase val="2"/>"#, "");
    assert_even(&items, "log2");
    has(&items, &[1.0, 2.0, 4.0, 8.0], "log2");
}

#[test]
fn log_axis_bounds_round_out_to_powers() {
    let items = chart(&[3.0, 450.0], r#"<c:logBase val="10"/>"#, "");
    has(&items, &[1.0, 10.0, 100.0, 1000.0], "3..450");
    let got = numbers(&items);
    assert!(got.iter().all(|v| *v >= 1.0 - 1e-9 && *v <= 1000.0 + 1e-9), "bounds 1..1000: {got:?}");
}

#[test]
fn a_zero_on_a_log_axis_is_skipped() {
    let items = chart(&[0.0, 10.0, 100.0], r#"<c:logBase val="10"/>"#, "");
    let pts = red(&items);
    assert_eq!(pts.len(), 2, "the 0 point cannot be plotted on a log axis: {pts:?}");
    assert!(pts.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
}

#[test]
fn a_log_base_out_of_range_reads_as_linear() {
    let items = chart(&[1.0, 10.0, 100.0, 1000.0], r#"<c:logBase val="1"/>"#, "");
    let ys: Vec<f64> = red(&items).iter().map(|p| p.1).collect();
    assert!(((ys[1] - ys[0]) - (ys[3] - ys[2])).abs() > 5.0, "linear: {ys:?}");
}

#[test]
fn thousands_display_unit_with_its_label() {
    let items = chart(&[1000.0, 2000.0, 3000.0, 4000.0], "", r#"<c:dispUnits><c:builtInUnit val="thousands"/><c:dispUnitsLbl/></c:dispUnits>"#);
    has(&items, &[1.0, 2.0, 3.0, 4.0], "thousands");
    assert!(numbers(&items).iter().all(|v| *v < 100.0), "labels divided by 1000: {:?}", numbers(&items));
    assert!(texts(&items).iter().any(|t| t == "Thousands"), "a Thousands label: {:?}", texts(&items));
}

#[test]
fn millions_without_a_display_unit_label() {
    let items = chart(&[2e6, 4e6], "", r#"<c:dispUnits><c:builtInUnit val="millions"/></c:dispUnits>"#);
    has(&items, &[2.0, 4.0], "millions");
    assert!(numbers(&items).iter().all(|v| *v < 100.0), "labels divided by 1e6: {:?}", numbers(&items));
    assert!(!texts(&items).iter().any(|t| t == "Millions"), "no label without c:dispUnitsLbl: {:?}", texts(&items));
}

#[test]
fn custom_display_unit_divides_the_labels() {
    let items = chart(&[500.0, 1000.0], "", r#"<c:dispUnits><c:custUnit val="250"/></c:dispUnits>"#);
    let got = numbers(&items);
    let top = got.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    assert!((4.0..=4.8 + 1e-9).contains(&top), "the top label is the axis max (1000..1200) / 250: {got:?}");
}
