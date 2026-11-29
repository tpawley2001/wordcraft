//! Charts from Word, from storytold/wordcraft#4507: data tables (`c:dTable`), where the category
//! axis crosses (`c:crosses`), tick label positions (`c:tickLblPos`), axis lines (`c:spPr/a:ln`),
//! chart text properties (`c:txPr`, `c:rich`), chart and plot area fills, gradient-filled series
//! and a legend placed by hand (`c:manualLayout`). The PR's own tests, on today's helpers.

use super::*;
use wordcraft_doc::THEME_COLORS;
use wordcraft_doc::fill::Fill;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

fn theme() -> Vec<Rgb> {
    THEME_COLORS.to_vec()
}

fn ser(i: usize, name: &str, color: Option<&str>, cats: &[&str], vals: &[&str]) -> String {
    let fill = color.map_or(String::new(), |c| format!(r#"<c:spPr><a:solidFill><a:srgbClr val="{c}"/></a:solidFill></c:spPr>"#));
    let cat_pts: String = cats.iter().enumerate().map(|(k, c)| format!(r#"<c:pt idx="{k}"><c:v>{c}</c:v></c:pt>"#)).collect();
    let val_pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(
        r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx><c:strRef><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx>{fill}<c:cat><c:strRef><c:strCache><c:ptCount val="{nc}"/>{cat_pts}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{nv}"/>{val_pts}</c:numCache></c:numRef></c:val></c:ser>"#,
        nc = cats.len(),
        nv = vals.len()
    )
}

fn whole_chart(chart: &str) -> El {
    let x = format!(r#"<c:chartSpace {NS}><c:chart>{chart}</c:chart></c:chartSpace>"#);
    crate::xml::parse(x.as_bytes()).unwrap()
}

/// The texts a chart draws, with their rectangles.
fn chart_texts(items: &[GraphicItem]) -> Vec<(String, [f32; 4])> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Text { text, rect, .. } => Some((text.clone(), *rect)),
            _ => None,
        })
        .collect()
}

/// Colour of the first text that reads `s`.
fn colour(items: &[GraphicItem], s: &str) -> Option<Rgb> {
    items.iter().find_map(|it| match it {
        GraphicItem::Text { text, color, .. } if text == s => Some(*color),
        _ => None,
    })
}

/// Each chart text takes the colour its own text properties state (a dark chart style states
/// light text); text that states none takes the chart's `c:txPr` colour, and the default grey
/// without one.
#[test]
fn chart_text_takes_the_colour_its_text_properties_state() {
    let fill = |c: &str| format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#);
    let tx_pr = |c: &str| format!(r#"<c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr>{}</a:defRPr></a:pPr></a:p></c:txPr>"#, fill(c));
    let chart = |own: bool, chart_default: Option<&str>| {
        let rpr = if own { format!("<a:rPr>{}</a:rPr>", fill("FFFFFF")) } else { "<a:rPr/>".to_string() };
        let title = format!(r#"<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r>{rpr}<a:t>Revenue</a:t></a:r></a:p></c:rich></c:tx></c:title>"#);
        let (cat, val, legend) = if own { (tx_pr("FF0000"), tx_pr("0000FF"), tx_pr("00FF00")) } else { Default::default() };
        let plot = format!(
            r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/>{cat}</c:catAx><c:valAx><c:axId val="2"/>{val}</c:valAx></c:plotArea>"#,
            ser(0, "North", None, &["Q1", "Q2"], &["4", "8"])
        );
        let x = format!(
            r#"<c:chartSpace {NS}><c:chart>{title}{plot}<c:legend><c:legendPos val="b"/>{legend}</c:legend></c:chart><c:spPr/>{}</c:chartSpace>"#,
            chart_default.map(tx_pr).unwrap_or_default()
        );
        chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &theme(), 300.0, 200.0)
    };
    let own = chart(true, Some("123456"));
    assert_eq!(colour(&own, "Revenue"), Some(Rgb(0xFF, 0xFF, 0xFF)), "title");
    assert_eq!(colour(&own, "Q1"), Some(Rgb(0xFF, 0x00, 0x00)), "category axis");
    assert_eq!(colour(&own, "8"), Some(Rgb(0x00, 0x00, 0xFF)), "value axis");
    assert_eq!(colour(&own, "North"), Some(Rgb(0x00, 0xFF, 0x00)), "legend");
    let inherited = chart(false, Some("123456"));
    for s in ["Revenue", "Q1", "8", "North"] {
        assert_eq!(colour(&inherited, s), Some(Rgb(0x12, 0x34, 0x56)), "{s} takes the chart's colour");
    }
    let plain = chart(false, None);
    for s in ["Revenue", "Q1", "8", "North"] {
        assert_eq!(colour(&plain, s), Some(TEXT), "{s} keeps the default grey");
    }
}

/// Size and weight come from the text properties too: axis labels in their axis's `c:txPr`
/// size, a title that turns bold off, and the chart's own bold for text that states none.
#[test]
fn chart_text_is_sized_and_bold_as_its_text_properties_say() {
    let chart = |space_tx: &str| {
        let plot = format!(
            r#"<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:pPr><a:defRPr b="0"/></a:pPr><a:r><a:t>Plain title</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1200"/></a:pPr></a:p></c:txPr></c:catAx><c:valAx><c:axId val="2"/></c:valAx></c:plotArea><c:legend><c:legendPos val="b"/></c:legend>"#,
            ser(0, "S", None, &["A", "B"], &["4", "8"]),
        );
        let x = format!(r#"<c:chartSpace {NS}><c:chart>{plot}</c:chart><c:spPr/>{space_tx}</c:chartSpace>"#);
        chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &theme(), 300.0, 200.0)
    };
    let look = |items: &[GraphicItem], s: &str| {
        items.iter().find_map(|it| match it {
            GraphicItem::Text { text, bold, size, .. } if text == s => Some((*bold, *size)),
            _ => None,
        })
    };
    let plain = chart("");
    assert_eq!(look(&plain, "Plain title"), Some((false, TITLE_SIZE)));
    let (cat_bold, cat_size) = look(&plain, "A").expect("category label");
    let (_, val_size) = look(&plain, "8").expect("value label");
    assert!(!cat_bold);
    assert!(cat_size > val_size, "the category axis's own size: {cat_size} vs {val_size}");
    let bold = chart(r#"<c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr b="1"/></a:pPr></a:p></c:txPr>"#);
    assert_eq!(look(&bold, "Plain title").map(|l| l.0), Some(false), "the title's own weight wins");
    for s in ["A", "8", "S"] {
        assert_eq!(look(&bold, s).map(|l| l.0), Some(true), "{s} takes the chart's bold");
    }
}

/// A data table lists each series' values under the plot: a header row of the categories, then
/// a row per series with its name and its values. The categories aren't drawn twice.
#[test]
fn a_data_table_lists_each_series_values_under_the_plot() {
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx><c:dTable><c:showHorzBorder val="1"/><c:showVertBorder val="1"/><c:showOutline val="1"/><c:showKeys val="1"/></c:dTable></c:plotArea>"#,
        ser(0, "North", None, &["Q1", "Q2"], &["41", "-13"]),
        ser(1, "South", None, &["Q1", "Q2"], &["27", "33"]),
    );
    let items = chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0);
    let texts = chart_texts(&items);
    let count = |s: &str| texts.iter().filter(|(t, _)| t == s).count();
    // Values that are no axis tick, so each is drawn once.
    for s in ["North", "South", "41", "-13", "27", "33"] {
        assert_eq!(count(s), 1, "{s} in the table: {texts:?}");
    }
    assert_eq!(count("Q1"), 1, "the categories head the table, once");
    let y = |s: &str| texts.iter().find(|(t, _)| t == s).map(|(_, r)| r[1]).unwrap();
    assert!(y("Q1") < y("41") && y("41") < y("27"), "header row, then a row per series");
}

/// Percent stacked columns: the table shows the values as the file has them, not the shares.
#[test]
fn a_data_table_shows_the_file_values_of_percent_stacked_columns() {
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="percentStacked"/><c:overlap val="100"/>{}{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx><c:dTable/></c:plotArea>"#,
        ser(0, "North", None, &["Q1"], &["30"]),
        ser(1, "South", None, &["Q1"], &["90"]),
    );
    let texts = chart_texts(&chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0));
    for s in ["30", "90"] {
        assert!(texts.iter().any(|(t, _)| t == s), "{s} in the table: {texts:?}");
    }
}

/// A data table's name column stays inside the margin reserved for it: a series name wider than
/// that is cut short instead of running off the chart.
#[test]
fn a_long_data_table_name_stays_inside_the_chart() {
    let long = "A very long series name that is much wider than the chart allows for its table";
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx><c:dTable><c:showKeys val="1"/></c:dTable></c:plotArea>"#,
        ser(0, long, None, &["Q1", "Q2"], &["41", "27"]),
    );
    let items = chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0);
    let (name, rect) = chart_texts(&items).into_iter().find(|(t, _)| t.starts_with("A very")).expect("the series name");
    assert!(rect[0] >= 0.0, "the name starts inside the chart: {rect:?}");
    assert!(name.ends_with('…'), "the name is cut short: {name}");
}

