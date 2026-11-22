//! Charts from Word: data tables (`c:dTable`, ECMA-376 Part 1 §21.2.2.54) and the value at which the
//! category axis crosses the value axis (`c:crossesAt`, §21.2.2.34), from storytold/wordcraft#4507.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);

fn ser(vals: &[f64]) -> String {
    let cats = ["Alpha", "Bravo", "Charlie"];
    let cat_pts: String = cats.iter().enumerate().map(|(k, c)| format!(r#"<c:pt idx="{k}"><c:v>{c}</c:v></c:pt>"#)).collect();
    let val_pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(
        r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:strRef><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr><c:cat><c:strRef><c:strCache><c:ptCount val="3"/>{cat_pts}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="3"/>{val_pts}</c:numCache></c:numRef></c:val></c:ser>"#
    )
}

/// One red column series; `cat_ax` extra children of the category axis, `val_ax` of the value
/// axis, `extra` children of the plot area after the axes (a data table).
fn draw(vals: &[f64], cat_ax: &str, val_ax: &str, extra: &str) -> Vec<GraphicItem> {
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:gapWidth val="150"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/>{cat_ax}</c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="40"/><c:min val="0"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="1"/>{val_ax}<c:majorUnit val="10"/></c:valAx>{extra}</c:plotArea><c:plotVisOnly val="1"/></c:chart></c:chartSpace>"#,
        ser(vals)
    );
    let space = crate::xml::parse(x.as_bytes()).unwrap();
    chart_items(&space, &THEME_COLORS, 400.0, 300.0)
}

/// Red bars as [min x, min y, max x, max y], in drawing order (= category order).
fn bars(items: &[GraphicItem]) -> Vec<[f32; 4]> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, fill: Some(c), .. } if *c == RED => {
                let p: Vec<(f32, f32)> = segs
                    .iter()
                    .filter_map(|s| match s {
                        PathSeg::Move(x, y) | PathSeg::Line(x, y) => Some((*x, *y)),
                        _ => None,
                    })
                    .collect();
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

/// Centre of the first text item that reads `s`, if any.
fn text_at(items: &[GraphicItem], s: &str) -> Option<(f32, f32)> {
    items.iter().find_map(|it| match it {
        GraphicItem::Text { text, rect, .. } if text == s => Some((rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)),
        _ => None,
    })
}

const DTABLE: &str = r#"<c:dTable><c:showHorzBorder val="1"/><c:showVertBorder val="1"/><c:showOutline val="1"/><c:showKeys val="1"/></c:dTable>"#;

#[test]
fn a_data_table_draws_each_value_under_its_column_and_the_series_name() {
    let items = draw(&[12.0, 27.0, 33.0], "", r#"<c:crosses val="autoZero"/>"#, DTABLE);
    let b = bars(&items);
    assert_eq!(b.len(), 3, "{items:?}");
    let plot_bottom = b.iter().map(|r| r[3]).fold(f32::NEG_INFINITY, f32::max);
    for (k, v) in ["12", "27", "33"].iter().enumerate() {
        let (x, y) = text_at(&items, v).unwrap_or_else(|| panic!("the data table shows {v}: {items:?}"));
        let mid = (b[k][0] + b[k][2]) / 2.0;
        assert!((x - mid).abs() < 2.0, "{v} centred under its column ({x} vs {mid})");
        assert!(y > plot_bottom, "{v} below the plot ({y} vs {plot_bottom})");
    }
    let (sx, sy) = text_at(&items, "Sales").expect("the table's row header names the series");
    assert!(sx < b[0][0], "the row header sits left of the first column ({sx} vs {})", b[0][0]);
    assert!(sy > plot_bottom);
}

#[test]
fn without_a_data_table_the_values_are_not_drawn() {
    let items = draw(&[12.0, 27.0, 33.0], "", r#"<c:crosses val="autoZero"/>"#, "");
    for v in ["12", "27", "33", "Sales"] {
        assert!(text_at(&items, v).is_none(), "{v} drawn without a data table");
    }
}

#[test]
fn columns_grow_from_the_crossing_value() {
    // `c:crossesAt` on the category axis: the value on the value axis where the category axis
    // crosses it. 10 hangs down from 15, 20 and 30 rise from 15.
    let items = draw(&[10.0, 20.0, 30.0], r#"<c:crossesAt val="15"/>"#, r#"<c:crosses val="autoZero"/>"#, "");
    let b = bars(&items);
    assert_eq!(b.len(), 3, "{items:?}");
    // y grows downwards: the crossing line is the top of the 10 column and the bottom of the others.
    let cross = b[1][3];
    assert!((b[2][3] - cross).abs() < 0.5, "20 and 30 share a base: {b:?}");
    assert!((b[0][1] - cross).abs() < 0.5, "10 hangs from the crossing line: {b:?}");
    // 0..40 over the plot: the 10 column is 5 units tall, the 20 column 5, the 30 column 15.
    let unit = (b[2][3] - b[2][1]) / 15.0;
    assert!(((b[0][3] - b[0][1]) / unit - 5.0).abs() < 0.1, "{b:?}");
    assert!(((b[1][3] - b[1][1]) / unit - 5.0).abs() < 0.1, "{b:?}");
}

#[test]
fn auto_zero_keeps_columns_on_zero() {
    let items = draw(&[10.0, 20.0, 30.0], r#"<c:crosses val="autoZero"/>"#, r#"<c:crosses val="autoZero"/>"#, "");
    let b = bars(&items);
    assert_eq!(b.len(), 3);
    assert!((b[0][3] - b[2][3]).abs() < 0.5 && (b[1][3] - b[2][3]).abs() < 0.5, "one base line at 0: {b:?}");
    let ratio = (b[2][3] - b[2][1]) / (b[0][3] - b[0][1]);
    assert!((ratio - 3.0).abs() < 0.05, "30 is three times 10 tall: {b:?}");
}
