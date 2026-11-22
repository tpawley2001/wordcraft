//! Data label parts (`c:dLbls` / `c:dLbl`, ECMA-376 Part 1 §21.2.2.49, §21.2.2.47): series name,
//! category name, value and percentage joined by the separator, with the label's own number
//! format and per-point overrides. The percentages for 8, 20, 21, 13, 9 are what Microsoft 365
//! Word drew for a pie with those values.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

const CATS: [&str; 5] = ["90-100", "80-90", "70-80", "60-70", "other"];
const VALS: [f64; 5] = [8.0, 20.0, 21.0, 13.0, 9.0];

fn series(dlbls: &str) -> String {
    let cats: String = CATS.iter().enumerate().map(|(k, c)| format!(r#"<c:pt idx="{k}"><c:v>{c}</c:v></c:pt>"#)).collect();
    let vals: String = VALS.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(
        r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Grades</c:v></c:tx>{dlbls}<c:cat><c:strLit><c:ptCount val="5"/>{cats}</c:strLit></c:cat><c:val><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val="5"/>{vals}</c:numLit></c:val></c:ser>"#
    )
}

/// A pie chart (no title, no legend) whose one series has `dlbls` as its `c:dLbls`.
fn pie(dlbls: &str) -> Vec<GraphicItem> {
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:pieChart><c:varyColors val="1"/>{}</c:pieChart></c:plotArea><c:plotVisOnly val="1"/></c:chart></c:chartSpace>"#,
        series(dlbls)
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

/// A clustered column chart (axes deleted, no title, no legend) with the same series.
fn column(dlbls: &str) -> Vec<GraphicItem> {
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:delete val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:delete val="1"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea><c:plotVisOnly val="1"/></c:chart></c:chartSpace>"#,
        series(dlbls)
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

/// Every Text item's text, sorted (label order on the canvas isn't part of the contract).
fn texts(items: &[GraphicItem]) -> Vec<String> {
    let mut t: Vec<String> = items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    t.sort();
    t
}

fn sorted(v: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = v.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}

#[test]
fn a_pie_shows_whole_percentages_as_word_does() {
    let got = texts(&pie(r#"<c:dLbls><c:showPercent val="1"/></c:dLbls>"#));
    assert_eq!(got, sorted(&["11%", "28%", "30%", "18%", "13%"]));
}

#[test]
fn percentage_is_ignored_outside_pie_charts() {
    let got = texts(&column(r#"<c:dLbls><c:showPercent val="1"/></c:dLbls>"#));
    assert!(got.is_empty(), "a column chart has no percentage labels: {got:?}");
}

#[test]
fn parts_follow_words_order_with_the_default_separator() {
    let d = r#"<c:dLbls><c:showSerName val="1"/><c:showCatName val="1"/><c:showVal val="1"/><c:showPercent val="1"/></c:dLbls>"#;
    let got = texts(&pie(d));
    let want = ["Grades, 90-100, 8, 11%", "Grades, 80-90, 20, 28%", "Grades, 70-80, 21, 30%", "Grades, 60-70, 13, 18%", "Grades, other, 9, 13%"];
    assert_eq!(got, sorted(&want));
}

#[test]
fn the_files_separator_is_used_and_a_newline_breaks_the_label() {
    let semi = r#"<c:dLbls><c:showCatName val="1"/><c:showVal val="1"/><c:separator>; </c:separator></c:dLbls>"#;
    assert_eq!(texts(&column(semi)), sorted(&["90-100; 8", "80-90; 20", "70-80; 21", "60-70; 13", "other; 9"]));
    let nl = "<c:dLbls><c:showCatName val=\"1\"/><c:showPercent val=\"1\"/><c:separator>\n</c:separator></c:dLbls>";
    let got = texts(&pie(nl));
    let want = ["90-100", "80-90", "70-80", "60-70", "other", "11%", "28%", "30%", "18%", "13%"];
    assert_eq!(got, sorted(&want), "each line is its own Text item");
}

#[test]
fn the_labels_number_format_applies_to_the_percentage() {
    let d = r#"<c:dLbls><c:numFmt formatCode="0.0%" sourceLinked="0"/><c:showPercent val="1"/></c:dLbls>"#;
    assert_eq!(texts(&pie(d)), sorted(&["11.3%", "28.2%", "29.6%", "18.3%", "12.7%"]));
}

#[test]
fn a_points_own_label_overrides_the_series() {
    let d = r#"<c:dLbls><c:dLbl><c:idx val="1"/><c:delete val="1"/></c:dLbl><c:dLbl><c:idx val="2"/><c:showCatName val="1"/><c:showVal val="0"/><c:showPercent val="0"/></c:dLbl><c:showVal val="1"/></c:dLbls>"#;
    // Point 1 has no label, point 2 shows only its category, the rest their values.
    assert_eq!(texts(&column(d)), sorted(&["8", "70-80", "13", "9"]));
}

#[test]
fn value_only_labels_are_unchanged() {
    let d = r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#;
    assert_eq!(texts(&column(d)), sorted(&["8", "20", "21", "13", "9"]));
}