/// Many series: the table keeps to its share of the chart instead of squeezing the plot away.
#[test]
fn a_data_table_of_many_series_leaves_room_for_the_plot() {
    let sers: String = (0..40).map(|i| ser(i, &format!("S{i}"), None, &["Q1", "Q2"], &["1", "2"])).collect();
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{sers}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx><c:dTable/></c:plotArea>"#
    );
    let items = chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0);
    let texts = chart_texts(&items);
    assert!(texts.iter().any(|(t, _)| t == "S0"), "the first rows are drawn");
    assert!(!texts.iter().any(|(t, _)| t == "S39"), "rows past the table's room are left out");
    assert!(texts.iter().all(|(_, r)| r[1] + r[3] <= 200.0 + 0.5), "every row inside the chart");
}

/// A legend placed by hand (`c:manualLayout`, edge mode) is drawn where the file puts it, over
/// the chart, rather than in its automatic place.
#[test]
fn a_legend_placed_by_hand_is_drawn_where_the_file_puts_it() {
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx></c:plotArea><c:legend><c:legendPos val="b"/><c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.1"/><c:y val="0.1"/><c:w val="0.4"/><c:h val="0.1"/></c:manualLayout></c:layout></c:legend>"#,
        ser(0, "Sales", None, &["A", "B"], &["1", "2"]),
    );
    let texts = chart_texts(&chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0));
    let (_, r) = texts.iter().find(|(t, _)| t == "Sales").expect("legend entry");
    assert!(r[1] >= 18.0 && r[1] + r[3] <= 42.0, "inside the box 20..40 pt down: {r:?}");
    assert!(r[0] >= 30.0 && r[0] + r[2] <= 150.0, "inside the box 30..150 pt across: {r:?}");
}

