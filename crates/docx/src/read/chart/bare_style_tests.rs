//! Charts with no formatting of their own (no chart-space `c:spPr`/`c:txPr`, `c:style` absent or 2) are drawn in
//! Word's automatic look; an empty `c:title` reads "Chart Title". Values measured in Microsoft 365 Word's PDF of such
//! a chart.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const BORDER: Rgb = Rgb(0x86, 0x86, 0x86);
const BLACK: Rgb = Rgb(0, 0, 0);
const W: f32 = 400.0;
const H: f32 = 250.0;

fn ser(i: usize) -> String {
    format!(
        r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx><c:v>S{i}</c:v></c:tx><c:cat><c:strLit><c:ptCount val="3"/><c:pt idx="0"><c:v>A</c:v></c:pt><c:pt idx="1"><c:v>B</c:v></c:pt><c:pt idx="2"><c:v>C</c:v></c:pt></c:strLit></c:cat><c:val><c:numLit><c:ptCount val="3"/><c:pt idx="0"><c:v>3</c:v></c:pt><c:pt idx="1"><c:v>17</c:v></c:pt><c:pt idx="2"><c:v>12</c:v></c:pt></c:numLit></c:val></c:ser>"#
    )
}

/// A two-series line chart with an empty chart title and an empty value-axis title; `space` goes at the end of the
/// chart space (e.g. its own `c:spPr`), `style` before `c:chart`.
fn chart(style: &str, space: &str) -> Vec<GraphicItem> {
    let x = format!(
        r#"<c:chartSpace {NS}>{style}<c:chart><c:title/><c:plotArea><c:lineChart><c:grouping val="standard"/>{}{}<c:marker val="1"/><c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:majorGridlines/><c:title/><c:crossAx val="1"/></c:valAx></c:plotArea><c:legend><c:legendPos val="r"/></c:legend><c:plotVisOnly val="1"/></c:chart>{space}</c:chartSpace>"#,
        ser(0),
        ser(1)
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, W, H)
}

/// Bounding box [x0, y0, x1, y1] of a path's points.
fn bbox(segs: &[PathSeg]) -> [f32; 4] {
    let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for s in segs {
        let pts: Vec<(f32, f32)> = match *s {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) => vec![(x, y)],
            PathSeg::Cubic(a, b2, c, d, e, f) => vec![(a, b2), (c, d), (e, f)],
            PathSeg::Close => vec![],
        };
        for (x, y) in pts {
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    b
}

/// Strokes of `color` (rects or paths) as (bounding box, width).
fn strokes(items: &[GraphicItem], color: Rgb) -> Vec<([f32; 4], f32)> {
    items
        .iter()
        .filter_map(|i| match i {
            GraphicItem::Shape { rect, stroke: Some(c), stroke_width, .. } if *c == color => {
                Some(([rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]], *stroke_width))
            }
            GraphicItem::Path { segs, stroke: Some(c), stroke_width, .. } if *c == color => Some((bbox(segs), *stroke_width)),
            _ => None,
        })
        .collect()
}

/// An outline around the whole chart area (within 2 pt of its edges).
fn area_border(items: &[GraphicItem]) -> Option<f32> {
    strokes(items, BORDER).into_iter().find_map(|(b, w)| {
        let near = (b[0]).abs() <= 2.0 && b[1].abs() <= 2.0 && (b[2] - W).abs() <= 2.0 && (b[3] - H).abs() <= 2.0;
        near.then_some(w)
    })
}

fn text(items: &[GraphicItem], t: &str) -> Option<(f32, bool, Rgb)> {
    items.iter().find_map(|i| match i {
        GraphicItem::Text { text, size, bold, color, .. } if text == t => Some((*size, *bold, *color)),
        _ => None,
    })
}

#[test]
fn a_chart_without_formatting_has_a_grey_border_round_its_area() {
    assert_eq!(area_border(&chart("", "")), Some(0.75));
    assert_eq!(area_border(&chart(r#"<c:style val="2"/>"#, "")), Some(0.75));
}

#[test]
fn a_chart_with_its_own_chart_space_formatting_keeps_todays_look() {
    let own = r#"<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>"#;
    assert_eq!(area_border(&chart("", own)), None);
    // Another chart style is out of scope: no automatic border either.
    assert_eq!(area_border(&chart(r#"<c:style val="28"/>"#, "")), None);
}

#[test]
fn a_chart_without_formatting_draws_gridlines_and_axes_in_grey() {
    let items = chart("", "");
    let horizontal = strokes(&items, BORDER).into_iter().filter(|(b, w)| (b[3] - b[1]).abs() < 0.01 && *w == 0.75).count();
    assert!(horizontal >= 3, "value gridlines and the category axis line at 0.75 pt #868686: {horizontal}");
}

#[test]
fn a_chart_without_formatting_writes_its_text_in_black_10_pt() {
    let items = chart("", "");
    assert_eq!(text(&items, "A").map(|t| (t.0, t.2)), Some((10.0, BLACK)), "category label");
    assert_eq!(text(&items, "S0").map(|t| (t.0, t.2)), Some((10.0, BLACK)), "legend entry");
}

#[test]
fn an_empty_title_reads_chart_title_18_pt_bold() {
    let items = chart("", "");
    assert_eq!(text(&items, "Chart Title"), Some((18.0, true, BLACK)));
    assert_eq!(text(&items, "Axis Title"), Some((10.0, true, BLACK)));
}

#[test]
fn line_series_of_a_chart_without_formatting_are_two_and_a_quarter_points_wide() {
    let items = chart("", "");
    let widths: Vec<f32> = items
        .iter()
        .filter_map(|i| match i {
            GraphicItem::Path { segs, fill: None, stroke: Some(c), stroke_width } if *c != BORDER && segs.len() >= 3 => Some(*stroke_width),
            _ => None,
        })
        .collect();
    assert!(widths.len() >= 2 && widths.iter().all(|w| (*w - 2.25).abs() < 0.01), "{widths:?}");
}
