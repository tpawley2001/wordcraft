//! Chart Design › Add Chart Element › Data Table, Lines, Trendline and Up/Down Bars for
//! WordCraft's own charts: each command changes the chart's model, the chart part carries Word's
//! markup (ECMA-376 Part 1 §21.2.2: `c:dTable`, `c:dropLines`, `c:hiLowLines`, `c:trendline`,
//! `c:upDownBars`), and a saved chart reopens as the same editable chart. The model is read
//! through its serde form so the tests name only the JSON fields.

use super::*;
use wordcraft_doc::chart::ChartSpec;
use wordcraft_doc::para::InlineObject;

fn first_chart(doc: &wordcraft_doc::Document) -> Option<ChartSpec> {
    let p = doc.para_at(&Pos::body(0, 0))?;
    p.object_offsets().into_iter().find_map(|off| match p.object_at(off) {
        Some(InlineObject::Graphic { graphic, .. }) => graphic.chart.as_deref().cloned(),
        _ => None,
    })
}

fn spec_json(s: &Session) -> serde_json::Value {
    serde_json::to_value(first_chart(&s.doc).expect("a chart")).unwrap()
}

fn xml(s: &Session) -> String {
    wordcraft_docx::chart_xml(&first_chart(&s.doc).expect("a chart"))
}

fn chart(kind: &str, series: usize) -> Session {
    let mut s = s();
    let names = ["North", "South", "East"];
    let series: Vec<_> = (0..series).map(|i| json!({"name": names[i], "values": [1.0 + i as f64, 3.0, 2.0 + i as f64, 5.0]})).collect();
    let data = json!({"categories": ["Q1", "Q2", "Q3", "Q4"], "series": series});
    run(&mut s, "insert.chart", json!({"type": kind, "data": data}));
    s
}

/// Position of `needle` in `hay`, or a panic naming it.
fn at(hay: &str, needle: &str) -> usize {
    hay.find(needle).unwrap_or_else(|| panic!("{needle} missing in {hay}"))
}

#[test]
fn a_new_chart_has_none_of_them() {
    let s = chart("line", 2);
    let j = spec_json(&s);
    assert!(j.get("dataTable").is_none_or(|v| v.is_null()), "{j}");
    for k in ["dropLines", "highLowLines", "upDownBars"] {
        assert!(j.get(k).is_none_or(|v| v == &json!(false)), "{k}: {j}");
    }
    let x = xml(&s);
    for e in ["c:dTable", "c:dropLines", "c:hiLowLines", "c:trendline", "c:upDownBars"] {
        assert!(!x.contains(e), "{e} in {x}");
    }
}

