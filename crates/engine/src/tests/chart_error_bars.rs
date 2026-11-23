//! Chart Design › Add Chart Element › Error Bars for WordCraft's own charts: `chart.errorBars`
//! sets Standard Error, Percentage (5%) or Standard Deviation (1) on every series, the chart part
//! carries Word's `c:errBars` markup (ECMA-376 Part 1 §21.2.2.55; `c:errDir` only on line and
//! scatter series, as Office saves it), and a saved chart reopens as the same editable chart. The
//! model is read through its serde form so the tests name only the JSON fields.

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
    let data = json!({"categories": ["1", "2", "3", "4"], "series": series});
    run(&mut s, "insert.chart", json!({"type": kind, "data": data}));
    s
}

/// Position of `needle` in `hay`, or a panic naming it.
fn at(hay: &str, needle: &str) -> usize {
    hay.find(needle).unwrap_or_else(|| panic!("{needle} missing in {hay}"))
}

const STD_ERR: &str = r#"<c:errBarType val="both"/><c:errValType val="stdErr"/><c:noEndCap val="0"/></c:errBars>"#;
const PERCENT: &str = r#"<c:errBarType val="both"/><c:errValType val="percentage"/><c:noEndCap val="0"/><c:val val="5"/></c:errBars>"#;
const STD_DEV: &str = r#"<c:errBarType val="both"/><c:errValType val="stdDev"/><c:noEndCap val="0"/><c:val val="1"/></c:errBars>"#;

#[test]
fn a_new_chart_has_no_error_bars() {
    let s = chart("column", 2);
    let j = spec_json(&s);
    assert!(j.get("errorBars").is_none_or(|v| v.is_null()), "{j}");
    assert!(!xml(&s).contains("c:errBars"));
}

#[test]
fn each_kind_writes_word_s_markup_on_every_series_of_a_column_chart() {
    for (kind, tail) in [("standardError", STD_ERR), ("percentage", PERCENT), ("standardDeviation", STD_DEV)] {
        let mut s = chart("column", 2);
        let out = s.run("chart.errorBars", &json!({"kind": kind})).expect(kind);
        assert_eq!(out, json!({"kind": kind}));
        assert_eq!(spec_json(&s)["errorBars"], json!(kind));
        let x = xml(&s);
        let whole = format!("<c:errBars>{tail}");
        assert_eq!(x.matches(&whole).count(), 2, "{kind}: one per series, no c:errDir on a column chart: {x}");
        assert!(!x.contains("c:errDir"), "{x}");
        assert!(at(&x, "<c:errBars>") < at(&x, "<c:cat>"), "error bars come before the categories");
    }
}

#[test]
fn a_line_chart_writes_the_y_direction_and_follows_the_trendline() {
    let mut s = chart("line", 1);
    run(&mut s, "chart.trendline", json!({"kind": "linear"}));
    run(&mut s, "chart.errorBars", json!({"kind": "standardError"}));
    let x = xml(&s);
    assert!(x.contains(&format!(r#"<c:errBars><c:errDir val="y"/>{STD_ERR}"#)), "{x}");
    assert!(at(&x, "<c:trendline>") < at(&x, "<c:errBars>"), "trendline first (CT_LineSer order)");
    assert!(at(&x, "<c:errBars>") < at(&x, "<c:cat>"));
}

#[test]
fn a_scatter_chart_writes_x_then_y_bars() {
    let mut s = chart("scatter", 1);
    run(&mut s, "chart.errorBars", json!({"kind": "percentage"}));
    let x = xml(&s);
    let xb = at(&x, &format!(r#"<c:errBars><c:errDir val="x"/>{PERCENT}"#));
    let yb = at(&x, &format!(r#"<c:errBars><c:errDir val="y"/>{PERCENT}"#));
    assert!(xb < yb && yb < at(&x, "<c:xVal>"), "{x}");
    assert_eq!(x.matches("<c:errBars>").count(), 2);
}

#[test]
fn bar_area_and_stacked_charts_take_them_without_a_direction() {
    for kind in ["bar", "area", "columnStacked"] {
        let mut s = chart(kind, 2);
        run(&mut s, "chart.errorBars", json!({"kind": "standardDeviation"}));
        let x = xml(&s);
        assert_eq!(x.matches(&format!("<c:errBars>{STD_DEV}")).count(), 2, "{kind}: {x}");
        assert!(!x.contains("c:errDir"), "{kind}: {x}");
    }
}

#[test]
fn none_removes_them() {
    let mut s = chart("column", 2);
    run(&mut s, "chart.errorBars", json!({"kind": "percentage"}));
    assert_eq!(s.run("chart.errorBars", &json!({"kind": "none"})).unwrap(), json!({"kind": "none"}));
    assert!(spec_json(&s).get("errorBars").is_none_or(|v| v.is_null()));
    assert!(!xml(&s).contains("c:errBars"));
}

#[test]
fn pie_and_doughnut_refuse_and_bad_kinds_are_params_errors() {
    for kind in ["pie", "doughnut"] {
        let mut s = chart(kind, 1);
        let before = spec_json(&s);
        assert!(matches!(s.run("chart.errorBars", &json!({"kind": "standardError"})), Err(crate::CmdError::Disabled(_))), "{kind}");
        assert_eq!(spec_json(&s), before);
    }
    let mut s = chart("column", 1);
    assert!(matches!(s.run("chart.errorBars", &json!({"kind": "custom"})), Err(crate::CmdError::Params(_))));
    assert!(matches!(s.run("chart.errorBars", &json!({})), Err(crate::CmdError::Params(_))));
    assert!(spec_json(&s).get("errorBars").is_none_or(|v| v.is_null()));
}

#[test]
fn it_is_one_undo_step() {
    let mut s = chart("column", 2);
    run(&mut s, "chart.errorBars", json!({"kind": "standardDeviation"}));
    run(&mut s, "edit.undo", json!({}));
    assert!(spec_json(&s).get("errorBars").is_none_or(|v| v.is_null()));
}

#[test]
fn a_saved_chart_reopens_with_them_as_the_same_editable_chart() {
    for kind in ["column", "line", "scatter"] {
        let mut s = chart(kind, 2);
        run(&mut s, "chart.errorBars", json!({"kind": "percentage"}));
        let want = spec_json(&s);
        let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
        let got = serde_json::to_value(first_chart(&back).expect("still an editable chart")).unwrap();
        assert_eq!(got, want, "{kind}");
    }
}
