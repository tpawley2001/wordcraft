//! Empty cells (`c:dispBlanksAs`, ECMA-376 Part 1 §21.2.2.42) in line and scatter charts from Word: a red
//! series 2, (empty), 6, 8 drawn as a gap, spanned, or at zero, with each chart type's default when the
//! file asks for a method that type does not support.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);

/// Values 2, -, 6, 8: idx 1 is missing from the cache.
fn cache() -> String {
    r#"<c:numRef><c:numCache><c:ptCount val="4"/><c:pt idx="0"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>6</c:v></c:pt><c:pt idx="3"><c:v>8</c:v></c:pt></c:numCache></c:numRef>"#.to_string()
}

const LN: &str =
    r#"<c:spPr><a:ln w="19050"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr><c:marker><c:symbol val="none"/></c:marker>"#;

fn draw(plot: &str, blanks: &str) -> Vec<GraphicItem> {
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea>{plot}</c:plotArea><c:plotVisOnly val="1"/>{blanks}</c:chart></c:chartSpace>"#
    );
    let space = crate::xml::parse(x.as_bytes()).unwrap();
    chart_items(&space, &THEME_COLORS, 400.0, 300.0)
}

fn line(grouping: &str, blanks: &str) -> Vec<GraphicItem> {
    let cats: String = (0..4).map(|k| format!(r#"<c:pt idx="{k}"><c:v>k{k}</c:v></c:pt>"#)).collect();
    draw(
        &format!(
            r#"<c:lineChart><c:grouping val="{grouping}"/><c:ser><c:idx val="0"/><c:order val="0"/>{LN}<c:cat><c:strRef><c:strCache><c:ptCount val="4"/>{cats}</c:strCache></c:strRef></c:cat><c:val>{}</c:val></c:ser><c:marker val="1"/><c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="10"/><c:min val="0"/></c:scaling><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
            cache()
        ),
        blanks,
    )
}

fn scatter(blanks: &str) -> Vec<GraphicItem> {
    let xs = r#"<c:numRef><c:numCache><c:ptCount val="4"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt><c:pt idx="3"><c:v>4</c:v></c:pt></c:numCache></c:numRef>"#;
    draw(
        &format!(
            r#"<c:scatterChart><c:scatterStyle val="lineMarker"/><c:ser><c:idx val="0"/><c:order val="0"/>{LN}<c:xVal>{xs}</c:xVal><c:yVal>{}</c:yVal></c:ser><c:axId val="1"/><c:axId val="2"/></c:scatterChart><c:valAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:valAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="10"/><c:min val="0"/></c:scaling><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
            cache()
        ),
        blanks,
    )
}

/// The red series as runs of joined vertices (a `Move` starts a new run; runs of one vertex are dropped).
fn runs(items: &[GraphicItem]) -> Vec<Vec<(f32, f32)>> {
    let mut out = Vec::new();
    for it in items {
        if let GraphicItem::Path { segs, fill: None, stroke: Some(c), .. } = it {
            if *c != RED {
                continue;
            }
            let mut cur: Vec<(f32, f32)> = Vec::new();
            for s in segs {
                match s {
                    PathSeg::Move(x, y) => {
                        if cur.len() > 1 {
                            out.push(std::mem::take(&mut cur));
                        }
                        cur = vec![(*x, *y)];
                    }
                    PathSeg::Line(x, y) => cur.push((*x, *y)),
                    _ => {}
                }
            }
            if cur.len() > 1 {
                out.push(cur);
            }
        }
    }
    out
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

const GAP: &str = r#"<c:dispBlanksAs val="gap"/>"#;
const SPAN: &str = r#"<c:dispBlanksAs val="span"/>"#;
const ZERO: &str = r#"<c:dispBlanksAs val="zero"/>"#;

/// Gap: only 6 -> 8 is joined; 2 has no neighbour, so no line touches it.
fn assert_gap(items: &[GraphicItem]) {
    let r = runs(items);
    assert_eq!(r.len(), 1, "one joined run (6 -> 8): {r:?}");
    assert_eq!(r[0].len(), 2, "{r:?}");
}

/// Span: 2 -> 6 -> 8 joined, three vertices, the x of the empty point skipped.
fn assert_span(items: &[GraphicItem]) {
    let r = runs(items);
    assert_eq!(r.len(), 1, "{r:?}");
    assert_eq!(r[0].len(), 3, "2, 6, 8: {r:?}");
}

/// Zero: four vertices; the 2nd at value 0, found from the 1st (value 2) and 3rd (value 6) on the linear scale.
fn assert_zero(items: &[GraphicItem]) {
    let r = runs(items);
    assert_eq!(r.len(), 1, "{r:?}");
    let p = &r[0];
    assert_eq!(p.len(), 4, "{p:?}");
    let per = (p[2].1 - p[0].1) / 4.0; // y per unit of value (negative: y grows down)
    let y0 = p[0].1 - 2.0 * per;
    assert!(near(p[1].1, y0), "empty point drawn at 0: {p:?}");
    assert!(p[0].0 < p[1].0 && p[1].0 < p[2].0, "{p:?}");
}

#[test]
fn line_chart_gap_breaks_the_line() {
    assert_gap(&line("standard", GAP));
}

#[test]
fn line_chart_span_joins_across_the_empty_point() {
    assert_span(&line("standard", SPAN));
}

#[test]
fn line_chart_zero_draws_the_empty_point_at_zero() {
    assert_zero(&line("standard", ZERO));
}

#[test]
fn line_chart_without_disp_blanks_as_uses_gap() {
    assert_gap(&line("standard", ""));
}

#[test]
fn unknown_value_falls_back_to_the_default() {
    assert_gap(&line("standard", r#"<c:dispBlanksAs val="sideways"/>"#));
}

#[test]
fn stacked_line_supports_only_zero() {
    assert_zero(&line("stacked", GAP));
    assert_zero(&line("stacked", SPAN));
    assert_zero(&line("stacked", ""));
}

#[test]
fn scatter_chart_follows_all_three_modes() {
    assert_gap(&scatter(GAP));
    assert_span(&scatter(SPAN));
    assert_zero(&scatter(ZERO));
    assert_gap(&scatter(""));
}