#[test]
fn data_table_with_and_without_legend_keys() {
    let mut s = chart("column", 2);
    run(&mut s, "chart.dataTable", json!({"show": "keys"}));
    assert_eq!(spec_json(&s)["dataTable"], json!({"keys": true}));
    let x = xml(&s);
    let d = at(&x, "<c:dTable>");
    assert!(d > at(&x, "<c:valAx>"), "the data table follows the axes");
    assert!(x.contains(r#"<c:showHorzBorder val="1"/><c:showVertBorder val="1"/><c:showOutline val="1"/><c:showKeys val="1"/>"#), "{x}");
    run(&mut s, "chart.dataTable", json!({"show": "noKeys"}));
    assert!(xml(&s).contains(r#"<c:showKeys val="0"/>"#));
    run(&mut s, "chart.dataTable", json!({"show": "none"}));
    assert!(!xml(&s).contains("c:dTable"));
}

#[test]
fn a_pie_has_no_data_table_lines_trendline_or_up_down_bars() {
    let mut s = chart("pie", 1);
    let before = spec_json(&s);
    assert!(s.run("chart.dataTable", &json!({"show": "keys"})).is_err());
    assert!(s.run("chart.lines", &json!({"dropLines": true})).is_err());
    assert!(s.run("chart.trendline", &json!({"kind": "linear"})).is_err());
    assert!(s.run("chart.upDownBars", &json!({"on": true})).is_err());
    assert_eq!(spec_json(&s), before);
}

#[test]
fn drop_lines_high_low_lines_and_up_down_bars_on_a_line_chart() {
    let mut s = chart("line", 2);
    run(&mut s, "chart.lines", json!({"dropLines": true, "highLowLines": true}));
    run(&mut s, "chart.upDownBars", json!({"on": true}));
    let j = spec_json(&s);
    assert_eq!((j["dropLines"].clone(), j["highLowLines"].clone(), j["upDownBars"].clone()), (json!(true), json!(true), json!(true)));
    let x = xml(&s);
    let (line, drop, hilo, ud, ax) = (at(&x, "<c:lineChart>"), at(&x, "<c:dropLines/>"), at(&x, "<c:hiLowLines/>"), at(&x, "<c:upDownBars>"), at(&x, "<c:axId"));
    assert!(line < drop && drop < hilo && hilo < ud && ud < ax, "{x}");
    assert!(drop > x.rfind("</c:ser>").unwrap());
    assert!(x.contains(r#"<c:upDownBars><c:gapWidth val="150"/><c:upBars/><c:downBars/></c:upDownBars>"#), "{x}");
    // Menu None.
    run(&mut s, "chart.lines", json!({"dropLines": false, "highLowLines": false}));
    run(&mut s, "chart.upDownBars", json!({"on": false}));
    let x = xml(&s);
    assert!(!x.contains("c:dropLines") && !x.contains("c:hiLowLines") && !x.contains("c:upDownBars"), "{x}");
}

#[test]
fn an_area_chart_takes_drop_lines_only_and_one_series_no_up_down_bars() {
    let mut s = chart("area", 1);
    run(&mut s, "chart.lines", json!({"dropLines": true}));
    let x = xml(&s);
    assert!(at(&x, "<c:areaChart>") < at(&x, "<c:dropLines/>"));
    assert!(s.run("chart.lines", &json!({"highLowLines": true})).is_err());
    let mut l = chart("line", 1);
    assert!(l.run("chart.upDownBars", &json!({"on": true})).is_err(), "up/down bars need two series");
}

#[test]
fn trendline_kinds_write_word_s_markup() {
    let cases = [
        ("linear", r#"<c:trendline><c:trendlineType val="linear"/><c:dispRSqr val="0"/><c:dispEq val="0"/></c:trendline>"#),
        ("exponential", r#"<c:trendline><c:trendlineType val="exp"/><c:dispRSqr val="0"/><c:dispEq val="0"/></c:trendline>"#),
        ("linearForecast", r#"<c:trendline><c:trendlineType val="linear"/><c:forward val="2"/><c:dispRSqr val="0"/><c:dispEq val="0"/></c:trendline>"#),
        ("movingAverage", r#"<c:trendline><c:trendlineType val="movingAvg"/><c:period val="2"/><c:dispRSqr val="0"/><c:dispEq val="0"/></c:trendline>"#),
    ];
    for (kind, want) in cases {
        let mut s = chart("column", 1);
        run(&mut s, "chart.trendline", json!({"kind": kind}));
        assert_eq!(spec_json(&s)["series"][0]["trendline"], json!(kind));
        let x = xml(&s);
        assert!(x.contains(want), "{kind}: {x}");
        assert!(at(&x, "<c:trendline>") < at(&x, "<c:cat>"), "{kind}: the trendline comes before the categories");
    }
}

#[test]
fn a_trendline_on_one_series_or_all_and_none_removes_it() {
    let mut s = chart("line", 2);
    run(&mut s, "chart.trendline", json!({"kind": "linear", "series": 1}));
    let j = spec_json(&s);
    assert!(j["series"][0].get("trendline").is_none_or(|v| v.is_null()), "{j}");
    assert_eq!(j["series"][1]["trendline"], json!("linear"));
    assert_eq!(xml(&s).matches("<c:trendline>").count(), 1);
    run(&mut s, "chart.trendline", json!({"kind": "movingAverage"}));
    assert_eq!(xml(&s).matches("<c:trendline>").count(), 2);
    run(&mut s, "chart.trendline", json!({"kind": "none"}));
    assert!(!xml(&s).contains("c:trendline"));
    assert!(s.run("chart.trendline", &json!({"kind": "linear", "series": 5})).is_err());
    assert!(s.run("chart.trendline", &json!({"kind": "polynomial"})).is_err());
}

#[test]
fn a_stacked_chart_takes_no_trendline() {
    let mut s = chart("columnStacked", 2);
    assert!(s.run("chart.trendline", &json!({"kind": "linear"})).is_err());
    // A data table is fine on a stacked chart.
    run(&mut s, "chart.dataTable", json!({"show": "keys"}));
}

#[test]
fn each_change_is_one_undo_step() {
    let mut s = chart("line", 2);
    let before = spec_json(&s);
    run(&mut s, "chart.upDownBars", json!({"on": true}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(spec_json(&s), before);
}

#[test]
fn a_saved_chart_reopens_with_them_as_the_same_editable_chart() {
    let mut s = chart("line", 2);
    run(&mut s, "chart.dataTable", json!({"show": "noKeys"}));
    run(&mut s, "chart.lines", json!({"highLowLines": true}));
    run(&mut s, "chart.upDownBars", json!({"on": true}));
    run(&mut s, "chart.trendline", json!({"kind": "linearForecast", "series": 0}));
    let want = spec_json(&s);
    let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    let got = serde_json::to_value(first_chart(&back).expect("still an editable chart")).unwrap();
    assert_eq!(got, want);
}
