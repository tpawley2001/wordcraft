//! Trendline labels (`c:dispEq`, `c:dispRSqr` in `c:trendline`, ECMA-376 Part 1 §21.2.2.209) on a
//! chart from Word. Every expected label below is what Microsoft 365 Word drew for the same data
//! (a scatter chart, x = 1..6, label number format General).

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

fn lit(vals: &[f64]) -> String {
    let pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(r#"<c:numLit><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>{pts}</c:numLit>"#, vals.len())
}

/// A scatter chart (axes deleted, so the only Text items are the label's) whose one series has
/// the y values `ys` at x = 1..6 and the trendline `kind` with `extra` children.
fn chart(kind: &str, extra: &str, ys: &[f64]) -> Vec<GraphicItem> {
    let xs = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:scatterChart><c:scatterStyle val="lineMarker"/><c:ser><c:idx val="0"/><c:order val="0"/><c:trendline><c:trendlineType val="{kind}"/>{extra}</c:trendline><c:xVal>{}</c:xVal><c:yVal>{}</c:yVal></c:ser><c:axId val="1"/><c:axId val="2"/></c:scatterChart><c:valAx><c:axId val="1"/><c:delete val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:valAx><c:valAx><c:axId val="2"/><c:delete val="1"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#,
        lit(&xs),
        lit(ys)
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

/// (text, size, top) of every Text item, in output order.
fn texts(items: &[GraphicItem]) -> Vec<(String, f32, f32)> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Text { text, size, rect, .. } => Some((text.clone(), *size, rect[1])),
            _ => None,
        })
        .collect()
}

/// The equation's runs (from the item starting "y = " up to the R² item or the end) and the R²
/// item's text.
fn label(items: &[GraphicItem]) -> (Vec<(String, f32, f32)>, Option<String>) {
    let t = texts(items);
    let start = t.iter().position(|(s, ..)| s.starts_with("y = "));
    let r2 = t.iter().position(|(s, ..)| s.starts_with("R² = "));
    let eq = match start {
        Some(i) => t[i..r2.filter(|&r| r > i).unwrap_or(t.len())].to_vec(),
        None => Vec::new(),
    };
    (eq, r2.map(|r| t[r].0.clone()))
}

const BOTH: &str = r#"<c:dispRSqr val="1"/><c:dispEq val="1"/>"#;

/// Asserts the equation runs: `want` alternates normal and superscript text, starting normal.
fn assert_eq_runs(eq: &[(String, f32, f32)], want: &[&str], what: &str) {
    let got: Vec<&str> = eq.iter().map(|(s, ..)| s.as_str()).collect();
    assert_eq!(got, want, "{what}: equation runs");
    let (base, top) = (eq[0].1, eq[0].2);
    for (k, (s, size, y)) in eq.iter().enumerate() {
        if k % 2 == 1 {
            assert!(*size < base * 0.8 && *size > base * 0.5, "{what}: exponent {s:?} is {size} pt, base {base}");
            assert!(*y < top, "{what}: exponent {s:?} is raised (top {y} vs {top})");
        } else {
            assert!((size - base).abs() < 0.01, "{what}: {s:?} at the label size");
        }
    }
}

