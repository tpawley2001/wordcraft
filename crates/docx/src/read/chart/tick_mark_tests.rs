//! Axis tick marks (`c:majorTickMark`, `c:minorTickMark`, ECMA-376 Part 1 §21.2.2.101 and
//! §21.2.2.111) of charts from Word.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

const SER: &str = r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:cat><c:strLit><c:ptCount val="3"/><c:pt idx="0"><c:v>A</c:v></c:pt><c:pt idx="1"><c:v>B</c:v></c:pt><c:pt idx="2"><c:v>C</c:v></c:pt></c:strLit></c:cat><c:val><c:numLit><c:ptCount val="3"/><c:pt idx="0"><c:v>3</c:v></c:pt><c:pt idx="1"><c:v>17</c:v></c:pt><c:pt idx="2"><c:v>37</c:v></c:pt></c:numLit></c:val></c:ser>"#;

/// A column chart (`bar` = bars across) with `cat` and `val` inside its category and value axes.
fn chart(bar: bool, cat: &str, val: &str) -> Vec<GraphicItem> {
    let (dir, cpos, vpos) = if bar { ("bar", "l", "b") } else { ("col", "b", "l") };
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:plotArea><c:barChart><c:barDir val="{dir}"/><c:grouping val="clustered"/>{SER}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:delete val="0"/><c:axPos val="{cpos}"/>{cat}<c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:delete val="0"/><c:axPos val="{vpos}"/>{val}<c:crossAx val="1"/></c:valAx></c:plotArea></c:chart><c:spPr/></c:chartSpace>"#
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 250.0)
}

/// Two-point unfilled strokes in the axis colour: (x0, y0, x1, y1).
fn axis_strokes(items: &[GraphicItem]) -> Vec<(f32, f32, f32, f32)> {
    items
        .iter()
        .filter_map(|i| match i {
            GraphicItem::Path { segs, fill: None, stroke: Some(c), .. } if *c == AXIS => match segs.as_slice() {
                [PathSeg::Move(x0, y0), PathSeg::Line(x1, y1)] => Some((*x0, *y0, *x1, *y1)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn len(s: &(f32, f32, f32, f32)) -> f32 {
    ((s.2 - s.0).powi(2) + (s.3 - s.1).powi(2)).sqrt()
}

/// Short (tick-mark sized, 1..=10 pt) axis-coloured strokes that are horizontal (`horizontal`) or vertical.
fn marks(items: &[GraphicItem], horizontal: bool) -> Vec<(f32, f32, f32, f32)> {
    axis_strokes(items)
        .into_iter()
        .filter(|s| (1.0..=10.0).contains(&len(s)) && if horizontal { (s.1 - s.3).abs() < 0.01 } else { (s.0 - s.2).abs() < 0.01 })
        .collect()
}

/// The longest vertical axis-coloured stroke's x (the value axis line of a column chart).
fn value_axis_x(items: &[GraphicItem]) -> f32 {
    axis_strokes(items)
        .into_iter()
        .filter(|s| (s.0 - s.2).abs() < 0.01)
        .max_by(|a, b| len(a).total_cmp(&len(b)))
        .map(|s| s.0)
        .expect("a value axis line")
}

/// The longest horizontal axis-coloured stroke's y (the axis along the bottom).
fn bottom_axis_y(items: &[GraphicItem]) -> f32 {
    axis_strokes(items)
        .into_iter()
        .filter(|s| (s.1 - s.3).abs() < 0.01)
        .max_by(|a, b| len(a).total_cmp(&len(b)))
        .map(|s| s.1)
        .expect("an axis line along the bottom")
}

/// Number of value tick labels (texts that parse as numbers).
fn value_labels(items: &[GraphicItem]) -> usize {
    items.iter().filter(|i| matches!(i, GraphicItem::Text { text, .. } if text.trim().parse::<f64>().is_ok())).count()
}

#[test]
fn without_tick_mark_elements_no_marks_are_drawn() {
    let it = chart(false, "", "");
    assert!(marks(&it, true).is_empty() && marks(&it, false).is_empty(), "{:?}", axis_strokes(&it));
}

#[test]
fn value_axis_major_marks_out_in_and_cross() {
    for (val, side) in [("out", -1), ("in", 1), ("cross", 0)] {
        let it = chart(false, "", &format!(r#"<c:majorTickMark val="{val}"/>"#));
        let x = value_axis_x(&it);
        let m = marks(&it, true);
        assert_eq!(m.len(), value_labels(&it), "{val}: one mark per value label: {m:?}");
        assert!(!m.is_empty());
        for s in &m {
            let (lo, hi) = (s.0.min(s.2), s.0.max(s.2));
            match side {
                -1 => assert!(hi <= x + 0.01 && lo < x - 1.0, "out marks lie left of the axis at {x}: {s:?}"),
                1 => assert!(lo >= x - 0.01 && hi > x + 1.0, "in marks lie right of the axis at {x}: {s:?}"),
                _ => assert!(lo < x - 1.0 && hi > x + 1.0, "cross marks span the axis at {x}: {s:?}"),
            }
        }
    }
}

#[test]
fn category_axis_major_marks_out_sit_at_the_band_edges_below_the_axis() {
    let it = chart(false, r#"<c:majorTickMark val="out"/>"#, "");
    let y = bottom_axis_y(&it);
    let m = marks(&it, false);
    assert_eq!(m.len(), 4, "3 categories between the ticks: 4 marks: {m:?}");
    for s in &m {
        assert!(s.1.min(s.3) >= y - 0.01 && s.1.max(s.3) > y + 1.0, "below the axis at {y}: {s:?}");
    }
}

#[test]
fn none_and_deleted_axes_draw_no_marks() {
    let none = chart(false, "", r#"<c:majorTickMark val="none"/>"#);
    assert!(marks(&none, true).is_empty());
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{SER}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:delete val="1"/><c:axPos val="l"/><c:majorTickMark val="out"/><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart><c:spPr/></c:chartSpace>"#
    );
    let deleted = chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 250.0);
    assert!(marks(&deleted, true).is_empty(), "a deleted axis has no marks: {:?}", marks(&deleted, true));
}

#[test]
fn minor_marks_fall_between_the_major_ticks() {
    let it = chart(false, "", r#"<c:majorTickMark val="none"/><c:minorTickMark val="out"/>"#);
    let x = value_axis_x(&it);
    let m = marks(&it, true);
    assert!(m.len() > value_labels(&it), "minor marks outnumber the value labels: {m:?}");
    assert!(m.iter().all(|s| s.0.max(s.2) <= x + 0.01), "out = left of the axis at {x}: {m:?}");
}

#[test]
fn bars_across_put_value_marks_below_the_bottom_axis() {
    let it = chart(true, "", r#"<c:majorTickMark val="out"/>"#);
    let y = bottom_axis_y(&it);
    let m: Vec<_> = marks(&it, false).into_iter().filter(|s| (s.1.min(s.3) - y).abs() < 0.5).collect();
    assert_eq!(m.len(), value_labels(&it), "one mark per value label below the axis at {y}: {:?}", marks(&it, false));
    assert!(m.iter().all(|s| s.1.max(s.3) > y + 1.0));
}