/// A column chart with negative values: the category axis crosses the value axis at zero
/// (`c:crosses` autoZero, the default), so its line is drawn there, in the colour and width its
/// `c:spPr` states; its labels sit next to it unless `c:tickLblPos` says `low`, and none with
/// `none`.
#[test]
fn the_category_axis_crosses_at_zero_in_its_own_line() {
    let chart = |tick: &str| {
        let plot = format!(
            r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/>{tick}<c:spPr><a:ln w="19050"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln></c:spPr></c:catAx><c:valAx><c:axId val="2"/></c:valAx></c:plotArea>"#,
            ser(0, "S", Some("FF0000"), &["A", "B"], &["-2", "4"]),
        );
        chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0)
    };
    let items = chart("");
    let texts = chart_texts(&items);
    let zero = texts.iter().find(|(t, _)| t == "0").map(|(_, r)| r[1] + r[3] / 2.0).expect("the 0 tick");
    let axis: Vec<(f32, f32)> = items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, stroke: Some(c), stroke_width, .. } if *c == Rgb::BLACK => match segs.first() {
                Some(PathSeg::Move(_, y)) => Some((*y, *stroke_width)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(axis.len(), 1, "one black axis line: {axis:?}");
    assert!((axis[0].0 - zero).abs() < 0.5, "the axis at zero ({zero}), not the bottom: {axis:?}");
    assert!((axis[0].1 - 1.5).abs() < 0.01, "its own 1.5 pt width");
    let label_top = |items: &[GraphicItem]| chart_texts(items).iter().find(|(t, _)| t == "A").map(|(_, r)| r[1]);
    assert!(label_top(&items).is_some_and(|y| (y - zero).abs() < 10.0), "labels next to the axis");
    let low = chart(r#"<c:tickLblPos val="low"/>"#);
    assert!(label_top(&low).is_some_and(|y| y > zero + 40.0), "low labels under the plot");
    assert!(label_top(&chart(r#"<c:tickLblPos val="none"/>"#)).is_none(), "no labels");
}

/// An axis whose line is `a:noFill` draws no line.
#[test]
fn an_axis_line_without_fill_is_not_drawn() {
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:spPr><a:ln><a:noFill/></a:ln></c:spPr></c:catAx><c:valAx><c:axId val="2"/><c:delete val="1"/></c:valAx></c:plotArea>"#,
        ser(0, "S", Some("FF0000"), &["A", "B"], &["1", "2"]),
    );
    let items = chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0);
    let strokes = items.iter().filter(|it| matches!(it, GraphicItem::Path { stroke: Some(_), .. })).count();
    assert_eq!(strokes, 0, "{items:?}");
}

/// The chart area's gradient (`a:gradFill`) and the plot area's own fill are painted, the plot's
/// over the chart's.
#[test]
fn chart_and_plot_area_fills_are_painted() {
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx><c:spPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></c:spPr></c:plotArea>"#,
        ser(0, "S", Some("FF0000"), &["A", "B"], &["1", "2"]),
    );
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart>{plot}</c:chart><c:spPr><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="DDDDDD"/></a:gs><a:gs pos="100000"><a:srgbClr val="999999"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="1"/></a:gradFill></c:spPr></c:chartSpace>"#
    );
    let items = chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &theme(), 300.0, 200.0);
    let fills: Vec<(&[f32; 4], &Fill)> = items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Fill { rect, fill } => Some((rect, fill)),
            _ => None,
        })
        .collect();
    assert_eq!(fills.len(), 2, "the chart's and the plot's: {fills:?}");
    assert!(matches!(fills[0].1, Fill::Gradient(_)), "the chart area's gradient first");
    assert_eq!(fills[0].0, &[0.0, 0.0, 300.0, 200.0]);
    assert!(matches!(fills[1].1, Fill::Solid { color: Rgb::WHITE, .. }), "then the white plot");
    assert!(fills[1].0[2] < 300.0 && fills[1].0[3] < 200.0, "inside the chart");
    // The chart area isn't also painted flat under its gradient.
    assert!(!items.iter().any(|it| matches!(it, GraphicItem::Shape { fill: Some(_), rect, .. } if rect[2] == 300.0)), "{items:?}");
}

