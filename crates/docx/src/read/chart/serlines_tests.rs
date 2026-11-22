//! Series lines (`c:serLines`, ECMA-376 Part 1 §21.2.2.167) in a stacked bar or column chart from Word:
//! for each series, a line joins the outer end of its segment in one bar to the same series' segment in
//! the next bar. Clustered bars ignore the element.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);
const GREEN: Rgb = Rgb(0, 0x80, 0);
const BLUE: Rgb = Rgb(0, 0, 0xFF);
const CATS: [&str; 3] = ["Q1", "Q2", "Q3"];

fn ser(idx: usize, vals: &[f64], hex: &str) -> String {
    let cat_pts: String = CATS.iter().enumerate().map(|(k, c)| format!(r#"<c:pt idx="{k}"><c:v>{c}</c:v></c:pt>"#)).collect();
    let val_pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(
        r#"<c:ser><c:idx val="{idx}"/><c:order val="{idx}"/><c:spPr><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr><c:cat><c:strRef><c:strCache><c:ptCount val="3"/>{cat_pts}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="{n}"/>{val_pts}</c:numCache></c:numRef></c:val></c:ser>"#,
        n = vals.len()
    )
}

/// Two series (red 10/20/30 under green 5/5/5) in one bar group with `extra` after the series.
fn draw(dir: &str, grouping: &str, extra: &str) -> Vec<GraphicItem> {
    let overlap = if grouping == "clustered" { "" } else { r#"<c:overlap val="100"/>"# };
    let (cat_pos, val_pos) = if dir == "col" { ("b", "l") } else { ("l", "b") };
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:plotArea><c:barChart><c:barDir val="{dir}"/><c:grouping val="{grouping}"/>{}{}<c:gapWidth val="150"/>{overlap}{extra}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="{cat_pos}"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="{val_pos}"/><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#,
        ser(0, &[10.0, 20.0, 30.0], "FF0000"),
        ser(1, &[5.0, 5.0, 5.0], "008000"),
    );
    let space = crate::xml::parse(x.as_bytes()).unwrap();
    chart_items(&space, &THEME_COLORS, 400.0, 300.0)
}

fn points(segs: &[PathSeg]) -> Vec<(f32, f32)> {
    segs.iter()
        .filter_map(|s| match s {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) => Some((*x, *y)),
            _ => None,
        })
        .collect()
}

/// Filled shapes of `c` as (min x, min y, max x, max y), in drawing order.
fn boxes(items: &[GraphicItem], c: Rgb) -> Vec<[f32; 4]> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, fill: Some(f), .. } if *f == c => {
                let p = points(segs);
                let f = |g: fn(f32, f32) -> f32, init: f32, sel: fn(&(f32, f32)) -> f32| p.iter().map(sel).fold(init, g);
                Some([
                    f(f32::min, f32::INFINITY, |q| q.0),
                    f(f32::min, f32::INFINITY, |q| q.1),
                    f(f32::max, f32::NEG_INFINITY, |q| q.0),
                    f(f32::max, f32::NEG_INFINITY, |q| q.1),
                ])
            }
            _ => None,
        })
        .collect()
}

/// Unfilled strokes of `c`, each as its vertices.
fn lines(items: &[GraphicItem], c: Rgb) -> Vec<Vec<(f32, f32)>> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, fill: None, stroke: Some(s), .. } if *s == c => Some(points(segs)),
            _ => None,
        })
        .collect()
}

fn all_strokes(items: &[GraphicItem]) -> usize {
    items.iter().filter(|it| matches!(it, GraphicItem::Path { fill: None, stroke: Some(_), .. })).count()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

const BLUE_LINES: &str = r#"<c:serLines><c:spPr><a:ln w="12700"><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:ln></c:spPr></c:serLines>"#;

/// Each line must run from bar k's far edge to bar k+1's near edge at the outer end of the segment.
fn check(items: &[GraphicItem], col: bool) {
    let segs = [boxes(items, RED), boxes(items, GREEN)];
    assert_eq!(segs[0].len(), 3, "three red segments: {:?}", segs[0]);
    assert_eq!(segs[1].len(), 3, "three green segments: {:?}", segs[1]);
    let got = lines(items, BLUE);
    assert_eq!(got.len(), 4, "2 series x 2 category gaps = 4 series lines: {got:?}");
    for l in &got {
        assert_eq!(l.len(), 2, "a series line is one straight segment: {l:?}");
    }
    for bars in &segs {
        for k in 0..2 {
            let (a, b) = (bars[k], bars[k + 1]);
            // Column: from (right of a, top of a) to (left of b, top of b); top = min y (y grows down).
            // Bar: from (right end of a, bottom of a) to (right end of b, top of b) - categories run up the
            // axis, so bar k+1 is above bar k; the line joins the facing edges at each segment's value end.
            let want = if col {
                [(a[2], a[1]), (b[0], b[1])]
            } else {
                let (near_a, near_b) = if b[3] < a[1] { (a[1], b[3]) } else { (a[3], b[1]) };
                [(a[2], near_a), (b[2], near_b)]
            };
            let hit = got.iter().any(|l| {
                let fwd = near(l[0].0, want[0].0) && near(l[0].1, want[0].1) && near(l[1].0, want[1].0) && near(l[1].1, want[1].1);
                let rev = near(l[1].0, want[0].0) && near(l[1].1, want[0].1) && near(l[0].0, want[1].0) && near(l[0].1, want[1].1);
                fwd || rev
            });
            assert!(hit, "a series line {want:?} between bars {k} and {}: {got:?}", k + 1);
        }
    }
}

#[test]
fn stacked_column_draws_a_series_line_per_series_between_adjacent_bars() {
    check(&draw("col", "stacked", BLUE_LINES), true);
}

#[test]
fn percent_stacked_column_draws_series_lines_too() {
    check(&draw("col", "percentStacked", BLUE_LINES), true);
}

#[test]
fn stacked_horizontal_bar_draws_series_lines_at_the_value_end() {
    check(&draw("bar", "stacked", BLUE_LINES), false);
}

#[test]
fn series_lines_are_drawn_over_the_bars() {
    let items = draw("col", "stacked", BLUE_LINES);
    let last_fill = items.iter().rposition(|it| matches!(it, GraphicItem::Path { fill: Some(f), .. } if *f == RED || *f == GREEN));
    let first_line = items.iter().position(|it| matches!(it, GraphicItem::Path { fill: None, stroke: Some(s), .. } if *s == BLUE));
    assert!(first_line.is_some() && last_fill < first_line, "lines after the bars: {last_fill:?} {first_line:?}");
}

#[test]
fn clustered_bars_ignore_series_lines() {
    let with = draw("col", "clustered", BLUE_LINES);
    assert!(lines(&with, BLUE).is_empty(), "no series lines on clustered bars");
    assert_eq!(all_strokes(&with), all_strokes(&draw("col", "clustered", "")));
}

#[test]
fn bare_series_lines_draw_four_default_lines() {
    let bare = draw("col", "stacked", "<c:serLines/>");
    let none = draw("col", "stacked", "");
    assert_eq!(all_strokes(&bare), all_strokes(&none) + 4, "four default-stroked series lines");
}