#[test]
fn every_fit_type_writes_words_equation_and_r_squared() {
    let cases: [(&str, &str, [f64; 6], &[&str], &str); 5] = [
        ("linear", "", [2.1, 3.9, 6.2, 7.8, 10.3, 11.7], &["y = 1.9657x + 0.12"], "R² = 0.9962"),
        ("poly", r#"<c:order val="2"/>"#, [1.2, 4.1, 9.3, 15.8, 25.4, 35.9], &["y = 0.9929x", "2", " + 0.0186x + 0.16"], "R² = 0.9997"),
        ("exp", "", [2.7, 7.4, 20.1, 54.6, 148.4, 403.4], &["y = 0.9964e", "1.0008x"], "R² = 1"),
        ("log", "", [0.1, 0.8, 1.2, 1.5, 1.7, 1.9], &["y = 1.001ln(x) + 0.1024"], "R² = 0.9999"),
        ("power", "", [1.0, 2.9, 5.1, 8.2, 11.1, 14.9], &["y = 1.0048x", "1.5013"], "R² = 0.9995"),
    ];
    for (kind, extra, ys, eq, r2) in cases {
        let (got, got_r2) = label(&chart(kind, &format!("{extra}{BOTH}"), &ys));
        assert_eq_runs(&got, eq, kind);
        assert_eq!(got_r2.as_deref(), Some(r2), "{kind}: R²");
    }
}

#[test]
fn signs_and_magnitudes_print_as_in_word() {
    let cases: [(&str, &str, [f64; 6], &[&str], &str); 4] = [
        ("linear", "", [10.2, 8.1, 6.3, 3.9, 2.2, -0.4], &["y = -2.0886x + 12.36"], "R² = 0.9974"),
        ("linear", "", [-2.9, -1.2, 1.1, 2.8, 5.3, 6.9], &["y = 2.0057x - 5.02"], "R² = 0.9972"),
        ("poly", r#"<c:order val="3"/>"#, [5.1, 1.2, -0.9, -0.2, 3.1, 9.4], &["y = 0.05x", "3", " + 0.7714x", "2", " - 6.6929x + 11"], "R² = 0.9997"),
        ("linear", "", [12345.6, 23456.1, 35012.9, 46789.2, 58123.4, 69871.3], &["y = 11526x + 592.41"], "R² = 0.9999"),
    ];
    for (kind, extra, ys, eq, r2) in cases {
        let what = eq[0];
        let (got, got_r2) = label(&chart(kind, &format!("{extra}{BOTH}"), &ys));
        assert_eq_runs(&got, eq, what);
        assert_eq!(got_r2.as_deref(), Some(r2), "{what}: R²");
    }
}

#[test]
fn each_flag_alone_and_neither() {
    let ys = [2.1, 3.9, 6.2, 7.8, 10.3, 11.7];
    let (eq, r2) = label(&chart("linear", r#"<c:dispRSqr val="0"/><c:dispEq val="1"/>"#, &ys));
    assert_eq_runs(&eq, &["y = 1.9657x + 0.12"], "equation only");
    assert_eq!(r2, None, "equation only: no R²");
    let (eq, r2) = label(&chart("linear", r#"<c:dispRSqr val="1"/><c:dispEq val="0"/>"#, &ys));
    assert!(eq.is_empty(), "R² only: no equation {eq:?}");
    assert_eq!(r2.as_deref(), Some("R² = 0.9962"));
    let off = r#"<c:dispRSqr val="0"/><c:dispEq val="0"/>"#;
    assert!(texts(&chart("linear", off, &ys)).is_empty(), "no label with both off");
}

/// Word (Microsoft 365, measured 11-21) draws both lines when neither element is in the file.
#[test]
fn absent_flags_show_both_lines_as_word_does() {
    let (eq, r2) = label(&chart("linear", "", &[2.1, 3.9, 6.2, 7.8, 10.3, 11.7]));
    assert_eq_runs(&eq, &["y = 1.9657x + 0.12"], "no dispEq/dispRSqr elements");
    assert_eq!(r2.as_deref(), Some("R² = 0.9962"), "no dispEq/dispRSqr elements");
}

/// A `c:trendlineLbl/c:tx` replaces the generated text ([MS-OI29500] 2.1.1453/2.1.1454).
#[test]
fn label_text_from_the_file_replaces_the_equation() {
    let tx = r#"<c:dispRSqr val="1"/><c:dispEq val="1"/><c:trendlineLbl><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>Growth line</a:t></a:r></a:p></c:rich></c:tx></c:trendlineLbl>"#;
    let t = texts(&chart("linear", tx, &[2.1, 3.9, 6.2, 7.8, 10.3, 11.7]));
    let got: Vec<&str> = t.iter().map(|(s, ..)| s.as_str()).collect();
    assert_eq!(got, ["Growth line"], "only the file's label text");
}

/// The legend lists each trendline after the series, named as Word names it (measured in
/// Microsoft 365 Word 11-21, series "Sales"), or by its `c:name`.
#[test]
fn the_legend_lists_trendlines_by_words_names() {
    let off = r#"<c:dispRSqr val="0"/><c:dispEq val="0"/>"#;
    let cases: [(&str, String, &str); 7] = [
        ("linear", off.to_string(), "Linear (Sales)"),
        ("poly", format!(r#"<c:order val="2"/>{off}"#), "Poly. (Sales)"),
        ("exp", off.to_string(), "Expon. (Sales)"),
        ("log", off.to_string(), "Log. (Sales)"),
        ("power", off.to_string(), "Power (Sales)"),
        ("movingAvg", r#"<c:period val="3"/>"#.to_string(), "3 per. Mov. Avg. (Sales)"),
        ("linear", off.to_string(), "My trend"),
    ];
    for (k, (kind, extra, want)) in cases.into_iter().enumerate() {
        let name = if k == 6 { "<c:name>My trend</c:name>" } else { "" };
        let x = legend_chart(&format!("<c:trendline>{name}<c:trendlineType val=\"{kind}\"/>{extra}</c:trendline>"));
        let got: Vec<String> = texts(&x).into_iter().map(|t| t.0).collect();
        assert_eq!(got, ["Sales", want], "{kind}: legend entries");
    }
}

/// [`chart`] with the series named "Sales", a legend and the raw trendline XML `trend`.
fn legend_chart(trend: &str) -> Vec<GraphicItem> {
    let xs = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:scatterChart><c:scatterStyle val="lineMarker"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Sales</c:v></c:tx>{trend}<c:xVal>{}</c:xVal><c:yVal>{}</c:yVal></c:ser><c:axId val="1"/><c:axId val="2"/></c:scatterChart><c:valAx><c:axId val="1"/><c:delete val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:valAx><c:valAx><c:axId val="2"/><c:delete val="1"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea><c:legend><c:legendPos val="r"/><c:overlay val="0"/></c:legend></c:chart></c:chartSpace>"#,
        lit(&xs),
        lit(&[2.1, 3.9, 6.2, 7.8, 10.3, 11.7])
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

#[test]
fn the_r_squared_line_sits_below_the_equation() {
    let items = chart("linear", BOTH, &[2.1, 3.9, 6.2, 7.8, 10.3, 11.7]);
    let t = texts(&items);
    let eq = t.iter().find(|(s, ..)| s.starts_with("y = ")).expect("equation");
    let r2 = t.iter().find(|(s, ..)| s.starts_with("R² = ")).expect("R²");
    assert!(r2.2 > eq.2 + eq.1 * 0.8, "R² top {} is a line below the equation's {}", r2.2, eq.2);
    assert!((eq.1 - 10.0).abs() < 0.01, "Word's default chart text size, 10 pt: {}", eq.1);
}

#[test]
fn a_moving_average_has_no_label() {
    let items = chart("movingAvg", &format!(r#"<c:period val="2"/>{BOTH}"#), &[2.1, 3.9, 6.2, 7.8, 10.3, 11.7]);
    assert!(texts(&items).is_empty(), "{:?}", texts(&items));
}
