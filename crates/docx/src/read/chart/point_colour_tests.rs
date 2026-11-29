//! Point and series colours, ported from storytold/wordcraft#5968, #5969, #5980 and #5977:
//! `c:varyColors` on one-series bar, line, scatter and radar charts; the line and marker colours
//! of a point's `c:dPt`; the legend of a one-series chart with a point coloured on its own; and
//! automatic colours past the sixth, shaded and tinted in groups as Word does.

use super::tests::{column_colours, filled, renumbered, ser, space, texts, theme, with_legend};
use super::*;

// `c:varyColors` (#5955), as measured in Word: a one-series chart gives each point its own accent
// unless the series has its own colour; area and filled radar charts never vary; with several
// series only pie does. An absent element counts as true.

/// Accent `k` (0-based) of the test theme.
fn accent(k: usize) -> Rgb {
    theme()[4 + k]
}

/// The legend swatches' colours, in order.
fn swatch_colours(items: &[GraphicItem]) -> Vec<Rgb> {
    items
        .iter()
        .filter_map(|it| if let GraphicItem::Shape { rect, fill, .. } = it { (rect[2] == SWATCH).then_some(*fill).flatten() } else { None })
        .collect()
}

/// The fill colours of the round markers, in order.
fn marker_colours(items: &[GraphicItem]) -> Vec<Rgb> {
    items.iter().filter_map(|it| if let GraphicItem::Shape { kind: ShapeKind::Ellipse, fill, .. } = it { *fill } else { None }).collect()
}

/// The colours of the stroked paths drawn in a theme accent (the series' lines), in order.
fn line_colours(items: &[GraphicItem]) -> Vec<Rgb> {
    let ours = |c: &Rgb| (0..6).any(|k| accent(k) == *c);
    items.iter().filter_map(|it| if let GraphicItem::Path { stroke: Some(c), .. } = it { ours(c).then_some(*c) } else { None }).collect()
}

const CATS: [&str; 3] = ["Q1", "Q2", "Q3"];

fn column_chart(vary: &str, sers: &[String]) -> String {
    format!(
        r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{vary}{}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx>"#,
        sers.concat()
    )
}

