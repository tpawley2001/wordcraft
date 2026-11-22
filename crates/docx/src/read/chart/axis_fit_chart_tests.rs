//! The automatic value-axis step fitted to the drawn plot (see `axis_fit_tests` for the rule):
//! whole charts, with the plot's size read back from where the tick labels are drawn. Expected
//! axes measured in Word's PDFs of real charts with 9 pt tick labels.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

/// A series over the categories A, B, C with `vals`.
fn ser(i: usize, vals: &[f64]) -> String {
    let cats: String = ["A", "B", "C"].iter().enumerate().map(|(k, c)| format!(r#"<c:pt idx="{k}"><c:v>{c}</c:v></c:pt>"#)).collect();
    let pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(
        r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:cat><c:strRef><c:strCache><c:ptCount val="3"/>{cats}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>{pts}</c:numCache></c:numRef></c:val></c:ser>"#,
        vals.len()
    )
}

fn draw(plot: &str, w: f32, h: f32) -> Vec<GraphicItem> {
    let x = format!(r#"<c:chartSpace {NS}><c:chart><c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#);
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, w, h)
}

/// A bar chart (`dir` "col" or "bar") of grouping `grouping` with `series`.
fn bars(dir: &str, grouping: &str, series: &str) -> String {
    let overlap = if grouping == "clustered" { "" } else { r#"<c:overlap val="100"/>"# };
    format!(
        r#"<c:barChart><c:barDir val="{dir}"/><c:grouping val="{grouping}"/>{series}{overlap}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:crossAx val="1"/></c:valAx>"#
    )
}

/// The numeric tick labels: text and the centre of its box (x, y).
fn ticks(items: &[GraphicItem]) -> Vec<(String, f32, f32)> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Text { text, rect, .. } if text.starts_with(|c: char| c.is_ascii_digit()) => {
                Some((text.clone(), rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0))
            }
            _ => None,
        })
        .collect()
}

/// The tick values (labels read as numbers, "%" as hundredths).
fn values(t: &[(String, f32, f32)]) -> Vec<f64> {
    t.iter()
        .map(|(s, ..)| match s.strip_suffix('%') {
            Some(p) => p.parse::<f64>().unwrap_or(f64::NAN) / 100.0,
            None => s.parse().unwrap_or(f64::NAN),
        })
        .collect()
}

/// Whether the ticks are `lo`, `lo + step` … `hi`.
fn steps(t: &[(String, f32, f32)], lo: f64, hi: f64, step: f64) -> bool {
    let v = values(t);
    let n = ((hi - lo) / step).round() as usize;
    v.len() == n + 1 && v.iter().enumerate().all(|(k, x)| (x - (lo + k as f64 * step)).abs() < 1e-9)
}

/// The distance between the first and last tick labels along x (`across`) or y.
fn spread(t: &[(String, f32, f32)], across: bool) -> f32 {
    let at = |p: &(String, f32, f32)| if across { p.1 } else { p.2 };
    match (t.first(), t.last()) {
        (Some(a), Some(b)) => (at(b) - at(a)).abs(),
        _ => 0.0,
    }
}

#[test]
fn a_169_pt_tall_column_chart_steps_by_half_for_data_up_to_4_5() {
    let t = ticks(&draw(&bars("col", "clustered", &ser(0, &[1.5, 4.5, 3.0])), 300.0, 202.6));
    let h = spread(&t, false);
    assert!((h - 169.0).abs() < 1.0, "the plot is about 169 pt tall: {h}");
    assert!(steps(&t, 0.0, 5.0, 0.5), "0..5 by 0.5: {t:?}");
    // A short plot of the same chart gets coarser steps.
    let short = ticks(&draw(&bars("col", "clustered", &ser(0, &[1.5, 4.5, 3.0])), 300.0, 100.0));
    assert!(values(&short).len() < t.len() && steps(&short, 0.0, 6.0, 2.0), "0..6 by 2: {short:?}");
}

/// A bar chart across, drawn so the value axis is about 364.5 pt wide.
fn across(grouping: &str, series: &str) -> Vec<(String, f32, f32)> {
    let t = ticks(&draw(&bars("bar", grouping, series), 385.45, 220.0));
    let w = spread(&t, true);
    assert!((w - 364.5).abs() < 2.0, "the plot is about 364.5 pt wide: {w}");
    t
}

#[test]
fn bars_across_clustered_up_to_5_step_by_one() {
    let t = across("clustered", &ser(0, &[2.0, 5.0, 3.0]));
    assert!(steps(&t, 0.0, 6.0, 1.0), "0..6 by 1: {t:?}");
}

#[test]
fn bars_across_stacked_to_12_3_step_by_two() {
    let t = across("stacked", &format!("{}{}", ser(0, &[5.0, 3.0, 1.0]), ser(1, &[7.3, 2.0, 1.0])));
    assert!(steps(&t, 0.0, 14.0, 2.0), "0..14 by 2: {t:?}");
}

#[test]
fn bars_across_100_percent_step_by_ten_percent() {
    let t = across("percentStacked", &format!("{}{}", ser(0, &[5.0, 3.0, 1.0]), ser(1, &[7.3, 2.0, 1.0])));
    assert!(steps(&t, 0.0, 1.0, 0.1), "0..100% by 10%: {t:?}");
}

#[test]
fn a_scatter_fits_both_axes_to_the_plot() {
    let nums = |v: &[f64]| {
        let pts: String = v.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
        format!(r#"<c:numRef><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>{pts}</c:numCache></c:numRef>"#, v.len())
    };
    let plot = format!(
        r#"<c:scatterChart><c:scatterStyle val="lineMarker"/><c:ser><c:idx val="0"/><c:order val="0"/><c:xVal>{}</c:xVal><c:yVal>{}</c:yVal></c:ser><c:axId val="1"/><c:axId val="2"/></c:scatterChart><c:valAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:valAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
        nums(&[0.7, 1.8, 2.6]),
        nums(&[2.7, 3.2, 0.8])
    );
    let t = ticks(&draw(&plot, 425.0, 225.0));
    // The x labels share the lowest row, under the plot; the rest label y.
    let low = t.iter().map(|p| p.2).fold(f32::NEG_INFINITY, f32::max);
    let (x, y): (Vec<_>, Vec<_>) = t.into_iter().partition(|p| (p.2 - low).abs() < 0.5);
    let (hy, wx) = (spread(&y, false), spread(&x, true));
    assert!((hy - 191.7).abs() < 2.0 && (wx - 392.6).abs() < 2.0, "plot about 392.6 x 191.7: {wx} x {hy}");
    assert!(steps(&x, 0.0, 3.0, 0.5), "x 0..3 by 0.5: {x:?}");
    assert!(steps(&y, 0.0, 3.5, 0.5), "y 0..3.5 by 0.5: {y:?}");
}
