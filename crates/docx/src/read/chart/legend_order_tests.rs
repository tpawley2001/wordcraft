//! Legend order of single-type charts, as measured in Word's PDFs: a side legend lists a stacked
//! line or area chart top of the stack first (last series first); bar rules stay as they are.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

const NAMES: [&str; 3] = ["Alpha", "Beta", "Gamma"];

fn ser(i: usize, name: &str) -> String {
    let cats = r#"<c:cat><c:strRef><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Q1</c:v></c:pt><c:pt idx="1"><c:v>Q2</c:v></c:pt></c:strCache></c:strRef></c:cat>"#;
    let v = 2 + i;
    format!(
        r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx><c:strRef><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx>{cats}<c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="2"/><c:pt idx="0"><c:v>{v}</c:v></c:pt><c:pt idx="1"><c:v>{v}</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>"#
    )
}

/// A one-type chart `ty` (e.g. `c:lineChart`) with `extra` before its series (barDir, grouping),
/// three series Alpha, Beta, Gamma in that file order, and a legend at `pos`.
fn chart(ty: &str, extra: &str, pos: &str) -> Vec<GraphicItem> {
    let sers: String = NAMES.iter().enumerate().map(|(i, n)| ser(i, n)).collect();
    let axes = if ty == "c:radarChart" || ty.contains("3D") {
        r#"<c:axId val="1"/><c:axId val="2"/><c:axId val="3"/>"#
    } else {
        r#"<c:axId val="1"/><c:axId val="2"/>"#
    };
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:plotArea><{ty}>{extra}{sers}{axes}</{ty}><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea><c:legend><c:legendPos val="{pos}"/></c:legend></c:chart></c:chartSpace>"#
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

/// The legend's series names in reading order: top to bottom for a side legend, left to right
/// for a top or bottom one.
fn legend_order(items: &[GraphicItem], vertical: bool) -> Vec<String> {
    let mut found: Vec<(f32, String)> = items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Text { text, rect, .. } if NAMES.contains(&text.as_str()) => Some((if vertical { rect[1] } else { rect[0] }, text.clone())),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, t)| t).collect()
}

const FILE: [&str; 3] = ["Alpha", "Beta", "Gamma"];
const REVERSED: [&str; 3] = ["Gamma", "Beta", "Alpha"];

fn check(ty: &str, extra: &str, pos: &str, want: [&str; 3]) {
    let vertical = matches!(pos, "l" | "r");
    let got = legend_order(&chart(ty, extra, pos), vertical);
    assert_eq!(got, want.to_vec(), "{ty} {extra} legend {pos}");
}

#[test]
fn stacked_line_charts_list_a_side_legend_top_of_the_stack_first() {
    // Word: lineChart stacked, legend r -> Series 2, Series 1.
    check("c:lineChart", r#"<c:grouping val="stacked"/>"#, "r", REVERSED);
    check("c:lineChart", r#"<c:grouping val="stacked"/>"#, "l", REVERSED);
    check("c:lineChart", r#"<c:grouping val="percentStacked"/>"#, "r", REVERSED);
}

#[test]
fn stacked_area_charts_list_a_side_legend_top_of_the_stack_first() {
    // Word: area3DChart stacked, legend r -> Series 2, Series 1.
    check("c:areaChart", r#"<c:grouping val="stacked"/>"#, "r", REVERSED);
    check("c:area3DChart", r#"<c:grouping val="stacked"/>"#, "r", REVERSED);
    check("c:areaChart", r#"<c:grouping val="percentStacked"/>"#, "l", REVERSED);
}

#[test]
fn unstacked_lines_and_areas_and_bottom_legends_keep_file_order() {
    check("c:lineChart", r#"<c:grouping val="standard"/>"#, "b", FILE);
    check("c:areaChart", r#"<c:grouping val="standard"/>"#, "b", FILE);
    check("c:lineChart", r#"<c:grouping val="standard"/>"#, "r", FILE);
    check("c:lineChart", r#"<c:grouping val="stacked"/>"#, "b", FILE);
    check("c:areaChart", r#"<c:grouping val="stacked"/>"#, "t", FILE);
}

#[test]
fn bar_legend_rules_are_unchanged() {
    check("c:barChart", r#"<c:barDir val="col"/><c:grouping val="stacked"/>"#, "r", REVERSED);
    check("c:barChart", r#"<c:barDir val="col"/><c:grouping val="stacked"/>"#, "b", FILE);
    check("c:barChart", r#"<c:barDir val="col"/><c:grouping val="clustered"/>"#, "r", FILE);
    check("c:barChart", r#"<c:barDir val="bar"/><c:grouping val="clustered"/>"#, "b", REVERSED);
    check("c:barChart", r#"<c:barDir val="bar"/><c:grouping val="stacked"/>"#, "b", FILE);
}