#[test]
fn one_series_varies_by_point_when_vary_colors_is_on_or_absent() {
    let one = [ser(0, "S", None, &CATS, &["1", "2", "3"])];
    let varied = vec![accent(0), accent(1), accent(2)];
    for vary in [r#"<c:varyColors val="1"/>"#, r#"<c:varyColors val="true"/>"#, "<c:varyColors/>", ""] {
        let bars: Vec<Rgb> = filled(&chart_items(&space(&column_chart(vary, &one)), &theme(), 300.0, 200.0)).iter().map(|b| b.0).collect();
        assert_eq!(bars, varied, "{vary:?}");
    }
    let off = filled(&chart_items(&space(&column_chart(r#"<c:varyColors val="0"/>"#, &one)), &theme(), 300.0, 200.0));
    assert!(off.iter().all(|b| b.0 == accent(0)), "{off:?}");
}

#[test]
fn an_explicit_series_colour_wins_over_vary_colors() {
    let red = Rgb(0xFF, 0, 0);
    let plot = column_chart(r#"<c:varyColors val="1"/>"#, &[ser(0, "S", Some("FF0000"), &CATS, &["1", "2", "3"])]);
    let items = with_legend(&plot, "r", 300.0, 200.0);
    assert!(filled(&items).iter().all(|b| b.0 == red), "{:?}", filled(&items));
    // The legend still lists the categories, each in the series colour.
    assert_eq!(swatch_colours(&items), vec![red; 3]);
    // Pie too.
    let pie = format!(r#"<c:pieChart><c:varyColors val="1"/>{}</c:pieChart>"#, ser(0, "S", Some("FF0000"), &CATS, &["1", "2", "3"]));
    let slices = filled(&chart_items(&space(&pie), &theme(), 200.0, 150.0));
    assert!(slices.len() == 3 && slices.iter().all(|s| s.0 == red), "{slices:?}");
}

#[test]
fn several_series_area_and_filled_radar_do_not_vary() {
    let vary = r#"<c:varyColors val="1"/>"#;
    let two = [ser(0, "A", None, &CATS, &["1", "2", "3"]), ser(1, "B", None, &CATS, &["3", "2", "1"])];
    let items = with_legend(&column_chart(vary, &two), "r", 300.0, 200.0);
    let bars: Vec<Rgb> = filled(&items).iter().map(|b| b.0).collect();
    assert_eq!(bars, [accent(0), accent(0), accent(0), accent(1), accent(1), accent(1)]);
    assert_eq!(swatch_colours(&items), [accent(0), accent(1)], "the legend lists the series");

    let one = ser(0, "S", None, &CATS, &["1", "2", "3"]);
    let area = format!(
        r#"<c:areaChart><c:grouping val="standard"/>{vary}{one}<c:axId val="1"/><c:axId val="2"/></c:areaChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx>"#
    );
    let items = with_legend(&area, "r", 300.0, 200.0);
    assert_eq!(filled(&items).iter().map(|b| b.0).collect::<Vec<_>>(), [accent(0)]);
    assert_eq!(swatch_colours(&items), [accent(0)]);

    let radar = format!(r#"<c:radarChart><c:radarStyle val="filled"/>{vary}{one}</c:radarChart><c:valAx/>"#);
    let items = with_legend(&radar, "r", 300.0, 220.0);
    assert_eq!(filled(&items).iter().map(|b| b.0).collect::<Vec<_>>(), [accent(0)]);
    assert!(line_colours(&items).iter().all(|c| *c == accent(0)), "{:?}", line_colours(&items));
    assert_eq!(swatch_colours(&items), [accent(0)]);

    // A pie draws only its first series, and still varies with two.
    let pie = format!(r#"<c:pieChart>{vary}{}</c:pieChart>"#, two.concat());
    let slices: Vec<Rgb> = filled(&chart_items(&space(&pie), &theme(), 200.0, 150.0)).iter().map(|s| s.0).collect();
    assert_eq!(slices, [accent(0), accent(1), accent(2)]);
}

#[test]
fn varied_lines_colour_each_segment_by_the_point_it_ends_at() {
    let plot = format!(
        r#"<c:lineChart><c:grouping val="standard"/><c:varyColors val="1"/>{}<c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx>"#,
        ser(0, "S", None, &["a", "b", "c", "d"], &["1", "3", "2", "4"])
    );
    let items = chart_items(&space(&plot), &theme(), 300.0, 200.0);
    assert_eq!(line_colours(&items), [accent(1), accent(2), accent(3)]);
    // Not varied: one line in the series colour.
    let plain = plot.replace(r#"<c:varyColors val="1"/>"#, r#"<c:varyColors val="0"/>"#);
    assert_eq!(line_colours(&chart_items(&space(&plain), &theme(), 300.0, 200.0)), [accent(0)]);
}

/// A one-series scatter chart; `no_line` hides the line so markers are drawn.
fn scatter(vary: &str, no_line: bool) -> String {
    let ln = if no_line { "<c:spPr><a:ln><a:noFill/></a:ln></c:spPr>" } else { "" };
    let s = ser(0, "S", None, &["1", "2", "3"], &["1", "3", "2"]).replace("c:cat>", "c:xVal>").replace("c:val>", "c:yVal>");
    let s = s.replace("</c:tx>", &format!("</c:tx>{ln}"));
    format!(
        r#"<c:scatterChart><c:scatterStyle val="lineMarker"/>{vary}{s}<c:axId val="1"/><c:axId val="2"/></c:scatterChart><c:valAx><c:axId val="1"/></c:valAx><c:valAx><c:axId val="2"/></c:valAx>"#
    )
}

#[test]
fn varied_scatter_charts_colour_markers_and_segments_by_point() {
    let vary = r#"<c:varyColors val="1"/>"#;
    let marks = chart_items(&space(&scatter(vary, true)), &theme(), 300.0, 200.0);
    assert_eq!(marker_colours(&marks), [accent(0), accent(1), accent(2)]);
    let lined = chart_items(&space(&scatter(vary, false)), &theme(), 300.0, 200.0);
    assert_eq!(line_colours(&lined), [accent(1), accent(2)]);
    let plain = chart_items(&space(&scatter(r#"<c:varyColors val="0"/>"#, true)), &theme(), 300.0, 200.0);
    assert_eq!(marker_colours(&plain), [accent(0); 3]);
}

#[test]
fn varied_radar_charts_colour_markers_and_segments_by_point() {
    let one = ser(0, "S", None, &CATS, &["1", "2", "3"]);
    let plot = format!(r#"<c:radarChart><c:radarStyle val="marker"/><c:varyColors val="1"/>{one}</c:radarChart><c:valAx/>"#);
    let items = chart_items(&space(&plot), &theme(), 300.0, 220.0);
    assert_eq!(marker_colours(&items), [accent(0), accent(1), accent(2)]);
    // Each segment in the colour of the point it ends at. Word draws the closing c→a first, then
    // a→b and b→c.
    assert_eq!(line_colours(&items), [accent(0), accent(1), accent(2)]);
    // Two points: Word still draws the closing b→a, under a→b, so b's colour shows.
    let two = ser(0, "S", None, &CATS[..2], &["1", "2"]);
    let plot = format!(r#"<c:radarChart><c:radarStyle val="marker"/><c:varyColors val="1"/>{two}</c:radarChart><c:valAx/>"#);
    let items = chart_items(&space(&plot), &theme(), 300.0, 220.0);
    assert_eq!(line_colours(&items), [accent(0), accent(1)]);
}

// `c:dPt` line and marker colours (#5960): Word saves a varied line, scatter or radar chart with
// each point's colour in `dPt/c:spPr/a:ln` (the segment into the point) and
// `dPt/c:marker/c:spPr` (its marker), not in a fill.

const RED: Rgb = Rgb(0xFF, 0, 0);
const GREEN: Rgb = Rgb(0, 0x80, 0);
const BLUE: Rgb = Rgb(0, 0, 0xFF);

/// A `c:dPt` for point `idx` as Word writes it for a line, scatter or radar series: a marker
/// filled and outlined in `rgb`, and a line in `rgb`.
fn dpt_point(idx: usize, rgb: &str) -> String {
    let solid = format!(r#"<a:solidFill><a:srgbClr val="{rgb}"/></a:solidFill>"#);
    format!(
        r#"<c:dPt><c:idx val="{idx}"/><c:marker><c:spPr>{solid}<a:ln w="9525">{solid}</a:ln></c:spPr></c:marker><c:bubble3D val="0"/><c:spPr><a:ln w="28575" cap="rnd">{solid}<a:round/></a:ln></c:spPr></c:dPt>"#
    )
}

/// `ser` with `dpts` after the series' own properties (before `c:cat` / `c:xVal`).
fn with_dpts(ser: &str, dpts: &str) -> String {
    let at = ser.find("<c:cat>").or_else(|| ser.find("<c:xVal>")).unwrap_or(ser.len());
    format!("{}{dpts}{}", &ser[..at], &ser[at..])
}

/// The colours of the stroked paths drawn in one of `palette`, in order.
fn strokes_in(items: &[GraphicItem], palette: &[Rgb]) -> Vec<Rgb> {
    items.iter().filter_map(|it| if let GraphicItem::Path { stroke: Some(c), .. } = it { palette.contains(c).then_some(*c) } else { None }).collect()
}

fn line_chart(vary: &str, ser: &str) -> String {
    format!(
        r#"<c:lineChart><c:grouping val="standard"/>{vary}{ser}<c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx>"#
    )
}

#[test]
fn a_line_charts_point_line_colours_colour_the_segments_into_them() {
    // As Word saves a varied line chart: every point has its colour in a `c:dPt`.
    let dpts = [dpt_point(0, "FF0000"), dpt_point(1, "008000"), dpt_point(2, "0000FF")].concat();
    let s = with_dpts(&ser(0, "S", None, &CATS, &["1", "3", "2"]), &dpts);
    let items = chart_items(&space(&line_chart(r#"<c:varyColors val="1"/>"#, &s)), &theme(), 300.0, 200.0);
    assert_eq!(strokes_in(&items, &[RED, GREEN, BLUE]), [GREEN, BLUE]);
    assert!(line_colours(&items).is_empty(), "no accent colours: {:?}", line_colours(&items));
    // The legend lists the categories in the points' own colours.
    let legend = with_legend(&line_chart(r#"<c:varyColors val="1"/>"#, &s), "r", 300.0, 200.0);
    assert_eq!(swatch_colours(&legend), [RED, GREEN, BLUE]);

    // One point formatted by hand in a chart that doesn't vary: only the segment into it changes.
    let s = with_dpts(&ser(0, "S", Some("0000FF"), &["a", "b", "c", "d"], &["1", "3", "2", "4"]), &dpt_point(2, "FF0000"));
    let items = chart_items(&space(&line_chart(r#"<c:varyColors val="0"/>"#, &s)), &theme(), 300.0, 200.0);
    assert_eq!(strokes_in(&items, &[RED, BLUE]), [BLUE, RED, BLUE]);
}

#[test]
fn scatter_points_take_their_marker_and_line_colours() {
    let dpts = [dpt_point(0, "FF0000"), dpt_point(1, "008000"), dpt_point(2, "0000FF")].concat();
    // Markers (the series has no line).
    let marks = scatter(r#"<c:varyColors val="1"/>"#, true);
    let marks = marks.replacen("<c:xVal>", &format!("{dpts}<c:xVal>"), 1);
    assert_eq!(marker_colours(&chart_items(&space(&marks), &theme(), 300.0, 200.0)), [RED, GREEN, BLUE]);
    // A line: the segments into points 1 and 2.
    let lined = scatter(r#"<c:varyColors val="1"/>"#, false).replacen("<c:xVal>", &format!("{dpts}<c:xVal>"), 1);
    assert_eq!(strokes_in(&chart_items(&space(&lined), &theme(), 300.0, 200.0), &[RED, GREEN, BLUE]), [GREEN, BLUE]);
    // Not varied, one point formatted: only its marker changes.
    let one = scatter(r#"<c:varyColors val="0"/>"#, true).replacen("<c:xVal>", &format!("{}<c:xVal>", dpt_point(1, "FF0000")), 1);
    assert_eq!(marker_colours(&chart_items(&space(&one), &theme(), 300.0, 200.0)), [accent(0), RED, accent(0)]);
}

#[test]
fn radar_points_take_their_marker_and_line_colours() {
    let dpts = [dpt_point(0, "FF0000"), dpt_point(1, "008000"), dpt_point(2, "0000FF")].concat();
    let s = with_dpts(&ser(0, "S", None, &CATS, &["1", "2", "3"]), &dpts);
    let plot = format!(r#"<c:radarChart><c:radarStyle val="marker"/><c:varyColors val="1"/>{s}</c:radarChart><c:valAx/>"#);
    let items = chart_items(&space(&plot), &theme(), 300.0, 220.0);
    assert_eq!(marker_colours(&items), [RED, GREEN, BLUE]);
    // The closing c→a first, then a→b and b→c.
    assert_eq!(strokes_in(&items, &[RED, GREEN, BLUE]), [RED, GREEN, BLUE]);
    // A filled radar ignores its points' colours in Word: one fill and outline.
    let filled_radar = plot.replace(r#"val="marker""#, r#"val="filled""#);
    let items = chart_items(&space(&filled_radar), &theme(), 300.0, 220.0);
    assert!(strokes_in(&items, &[RED, GREEN, BLUE]).is_empty(), "{:?}", strokes_in(&items, &[RED, GREEN, BLUE]));
    assert_eq!(filled(&items).iter().map(|f| f.0).collect::<Vec<_>>(), [accent(0)]);
}

/// Two `c:dPt` for the same point, as Word reads them (#5969 review, measured): the later one's
/// `c:spPr` and `c:marker` each replace the earlier one's as a whole, and what it doesn't have
/// stays.
#[test]
fn a_second_c_dpt_for_a_point_replaces_only_the_parts_it_has() {
    let solid = |c: &str| format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#);
    let marker = format!(r#"<c:dPt><c:idx val="1"/><c:marker><c:spPr>{}</c:spPr></c:marker></c:dPt>"#, solid("FF0000"));
    let line = format!(r#"<c:dPt><c:idx val="1"/><c:spPr><a:ln w="28575">{}</a:ln></c:spPr></c:dPt>"#, solid("0000FF"));
    let fill = format!(r#"<c:dPt><c:idx val="1"/><c:spPr>{}</c:spPr></c:dPt>"#, solid("FF0000"));
    let off = r#"<c:varyColors val="0"/>"#;
    // A marker, then a line: both.
    let s = with_dpts(&ser(0, "S", None, &CATS, &["1", "2", "3"]), &format!("{marker}{line}"));
    let plot = format!(r#"<c:radarChart><c:radarStyle val="marker"/>{off}{s}</c:radarChart><c:valAx/>"#);
    let items = chart_items(&space(&plot), &theme(), 300.0, 220.0);
    assert_eq!(marker_colours(&items), [accent(0), RED, accent(0)]);
    assert_eq!(strokes_in(&items, &[RED, BLUE]), [BLUE]);
    // A fill, then an outline: the outline's c:spPr replaces the fill.
    let s = with_dpts(&ser(0, "S", None, &CATS, &["1", "2", "3"]), &format!("{fill}{line}"));
    let bars: Vec<Rgb> = filled(&chart_items(&space(&column_chart(off, &[s])), &theme(), 300.0, 200.0)).iter().map(|b| b.0).collect();
    assert_eq!(bars, [accent(0); 3]);
}

#[test]
fn the_legend_of_a_varied_chart_lists_the_categories() {
    let items = with_legend(&column_chart("", &[ser(0, "Sales", None, &CATS, &["1", "2", "3"])]), "r", 300.0, 200.0);
    assert_eq!(swatch_colours(&items), [accent(0), accent(1), accent(2)]);
    assert!(!texts(&items).contains(&"Sales"), "{:?}", texts(&items));
}

// Each part of a `c:dPt` alone (#5980 review; Word's PDFs): a bar's or slice's legend key takes
// only the point's fill (with only an outline, Word fills the key in the automatic colour and
// outlines it), and a fill colours neither a line, scatter or radar marker nor its key (Word
// colours their keys from the point's line and marker).

/// A `c:dPt` for point 1 with only `part` in red: `c:spPr` content.
fn dpt_part(part: &str) -> String {
    let solid = r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#;
    let part = if part == "ln" { format!(r#"<a:ln w="28575">{solid}</a:ln>"#) } else { solid.to_string() };
    format!(r#"<c:dPt><c:idx val="1"/><c:spPr>{part}</c:spPr></c:dPt>"#)
}

#[test]
fn an_outline_alone_leaves_a_bar_or_slice_key_in_its_automatic_colour() {
    let vary = r#"<c:varyColors val="1"/>"#;
    let one = with_dpts(&ser(0, "S", None, &CATS, &["1", "2", "3"]), &dpt_part("ln"));
    for plot in [column_chart(vary, std::slice::from_ref(&one)), format!(r#"<c:pieChart>{vary}{one}</c:pieChart>"#)] {
        let items = with_legend(&plot, "r", 300.0, 200.0);
        assert_eq!(swatch_colours(&items), [accent(0), accent(1), accent(2)], "{plot}");
        assert!(!filled(&items).iter().any(|f| f.0 == RED), "{plot}");
    }
    // A fill colours both.
    let one = with_dpts(&ser(0, "S", None, &CATS, &["1", "2", "3"]), &dpt_part("fill"));
    let items = with_legend(&column_chart(vary, &[one]), "r", 300.0, 200.0);
    assert_eq!(swatch_colours(&items), [accent(0), RED, accent(2)]);
}

#[test]
fn a_fill_alone_colours_no_line_scatter_or_radar_marker_or_key() {
    let vary = r#"<c:varyColors val="1"/>"#;
    let fill = dpt_part("fill");
    let marks = scatter(vary, true).replacen("<c:xVal>", &format!("{fill}<c:xVal>"), 1);
    let s = with_dpts(&ser(0, "S", None, &CATS, &["1", "2", "3"]), &fill);
    let radar = format!(r#"<c:radarChart><c:radarStyle val="marker"/>{vary}{s}</c:radarChart><c:valAx/>"#);
    for plot in [&marks, &radar] {
        let items = with_legend(plot, "r", 300.0, 220.0);
        assert_eq!(marker_colours(&items), [accent(0), accent(1), accent(2)], "{plot}");
        assert_eq!(swatch_colours(&items), [accent(0), accent(1), accent(2)], "{plot}");
    }
    let items = with_legend(&line_chart(vary, &s), "r", 300.0, 200.0);
    assert_eq!(swatch_colours(&items), [accent(0), accent(1), accent(2)]);
    // A line colour alone colours the key (Word draws the key's line in it).
    let s = with_dpts(&ser(0, "S", None, &CATS, &["1", "2", "3"]), &dpt_part("ln"));
    let items = with_legend(&line_chart(vary, &s), "r", 300.0, 200.0);
    assert_eq!(swatch_colours(&items), [accent(0), RED, accent(2)]);
}

// A formatted point and the legend (#5978): in Word, a one-series chart of a kind that can vary
// by point lists its categories in the legend once a point has a colour of its own, even with
// `c:varyColors val="0"`. The other keys keep the series colour.

const OFF: &str = r#"<c:varyColors val="0"/>"#;

/// A red fill for point `idx`, as Word writes it for a bar or column.
fn dpt_fill(idx: usize) -> String {
    format!(
        r#"<c:dPt><c:idx val="{idx}"/><c:invertIfNegative val="0"/><c:bubble3D val="0"/><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></c:spPr></c:dPt>"#
    )
}

#[test]
fn a_point_with_its_own_colour_makes_the_legend_list_the_categories() {
    let s = ser(0, "Sales", None, &CATS, &["1", "2", "3"]);
    let items = with_legend(&column_chart(OFF, &[with_dpts(&s, &dpt_fill(1))]), "r", 300.0, 200.0);
    assert_eq!(swatch_colours(&items), [accent(0), RED, accent(0)]);
    assert!(CATS.iter().all(|c| texts(&items).contains(c)) && !texts(&items).contains(&"Sales"), "{:?}", texts(&items));
    // A line chart's point, coloured in its marker and line.
    let items = with_legend(&line_chart(OFF, &with_dpts(&s, &dpt_point(1, "FF0000"))), "r", 300.0, 200.0);
    assert_eq!(swatch_colours(&items), [accent(0), RED, accent(0)]);
    assert!(!texts(&items).contains(&"Sales"), "{:?}", texts(&items));
}

#[test]
fn a_formatted_point_leaves_the_series_legend_where_word_does() {
    let s = ser(0, "Sales", None, &CATS, &["1", "2", "3"]);
    let red = with_dpts(&s, &dpt_fill(1));
    // One key, the series (the categories are also axis labels, so count keys, not texts).
    let series_legend = |plot: &str| {
        let items = with_legend(plot, "r", 300.0, 200.0);
        swatch_colours(&items).len() == 1 && texts(&items).contains(&"Sales")
    };
    // Area and filled radar charts never vary by point.
    let area = format!(
        r#"<c:areaChart><c:grouping val="standard"/>{OFF}{red}<c:axId val="1"/><c:axId val="2"/></c:areaChart><c:catAx><c:axId val="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx>"#
    );
    assert!(series_legend(&area));
    assert!(series_legend(&format!(r#"<c:radarChart><c:radarStyle val="filled"/>{OFF}{red}</c:radarChart><c:valAx/>"#)));
    // A `c:dPt` without a colour.
    let plain = r#"<c:dPt><c:idx val="1"/><c:invertIfNegative val="0"/><c:bubble3D val="0"/></c:dPt>"#;
    assert!(series_legend(&column_chart(OFF, &[with_dpts(&s, plain)])));
    // Two series.
    let items = with_legend(&column_chart(OFF, &[red, ser(1, "Costs", None, &CATS, &["2", "1", "3"])]), "r", 300.0, 200.0);
    assert_eq!(swatch_colours(&items).len(), 2);
    assert!(texts(&items).contains(&"Sales") && texts(&items).contains(&"Costs"), "{:?}", texts(&items));
}

// Automatic colours from six on (#5961): Word splits N automatic colours into G = N / 6 + 1
// groups of the six accents and shades the early groups and tints the late ones, in linear RGB.
// The expected colours are Word's own, from its PDF output (Office 2023 theme, as `theme()`),
// to within 1/255.

/// The slice colours of a pie of `n` equal slices with no `c:dPt`.
fn pie_colours(n: usize) -> Vec<Rgb> {
    let cats: Vec<String> = (1..=n).map(|k| format!("C{k}")).collect();
    let cats: Vec<&str> = cats.iter().map(String::as_str).collect();
    let plot = format!(r#"<c:pieChart><c:varyColors val="1"/>{}</c:pieChart>"#, ser(0, "S", None, &cats, &vec!["1"; n]));
    filled(&chart_items(&space(&plot), &theme(), 300.0, 300.0)).iter().map(|f| f.0).collect()
}

fn hex(c: u32) -> Rgb {
    Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

#[test]
fn automatic_point_colours_from_six_on_are_shaded_and_tinted() {
    let accent = |k: usize| theme()[4 + k];
    // Up to five: the plain accents.
    assert_eq!(pie_colours(5), (0..5).map(accent).collect::<Vec<_>>());
    // Six already makes two groups: all six shaded 76.7%.
    let six = pie_colours(6);
    assert_eq!((six[0], six[5]), (hex(0x115473), hex(0x449428)));
    // 13: shaded 65%, plain, then tinted 65%.
    let thirteen = pie_colours(13);
    assert_eq!(thirteen.len(), 13);
    assert_eq!(
        [thirteen[0], thirteen[5], thirteen[6], thirteen[11], thirteen[12]],
        [hex(0x0F4E6A), hex(0x3F8924), accent(0), accent(5), hex(0xA1AFBB)]
    );
    // A point's own colour is never shaded.
    let cats: Vec<String> = (1..=7).map(|k| format!("C{k}")).collect();
    let cats: Vec<&str> = cats.iter().map(String::as_str).collect();
    let s = ser(0, "S", None, &cats, &["1"; 7]);
    let at = s.find("<c:cat>").unwrap_or(s.len());
    let red = r#"<c:dPt><c:idx val="0"/><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></c:spPr></c:dPt>"#;
    let plot = format!(r#"<c:pieChart><c:varyColors val="1"/>{}{red}{}</c:pieChart>"#, &s[..at], &s[at..]);
    assert_eq!(filled(&chart_items(&space(&plot), &theme(), 300.0, 300.0))[0].0, Rgb(0xFF, 0, 0));
}

#[test]
fn automatic_series_colours_are_grouped_by_the_highest_c_idx() {
    let accent = |k: usize| theme()[4 + k];
    // 13 series, idx 0…12: as 13 points.
    let sers: Vec<String> = (0..13).map(|k| ser(k, &format!("S{k}"), None, &["Q1"], &["1"])).collect();
    let bars = column_colours(&sers).0;
    assert_eq!([bars[0], bars[6], bars[12]], [hex(0x0F4E6A), accent(0), hex(0xA1AFBB)]);
    // idx 0 and 7: the count is 8, two groups, so idx 0 is shaded and idx 7 is accent2 tinted.
    let a = ser(0, "A", None, &["Q1"], &["1"]);
    let b = ser(1, "B", None, &["Q1"], &["2"]);
    let gap = [a.clone(), renumbered(&b, r#"<c:idx val="7"/><c:order val="1"/>"#)];
    assert_eq!(column_colours(&gap).0, [hex(0x115473), hex(0xEEA28B)]);
    // A lone series with idx 7: the same tinted accent2.
    let lone = [renumbered(&a, r#"<c:idx val="7"/><c:order val="0"/>"#)];
    assert_eq!(column_colours(&lone).0, [hex(0xEEA28B)]);
    // A series' own colour is never shaded.
    let own = [ser(0, "A", Some("FF0000"), &["Q1"], &["1"]), renumbered(&b, r#"<c:idx val="7"/><c:order val="1"/>"#)];
    assert_eq!(column_colours(&own).0, [Rgb(0xFF, 0, 0), hex(0xEEA28B)]);
}
