//! Axes in reverse order (`c:scaling/c:orientation val="maxMin"`, ECMA-376 Part 1 §21.2.2.130) and the
//! category label interval (`c:tickLblSkip`, §21.2.2.208: in Office the interval at which labels are drawn).

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);

fn ser(cats: &[&str], vals: &[f64]) -> String {
    let cat_pts: String = cats.iter().enumerate().map(|(k, c)| format!(r#"<c:pt idx="{k}"><c:v>{c}</c:v></c:pt>"#)).collect();
    let val_pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(
        r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr><c:cat><c:strRef><c:strCache><c:ptCount val="{nc}"/>{cat_pts}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="{nv}"/>{val_pts}</c:numCache></c:numRef></c:val></c:ser>"#,
        nc = cats.len(),
        nv = vals.len()
    )
}

/// One red series in a bar group; `cat_ax`/`val_ax` are extra children of each axis (scaling, tickLblSkip).
fn draw(dir: &str, cats: &[&str], vals: &[f64], cat_ax: &str, val_ax: &str) -> Vec<GraphicItem> {
    let (cat_pos, val_pos) = if dir == "col" { ("b", "l") } else { ("l", "b") };
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:barChart><c:barDir val="{dir}"/><c:grouping val="clustered"/>{}<c:gapWidth val="150"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/>{cat_ax}<c:delete val="0"/><c:axPos val="{cat_pos}"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/>{val_ax}<c:delete val="0"/><c:axPos val="{val_pos}"/><c:crossAx val="1"/><c:crosses val="autoZero"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#,
        ser(cats, vals)
    );
    let space = crate::xml::parse(x.as_bytes()).unwrap();
    chart_items(&space, &THEME_COLORS, 400.0, 300.0)
}

const ABC: [&str; 3] = ["Alpha", "Bravo", "Charlie"];
const VALS: [f64; 3] = [10.0, 20.0, 30.0];
const REV: &str = r#"<c:scaling><c:orientation val="maxMin"/></c:scaling>"#;
const FWD: &str = r#"<c:scaling><c:orientation val="minMax"/></c:scaling>"#;

fn points(segs: &[PathSeg]) -> Vec<(f32, f32)> {
    segs.iter()
        .filter_map(|s| match s {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) => Some((*x, *y)),
            _ => None,
        })
        .collect()
}

/// Red bars as [min x, min y, max x, max y], in drawing order (= category order).
fn bars(items: &[GraphicItem]) -> Vec<[f32; 4]> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, fill: Some(c), .. } if *c == RED => {
                let p = points(segs);
                Some([
                    p.iter().map(|q| q.0).fold(f32::INFINITY, f32::min),
                    p.iter().map(|q| q.1).fold(f32::INFINITY, f32::min),
                    p.iter().map(|q| q.0).fold(f32::NEG_INFINITY, f32::max),
                    p.iter().map(|q| q.1).fold(f32::NEG_INFINITY, f32::max),
                ])
            }
            _ => None,
        })
        .collect()
}