/// A series filled with a gradient (Word's chart styles shade their columns) paints each column
/// with that gradient rather than the gradient's first colour.
#[test]
fn a_gradient_series_fills_its_columns_with_the_gradient() {
    let grad = r#"<c:spPr><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FFCC99"/></a:gs><a:gs pos="100000"><a:srgbClr val="CC6600"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill></c:spPr>"#;
    let ser = ser(0, "S", None, &["A", "B"], &["1", "2"]).replacen("<c:cat>", &format!("{grad}<c:cat>"), 1);
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{ser}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx></c:plotArea>"#
    );
    let items = chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0);
    let shaded = items.iter().filter(|it| matches!(it, GraphicItem::Fill { fill: Fill::Gradient(_), .. })).count();
    assert_eq!(shaded, 2, "both columns shaded");
    let flat = items.iter().filter(|it| matches!(it, GraphicItem::Path { fill: Some(_), .. })).count();
    assert_eq!(flat, 0, "no flat column under them");
}

/// Columns hang from the maximum when the category axis crosses there (`c:crosses` max), and the
/// axis line runs along the top.
#[test]
fn columns_hang_from_the_top_when_the_axis_crosses_at_the_maximum() {
    let plot = format!(
        r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:crosses val="max"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx></c:plotArea>"#,
        ser(0, "S", Some("FF0000"), &["A", "B"], &["1", "2"]),
    );
    let items = chart_items(&whole_chart(&plot), &theme(), 300.0, 200.0);
    let tops: Vec<f32> = items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, fill: Some(c), .. } if *c == Rgb(0xFF, 0, 0) => {
                segs.iter().filter_map(|s| if let PathSeg::Move(_, y) | PathSeg::Line(_, y) = s { Some(*y) } else { None }).reduce(f32::min)
            }
            _ => None,
        })
        .collect();
    assert_eq!(tops.len(), 2, "{items:?}");
    assert!((tops[0] - tops[1]).abs() < 0.5, "both hang from one line: {tops:?}");
}

/// Hostile crossing values, data table flags and layouts draw without a panic.
#[test]
fn hostile_crossings_and_tables_never_panic() {
    for (cat_ax, extra) in [
        (r#"<c:crossesAt val="NaN"/>"#, "<c:dTable/>"),
        (r#"<c:crossesAt val="1e308"/>"#, r#"<c:dTable><c:showKeys val="junk"/></c:dTable>"#),
        (r#"<c:crossesAt val="-1e308"/><c:tickLblPos val="??"/>"#, ""),
        (r#"<c:crosses val="nowhere"/><c:spPr><a:ln w="-99999999999"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln></c:spPr>"#, ""),
    ] {
        let plot = format!(
            r#"<c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/>{cat_ax}</c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:logBase val="10"/></c:scaling></c:valAx>{extra}</c:plotArea><c:legend><c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="5"/><c:y val="-3"/><c:w val="NaN"/></c:manualLayout></c:layout></c:legend>"#,
            ser(0, "S", None, &["A", "B"], &["1", "-2"]),
        );
        for (w, h) in [(300.0, 200.0), (5.0, 5.0)] {
            let _ = chart_items(&whole_chart(&plot), &theme(), w, h);
        }
    }
}