/// Centre of the first text item that reads `s`.
fn label(items: &[GraphicItem], s: &str) -> (f32, f32) {
    items
        .iter()
        .find_map(|it| match it {
            GraphicItem::Text { text, rect, .. } if text == s => Some((rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no label {s:?}"))
}

fn has_label(items: &[GraphicItem], s: &str) -> bool {
    items.iter().any(|it| matches!(it, GraphicItem::Text { text, .. } if text == s))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

/// Height (column) or length (bar) of each red bar.
fn sizes(b: &[[f32; 4]], col: bool) -> Vec<f32> {
    b.iter().map(|r| if col { r[3] - r[1] } else { r[2] - r[0] }).collect()
}

#[test]
fn explicit_min_max_draws_as_before() {
    let a = draw("col", &ABC, &VALS, FWD, FWD);
    let b = draw("col", &ABC, &VALS, "", "");
    assert_eq!(bars(&a), bars(&b));
    assert!(label(&a, "Alpha").0 < label(&a, "Charlie").0, "category 1 on the left");
}

#[test]
fn reversed_categories_run_right_to_left_in_a_column_chart() {
    let items = draw("col", &ABC, &VALS, REV, "");
    let b = bars(&items);
    assert_eq!(b.len(), 3);
    let (a, c) = (label(&items, "Alpha"), label(&items, "Charlie"));
    assert!(a.0 > c.0, "Alpha right of Charlie: {a:?} {c:?}");
    // Each bar stays under its own label: the 10-high bar sits at Alpha, now on the right.
    let h = sizes(&b, true);
    let shortest = (0..3).min_by(|&i, &j| h[i].total_cmp(&h[j])).unwrap();
    let tallest = (0..3).max_by(|&i, &j| h[i].total_cmp(&h[j])).unwrap();
    let cx = |r: [f32; 4]| (r[0] + r[2]) / 2.0;
    assert!((cx(b[shortest]) - a.0).abs() < 1.0, "Alpha's bar under Alpha: {b:?} {a:?}");
    assert!((cx(b[tallest]) - c.0).abs() < 1.0, "Charlie's bar under Charlie: {b:?} {c:?}");
    // The value axis crosses at the first category, now on the right: its labels are right of every bar.
    let zero = label(&items, "0");
    assert!(b.iter().all(|r| zero.0 > r[2]), "value labels on the right: {zero:?} {b:?}");
}

#[test]
fn reversed_values_hang_columns_from_the_top() {
    let items = draw("col", &ABC, &VALS, "", REV);
    let b = bars(&items);
    assert_eq!(b.len(), 3);
    // All columns start at the same edge (value 0, now at the top) and grow down in proportion 1:2:3.
    assert!(near(b[0][1], b[1][1]) && near(b[1][1], b[2][1]), "shared top edge: {b:?}");
    let h = sizes(&b, true);
    assert!((h[1] / h[0] - 2.0).abs() < 0.01 && (h[2] / h[0] - 3.0).abs() < 0.01, "{h:?}");
    let zero = label(&items, "0");
    let top_label = ["30", "35", "40"].iter().find(|s| has_label(&items, s)).expect("a top value label");
    assert!(zero.1 < label(&items, top_label).1, "0 above {top_label}");
    // Category labels sit by value 0: above the columns.
    assert!(label(&items, "Bravo").1 < b[1][1], "category labels at the top");
}

#[test]
fn reversed_categories_in_a_bar_chart_put_the_first_at_the_top() {
    let fwd = draw("bar", &ABC, &VALS, "", "");
    assert!(label(&fwd, "Alpha").1 > label(&fwd, "Charlie").1, "default: category 1 at the bottom");
    let rev = draw("bar", &ABC, &VALS, REV, "");
    assert!(label(&rev, "Alpha").1 < label(&rev, "Charlie").1, "reversed: category 1 at the top");
    let len = sizes(&bars(&rev), false);
    let a = label(&rev, "Alpha").1;
    let b = bars(&rev);
    let shortest = (0..3).min_by(|&i, &j| len[i].total_cmp(&len[j])).unwrap();
    assert!(((b[shortest][1] + b[shortest][3]) / 2.0 - a).abs() < 1.0, "Alpha's bar beside Alpha");
}

#[test]
fn reversed_values_in_a_bar_chart_grow_leftwards() {
    let items = draw("bar", &ABC, &VALS, "", REV);
    let b = bars(&items);
    assert!(near(b[0][2], b[1][2]) && near(b[1][2], b[2][2]), "shared right edge: {b:?}");
    let len = sizes(&b, false);
    assert!((len[2] / len[0] - 3.0).abs() < 0.01, "{len:?}");
    assert!(label(&items, "0").0 > label(&items, "10").0, "0 at the right");
}

const SIX: [&str; 6] = ["c1", "c2", "c3", "c4", "c5", "c6"];
const SIX_VALS: [f64; 6] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];

fn shown(items: &[GraphicItem]) -> Vec<&'static str> {
    SIX.iter().copied().filter(|s| has_label(items, s)).collect()
}

#[test]
fn tick_label_skip_is_the_interval_between_drawn_labels() {
    let every = draw("col", &SIX, &SIX_VALS, "", "");
    assert_eq!(shown(&every), SIX.to_vec());
    let two = draw("col", &SIX, &SIX_VALS, r#"<c:tickLblSkip val="2"/>"#, "");
    assert_eq!(shown(&two), vec!["c1", "c3", "c5"]);
    let four = draw("col", &SIX, &SIX_VALS, r#"<c:tickLblSkip val="4"/>"#, "");
    assert_eq!(shown(&four), vec!["c1", "c5"]);
    // The bars themselves do not change.
    assert_eq!(bars(&two), bars(&every));
}

#[test]
fn out_of_range_tick_label_skip_draws_every_label() {
    for v in ["0", "-3", "99999", "abc"] {
        let items = draw("col", &SIX, &SIX_VALS, &format!(r#"<c:tickLblSkip val="{v}"/>"#), "");
        assert_eq!(shown(&items), SIX.to_vec(), "tickLblSkip {v}");
    }
}

#[test]
fn tick_label_skip_counts_from_the_first_category_when_reversed() {
    let items = draw("col", &SIX, &SIX_VALS, &format!(r#"{REV}<c:tickLblSkip val="2"/>"#), "");
    assert_eq!(shown(&items), vec!["c1", "c3", "c5"]);
    assert!(label(&items, "c1").0 > label(&items, "c5").0);
}
