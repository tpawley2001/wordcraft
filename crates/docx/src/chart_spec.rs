//! Charts WordCraft makes ([`ChartSpec`]) as chart parts (ECMA-376 Part 1 §21.2) and back.
//!
//! [`chart_xml`] writes a `c:chartSpace` with the data as literals in the part itself
//! (`c:strLit`, `c:numLit`): no embedded workbook (`c:externalData`) and no external references.
//! [`chart_items`] draws a chart through the same code that draws chart parts read from files.
//! [`spec_of`] turns a chart part back into the model only when writing that model again gives
//! the same markup, so a chart with anything the model leaves out stays as it was read.

use wordcraft_doc::chart::{
    AxisTitles, ChartSeries, ChartSpec, ChartType, DataTable, ErrorBars, Gridlines, LegendPos, MAX_POINTS, MAX_SERIES, Trendline, ValueAxis,
};
use wordcraft_doc::graphic::GraphicItem;
use wordcraft_doc::props::Rgb;

use crate::xml::{self, El, MAX_DEPTH, Node, W};

const NS_C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Content type of a chart part.
pub(crate) const CHART_CT: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
/// `a:graphicData` URI of a chart.
pub(crate) const CHART_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
/// Axis ids (any pair of distinct numbers will do; Word keeps them).
const CAT_AX: &str = "500000001";
const VAL_AX: &str = "500000002";
/// The number format of a 100% stacked chart's value axis (0% to 100%).
const PERCENT: &str = "0%";

/// The chart part for `spec`: a complete XML document, written as [`ChartSpec::sanitize`] leaves
/// it (a value that isn't finite is a gap).
pub fn chart_xml(spec: &ChartSpec) -> String {
    chart_part(spec).0
}

/// [`chart_xml`], and whether the chart limits left series or points of `spec` out of it.
pub(crate) fn chart_part(spec: &ChartSpec) -> (String, bool) {
    let kept = bounded(spec);
    let points = spec.series.iter().map(|s| s.values.len()).max().unwrap_or(0).max(spec.categories.len());
    let cut = kept.series.len() < spec.series.len() || kept.points() < points;
    (write_chart(&kept), cut)
}

fn write_chart(spec: &ChartSpec) -> String {
    let mut w = W::new();
    w.open("c:chartSpace", &[("xmlns:c", NS_C), ("xmlns:a", NS_A), ("xmlns:r", NS_R)]);
    w.empty("c:roundedCorners", &[("val", "0")]);
    w.open("c:chart", &[]);
    if let Some(t) = &spec.title {
        w.open("c:title", &[]);
        w.open("c:tx", &[]);
        w.open("c:rich", &[]);
        w.empty("a:bodyPr", &[]);
        w.empty("a:lstStyle", &[]);
        w.open("a:p", &[]);
        w.open("a:r", &[]);
        w.leaf("a:t", &[], t);
        w.close("a:r");
        w.close("a:p");
        w.close("c:rich");
        w.close("c:tx");
        w.empty("c:overlay", &[("val", "0")]);
        w.close("c:title");
    }
    w.empty("c:autoTitleDeleted", &[("val", if spec.title.is_some() { "0" } else { "1" })]);
    w.open("c:plotArea", &[]);
    w.empty("c:layout", &[]);
    plot(&mut w, spec);
    w.close("c:plotArea");
    if let Some(pos) = spec.legend {
        w.open("c:legend", &[]);
        let p = match pos {
            LegendPos::Right => "r",
            LegendPos::Left => "l",
            LegendPos::Top => "t",
            LegendPos::Bottom => "b",
        };
        w.empty("c:legendPos", &[("val", p)]);
        w.empty("c:overlay", &[("val", "0")]);
        w.close("c:legend");
    }
    w.empty("c:plotVisOnly", &[("val", "1")]);
    w.empty("c:dispBlanksAs", &[("val", "gap")]);
    w.close("c:chart");
    // A white chart area without a border, in the document's own background colour.
    w.open("c:spPr", &[]);
    w.open("a:solidFill", &[]);
    w.empty("a:schemeClr", &[("val", "bg1")]);
    w.close("a:solidFill");
    w.open("a:ln", &[]);
    w.empty("a:noFill", &[]);
    w.close("a:ln");
    w.close("c:spPr");
    w.close("c:chartSpace");
    w.s
}

/// `spec` held to the chart limits. A model deserialised as is (a `.json` document) never went
/// through [`ChartSpec::sanitize`], and every series repeats every category, so its size would
/// multiply (#3648). Only what the limits keep is copied before sanitizing.
fn bounded(spec: &ChartSpec) -> ChartSpec {
    ChartSpec {
        kind: spec.kind,
        categories: spec.categories.iter().take(MAX_POINTS).cloned().collect(),
        series: spec
            .series
            .iter()
            .take(MAX_SERIES)
            .map(|s| ChartSeries { name: s.name.clone(), values: s.values.iter().take(MAX_POINTS).copied().collect(), trendline: s.trendline })
            .collect(),
        title: spec.title.clone(),
        legend: spec.legend,
        data_labels: spec.data_labels,
        value_axis: spec.value_axis.clone(),
        axis_titles: spec.axis_titles.clone(),
        gridlines: spec.gridlines,
        data_table: spec.data_table,
        drop_lines: spec.drop_lines,
        high_low_lines: spec.high_low_lines,
        up_down_bars: spec.up_down_bars,
        error_bars: spec.error_bars,
    }
    .sanitized()
}

/// What `spec` draws as, `w` × `h` points, in the colours of `theme` (series take the accents in
/// turn). Empty when the chart has no series.
pub fn chart_items(spec: &ChartSpec, theme: &[Rgb], w: f32, h: f32) -> Vec<GraphicItem> {
    match xml::parse(chart_xml(spec).as_bytes()) {
        Ok(space) => crate::read::chart::chart_items(&space, theme, w, h),
        Err(_) => Vec::new(),
    }
}

/// The chart type element and the series in it, then the axes.
fn plot(w: &mut W, spec: &ChartSpec) {
    let k = spec.kind;
    let el = open_type(w, k);
    w.empty("c:varyColors", &[("val", if k.is_round() { "1" } else { "0" })]);
    // Pie and doughnut charts show the first series; the others are kept for other types.
    for (i, s) in spec.series.iter().enumerate() {
        series(w, spec, i, s);
    }
    if spec.data_labels {
        w.open("c:dLbls", &[]);
        for (name, on) in [
            ("c:showLegendKey", false),
            ("c:showVal", true),
            ("c:showCatName", false),
            ("c:showSerName", false),
            ("c:showPercent", false),
            ("c:showBubbleSize", false),
        ] {
            w.empty(name, &[("val", if on { "1" } else { "0" })]);
        }
        w.close("c:dLbls");
    }
    // Lines and up/down bars (ECMA-376 Part 1 §21.2.2.97 `c:lineChart`: after the series and
    // `c:dLbls`: dropLines, hiLowLines, upDownBars; §21.2.2.5 `c:areaChart`: dropLines).
    if spec.drop_lines && k.takes_drop_lines() {
        w.empty("c:dropLines", &[]);
    }
    if k.takes_high_low_lines() {
        if spec.high_low_lines {
            w.empty("c:hiLowLines", &[]);
        }
        if up_down_bars(spec) {
            w.open("c:upDownBars", &[]);
            w.empty("c:gapWidth", &[("val", "150")]);
            w.empty("c:upBars", &[]);
            w.empty("c:downBars", &[]);
            w.close("c:upDownBars");
        }
    }
    type_settings(w, k);
    if !k.is_round() {
        w.empty("c:axId", &[("val", CAT_AX)]);
        w.empty("c:axId", &[("val", VAL_AX)]);
    }
    w.close(el);
    // The axis drawn across the bottom has the horizontal title and the vertical gridlines; the
    // one drawn up the left side the vertical (turned) title and the horizontal gridlines.
    let (t, g) = (&spec.axis_titles, spec.gridlines);
    // A 100% chart's value axis is labelled 0% to 100% unless it has a format of its own.
    let auto_format = if k.is_percent() { Some(PERCENT) } else { None };
    let across = Look { title: t.horizontal.as_deref(), turned: false, major: g.major_vertical, minor: g.minor_vertical, auto_format };
    let up = Look { title: t.vertical.as_deref(), turned: true, major: g.major_horizontal, minor: g.minor_horizontal, auto_format };
    match k {
        ChartType::Pie | ChartType::Doughnut => {}
        ChartType::Scatter => {
            value_axis(w, CAT_AX, VAL_AX, "b", &across, "midCat", &ValueAxis::default());
            value_axis(w, VAL_AX, CAT_AX, "l", &up, "midCat", &spec.value_axis);
        }
        _ if k.is_across() => {
            category_axis(w, "l", &up);
            value_axis(w, VAL_AX, CAT_AX, "b", &across, "between", &spec.value_axis);
        }
        _ => {
            category_axis(w, "b", &across);
            value_axis(w, VAL_AX, CAT_AX, "l", &up, "between", &spec.value_axis);
        }
    }
    // The data table follows the axes (ECMA-376 Part 1 §21.2.2.145 `c:plotArea`, §21.2.2.54).
    if let Some(t) = spec.data_table.filter(|_| k.takes_data_table()) {
        w.open("c:dTable", &[]);
        w.empty("c:showHorzBorder", &[("val", "1")]);
        w.empty("c:showVertBorder", &[("val", "1")]);
        w.empty("c:showOutline", &[("val", "1")]);
        w.empty("c:showKeys", &[("val", if t.keys { "1" } else { "0" })]);
        w.close("c:dTable");
    }
}

/// Open the chart type element (`c:barChart`…) for `k` and write what comes before its series:
/// bar direction, grouping, radar or scatter style. Returns the element's name.
fn open_type(w: &mut W, k: ChartType) -> &'static str {
    let el = if k.is_bar() {
        "c:barChart"
    } else if k.is_line() {
        "c:lineChart"
    } else if k.is_area() {
        "c:areaChart"
    } else if k.is_radar() {
        "c:radarChart"
    } else {
        match k {
            ChartType::Pie => "c:pieChart",
            ChartType::Doughnut => "c:doughnutChart",
            _ => "c:scatterChart",
        }
    };
    let stacked = k.is_stacked();
    // ECMA-376 Part 1 §21.2.3.17 ST_Grouping.
    let grouping = match (k.is_percent(), stacked) {
        (true, _) => "percentStacked",
        (false, true) => "stacked",
        (false, false) if k.is_bar() => "clustered",
        (false, false) => "standard",
    };
    w.open(el, &[]);
    if k.is_bar() {
        w.empty("c:barDir", &[("val", if k.is_across() { "bar" } else { "col" })]);
        w.empty("c:grouping", &[("val", grouping)]);
    } else if k.is_line() || k.is_area() {
        w.empty("c:grouping", &[("val", grouping)]);
    } else if k.is_radar() {
        // §21.2.2.153: Office requires the style ([MS-OI29500] 2.1.1531); plain Radar is the
        // marker style with each series' markers off.
        w.empty("c:radarStyle", &[("val", if k == ChartType::RadarFilled { "filled" } else { "marker" })]);
    } else if k == ChartType::Scatter {
        w.empty("c:scatterStyle", &[("val", "lineMarker")]);
    }
    el
}

/// What comes after a chart type element's series and lines: bar gaps and overlap, line
/// markers, the first slice's angle and the doughnut hole.
fn type_settings(w: &mut W, k: ChartType) {
    if k.is_bar() {
        w.empty("c:gapWidth", &[("val", "150")]);
        if k.is_stacked() {
            w.empty("c:overlap", &[("val", "100")]);
        }
    } else if k.is_line() {
        w.empty("c:marker", &[("val", "1")]);
    } else if k == ChartType::Pie {
        w.empty("c:firstSliceAng", &[("val", "0")]);
    } else if k == ChartType::Doughnut {
        w.empty("c:firstSliceAng", &[("val", "0")]);
        w.empty("c:holeSize", &[("val", "50")]);
    }
}

/// Whether the chart part shows up/down bars: a line chart with at least two series.
fn up_down_bars(spec: &ChartSpec) -> bool {
    spec.up_down_bars && spec.kind.takes_high_low_lines() && spec.series.len() >= 2
}

/// A series' trendline (ECMA-376 Part 1 §21.2.2.211; order: trendlineType, period, forward,
/// dispRSqr, dispEq). R² and the equation are written as off: left out, they read as shown.
fn trendline(w: &mut W, t: Trendline) {
    w.open("c:trendline", &[]);
    let ty = match t {
        Trendline::Linear | Trendline::LinearForecast => "linear",
        Trendline::Exponential => "exp",
        Trendline::MovingAverage => "movingAvg",
    };
    w.empty("c:trendlineType", &[("val", ty)]);
    match t {
        Trendline::MovingAverage => w.empty("c:period", &[("val", "2")]),
        Trendline::LinearForecast => w.empty("c:forward", &[("val", "2")]),
        Trendline::Linear | Trendline::Exponential => {}
    }
    w.empty("c:dispRSqr", &[("val", "0")]);
    w.empty("c:dispEq", &[("val", "0")]);
    w.close("c:trendline");
}

/// The trendline [`trendline`] writes as `e`, if it is one of those.
fn trendline_of(e: &El) -> Option<Trendline> {
    let val = |n: &str| e.child(n).and_then(|c| c.attr("val"));
    match (val("c:trendlineType")?, val("c:period"), val("c:forward")) {
        ("linear", None, None) => Some(Trendline::Linear),
        ("linear", None, Some(_)) => Some(Trendline::LinearForecast),
        ("exp", None, None) => Some(Trendline::Exponential),
        ("movingAvg", Some(_), None) => Some(Trendline::MovingAverage),
        _ => None,
    }
}

/// A series' error bars (ECMA-376 Part 1 §21.2.2.55; order: errDir, errBarType, errValType,
/// noEndCap, plus, minus, val). Office saves `c:errDir` only on line and scatter series
/// ([MS-OI29500] §21.2.2.57): a line series gets y bars, a scatter series x and y bars.
fn error_bars(w: &mut W, k: ChartType, e: ErrorBars) {
    let dirs: &[Option<&str>] = match k {
        _ if k.is_line() => &[Some("y")],
        ChartType::Scatter => &[Some("x"), Some("y")],
        _ => &[None],
    };
    let (ty, val) = match e {
        ErrorBars::StandardError => ("stdErr", None),
        ErrorBars::Percentage => ("percentage", Some("5")),
        ErrorBars::StandardDeviation => ("stdDev", Some("1")),
    };
    for dir in dirs {
        w.open("c:errBars", &[]);
        if let Some(d) = dir {
            w.empty("c:errDir", &[("val", d)]);
        }
        w.empty("c:errBarType", &[("val", "both")]);
        w.empty("c:errValType", &[("val", ty)]);
        w.empty("c:noEndCap", &[("val", "0")]);
        if let Some(v) = val {
            w.empty("c:val", &[("val", v)]);
        }
        w.close("c:errBars");
    }
}

/// The error bars [`error_bars`] writes as `e`, if they are one of those (the rest of the part is
/// checked by writing it again).
fn error_bars_of(e: &El) -> Option<ErrorBars> {
    let val = |n: &str| e.child(n).and_then(|c| c.attr("val"));
    match (val("c:errValType")?, val("c:val")) {
        ("stdErr", None) => Some(ErrorBars::StandardError),
        ("percentage", Some("5")) => Some(ErrorBars::Percentage),
        ("stdDev", Some("1")) => Some(ErrorBars::StandardDeviation),
        _ => None,
    }
}

/// What an axis shows besides its scale: its title (`turned` for the vertical axis's, read bottom
/// to top) and its major and minor gridlines, and for a value axis the number format it has when
/// none is set.
struct Look<'a> {
    title: Option<&'a str>,
    turned: bool,
    major: bool,
    minor: bool,
    auto_format: Option<&'a str>,
}

/// An axis's gridlines and title, in their place in `c:catAx` / `c:valAx` (ECMA-376 Part 1
/// §21.2.2.25, §21.2.2.226: after `c:axPos`, before `c:numFmt`).
fn axis_look(w: &mut W, look: &Look) {
    if look.major {
        w.empty("c:majorGridlines", &[]);
    }
    if look.minor {
        w.empty("c:minorGridlines", &[]);
    }
    if let Some(t) = look.title {
        w.open("c:title", &[]);
        w.open("c:tx", &[]);
        w.open("c:rich", &[]);
        if look.turned {
            w.empty("a:bodyPr", &[("rot", "-5400000"), ("vert", "horz")]);
        } else {
            w.empty("a:bodyPr", &[]);
        }
        w.empty("a:lstStyle", &[]);
        w.open("a:p", &[]);
        w.open("a:r", &[]);
        w.leaf("a:t", &[], t);
        w.close("a:r");
        w.close("a:p");
        w.close("c:rich");
        w.close("c:tx");
        w.empty("c:overlay", &[("val", "0")]);
        w.close("c:title");
    }
}

/// One `c:ser` (ECMA-376 element order: idx, order, tx, spPr, marker, trendline, errBars, cat/xVal, val/yVal, smooth).
fn series(w: &mut W, spec: &ChartSpec, i: usize, s: &ChartSeries) {
    let k = spec.kind;
    let i = i.to_string();
    w.open("c:ser", &[]);
    w.empty("c:idx", &[("val", &i)]);
    w.empty("c:order", &[("val", &i)]);
    if !s.name.is_empty() {
        w.open("c:tx", &[]);
        w.leaf("c:v", &[], &s.name);
        w.close("c:tx");
    }
    match k {
        // Markers only: the series has no line.
        ChartType::Scatter => {
            w.open("c:spPr", &[]);
            w.open("a:ln", &[("w", "19050")]);
            w.empty("a:noFill", &[]);
            w.close("a:ln");
            w.close("c:spPr");
        }
        _ if k.is_bar() => w.empty("c:invertIfNegative", &[("val", "0")]),
        // Lines without markers ([MS-OI29500] 2.1.1593: a radar series' marker settings win
        // over the radar style).
        _ if k.is_line() || k == ChartType::Radar => {
            w.open("c:marker", &[]);
            w.empty("c:symbol", &[("val", "none")]);
            w.close("c:marker");
        }
        _ => {}
    }
    // After `c:dLbls` (none here), before `c:errBars` and the categories.
    if let Some(t) = s.trendline.filter(|_| k.takes_trendline()) {
        trendline(w, t);
    }
    if let Some(e) = spec.error_bars.filter(|_| k.takes_error_bars()) {
        error_bars(w, k, e);
    }
    if k == ChartType::Scatter {
        let xs: Option<Vec<Option<f64>>> = spec
            .categories
            .iter()
            .map(|c| if c.is_empty() { Some(None) } else { c.parse::<f64>().ok().filter(|v| v.is_finite()).map(Some) })
            .collect();
        w.open("c:xVal", &[]);
        match xs {
            Some(xs) => num_lit(w, &xs),
            None => str_lit(w, &spec.categories),
        }
        w.close("c:xVal");
        w.open("c:yVal", &[]);
        num_lit(w, &s.values);
        w.close("c:yVal");
    } else {
        w.open("c:cat", &[]);
        str_lit(w, &spec.categories);
        w.close("c:cat");
        w.open("c:val", &[]);
        num_lit(w, &s.values);
        w.close("c:val");
    }
    if k.is_line() || k == ChartType::Scatter {
        w.empty("c:smooth", &[("val", "0")]);
    }
    w.close("c:ser");
}

fn str_lit(w: &mut W, items: &[String]) {
    w.open("c:strLit", &[]);
    w.empty("c:ptCount", &[("val", &items.len().to_string())]);
    for (i, s) in items.iter().enumerate().filter(|(_, s)| !s.is_empty()) {
        w.open("c:pt", &[("idx", &i.to_string())]);
        w.leaf("c:v", &[], s);
        w.close("c:pt");
    }
    w.close("c:strLit");
}

fn num_lit(w: &mut W, values: &[Option<f64>]) {
    w.open("c:numLit", &[]);
    w.leaf("c:formatCode", &[], "General");
    w.empty("c:ptCount", &[("val", &values.len().to_string())]);
    for (i, v) in values.iter().enumerate() {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            w.open("c:pt", &[("idx", &i.to_string())]);
            w.leaf("c:v", &[], &num(v));
            w.close("c:pt");
        }
    }
    w.close("c:numLit");
}

/// A value as the shortest text that reads back as the same number.
fn num(v: f64) -> String {
    if v == 0.0 { "0".to_string() } else { format!("{v}") }
}

fn category_axis(w: &mut W, pos: &str, look: &Look) {
    w.open("c:catAx", &[]);
    w.empty("c:axId", &[("val", CAT_AX)]);
    w.open("c:scaling", &[]);
    w.empty("c:orientation", &[("val", "minMax")]);
    w.close("c:scaling");
    w.empty("c:delete", &[("val", "0")]);
    w.empty("c:axPos", &[("val", pos)]);
    axis_look(w, look);
    w.empty("c:majorTickMark", &[("val", "none")]);
    w.empty("c:minorTickMark", &[("val", "none")]);
    w.empty("c:tickLblPos", &[("val", "nextTo")]);
    w.empty("c:crossAx", &[("val", VAL_AX)]);
    w.empty("c:crosses", &[("val", "autoZero")]);
    w.empty("c:auto", &[("val", "1")]);
    w.empty("c:lblAlgn", &[("val", "ctr")]);
    w.empty("c:lblOffset", &[("val", "100")]);
    w.empty("c:noMultiLvlLbl", &[("val", "0")]);
    w.close("c:catAx");
}

/// A value axis: with major gridlines it has no axis line, else it has its line (`look` gives its
/// gridlines and title); `set` gives its bounds (ECMA-376 Part 1 §21.2.2.164 `c:scaling`: orientation, max, min), major
/// unit (§21.2.2.100) and number format (§21.2.2.121), each written only when not automatic;
/// `look.auto_format` is the number format written when `set` has none.
fn value_axis(w: &mut W, id: &str, cross: &str, pos: &str, look: &Look, between: &str, set: &ValueAxis) {
    let grid = look.major;
    w.open("c:valAx", &[]);
    w.empty("c:axId", &[("val", id)]);
    w.open("c:scaling", &[]);
    w.empty("c:orientation", &[("val", "minMax")]);
    if let Some(v) = set.max {
        w.empty("c:max", &[("val", &num(v))]);
    }
    if let Some(v) = set.min {
        w.empty("c:min", &[("val", &num(v))]);
    }
    w.close("c:scaling");
    w.empty("c:delete", &[("val", "0")]);
    w.empty("c:axPos", &[("val", pos)]);
    axis_look(w, look);
    if let Some(f) = &set.number_format {
        w.empty("c:numFmt", &[("formatCode", f), ("sourceLinked", "0")]);
    } else if let Some(f) = look.auto_format {
        // An automatic format, linked to the source as Word writes it.
        w.empty("c:numFmt", &[("formatCode", f), ("sourceLinked", "1")]);
    }
    w.empty("c:majorTickMark", &[("val", "none")]);
    w.empty("c:minorTickMark", &[("val", "none")]);
    w.empty("c:tickLblPos", &[("val", "nextTo")]);
    if grid {
        w.open("c:spPr", &[]);
        w.open("a:ln", &[]);
        w.empty("a:noFill", &[]);
        w.close("a:ln");
        w.close("c:spPr");
    }
    w.empty("c:crossAx", &[("val", cross)]);
    w.empty("c:crosses", &[("val", "autoZero")]);
    w.empty("c:crossBetween", &[("val", between)]);
    if let Some(v) = set.major_unit {
        w.empty("c:majorUnit", &[("val", &num(v))]);
    }
    w.close("c:valAx");
}

/// The chart a chart part holds, when the part is exactly what [`chart_xml`] writes for it (so
/// editing and saving it loses nothing). `None` for any other chart.
pub(crate) fn spec_of(space: &El) -> Option<ChartSpec> {
    let chart = space.child("c:chart")?;
    let plot = chart.child("c:plotArea")?;
    let ty = plot.els().find(|e| e.name.ends_with("Chart"))?;
    let val = |e: &El, n: &str| e.child(n).and_then(|c| c.attr("val")).map(str::to_string);
    // By grouping: (plain, stacked, 100% stacked).
    let grouped = |[plain, stacked, percent]: [ChartType; 3]| match val(ty, "c:grouping").as_deref() {
        Some("stacked") => stacked,
        Some("percentStacked") => percent,
        _ => plain,
    };
    // Plain radar is the marker style with the series' markers off.
    let no_markers =
        ty.children("c:ser").next().and_then(|s| s.child("c:marker")).and_then(|m| m.child("c:symbol")).and_then(|s| s.attr("val")) == Some("none");
    let kind = match ty.name.as_str() {
        "c:barChart" if val(ty, "c:barDir").as_deref() == Some("bar") => grouped([ChartType::Bar, ChartType::BarStacked, ChartType::BarPercent]),
        "c:barChart" => grouped([ChartType::Column, ChartType::ColumnStacked, ChartType::ColumnPercent]),
        "c:lineChart" => grouped([ChartType::Line, ChartType::LineStacked, ChartType::LinePercent]),
        "c:areaChart" => grouped([ChartType::Area, ChartType::AreaStacked, ChartType::AreaPercent]),
        "c:radarChart" => match val(ty, "c:radarStyle").as_deref() {
            Some("filled") => ChartType::RadarFilled,
            Some("marker") if no_markers => ChartType::Radar,
            Some("marker") => ChartType::RadarMarkers,
            _ => return None,
        },
        "c:pieChart" => ChartType::Pie,
        "c:doughnutChart" => ChartType::Doughnut,
        "c:scatterChart" => ChartType::Scatter,
        _ => return None,
    };
    let scatter = kind == ChartType::Scatter;
    let sers: Vec<&El> = ty.children("c:ser").take(wordcraft_doc::chart::MAX_SERIES + 1).collect();
    // More than the model holds can't be the same chart: don't build it to find out.
    let count = |s: &&El| s.find("c:ptCount").and_then(|c| c.attr("val")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let longest = sers.iter().map(count).max().unwrap_or(0);
    if sers.len() > wordcraft_doc::chart::MAX_SERIES
        || longest > wordcraft_doc::chart::MAX_POINTS
        || sers.len().saturating_mul(longest) > wordcraft_doc::chart::MAX_CELLS
    {
        return None;
    }
    let categories = sers.first().and_then(|s| s.child(if scatter { "c:xVal" } else { "c:cat" })).map(literal).unwrap_or_default();
    let series = sers
        .iter()
        .map(|s| ChartSeries {
            name: s.child("c:tx").and_then(|t| t.child("c:v")).map(|v| v.text()).unwrap_or_default(),
            values: s
                .child(if scatter { "c:yVal" } else { "c:val" })
                .map(literal)
                .unwrap_or_default()
                .iter()
                .map(|v| v.parse::<f64>().ok().filter(|v| v.is_finite()))
                .collect(),
            trendline: s.child("c:trendline").and_then(trendline_of),
        })
        .collect();
    let title = chart.child("c:title").and_then(|t| t.find("a:t")).map(|t| t.text());
    let legend = chart.child("c:legend").map(|l| match val(l, "c:legendPos").as_deref() {
        Some("l") => LegendPos::Left,
        Some("t") => LegendPos::Top,
        Some("b") => LegendPos::Bottom,
        _ => LegendPos::Right,
    });
    let data_labels = ty.child("c:dLbls").and_then(|d| d.child("c:showVal")).and_then(|v| v.attr("val")) == Some("1");
    let value_axis = axis_of(plot, kind).unwrap_or_default();
    let (axis_titles, gridlines) = looks_of(plot, kind);
    let data_table = plot.child("c:dTable").map(|t| DataTable { keys: val(t, "c:showKeys").as_deref() == Some("1") });
    let spec = ChartSpec {
        kind,
        categories,
        series,
        title,
        legend,
        data_labels,
        value_axis,
        axis_titles,
        gridlines,
        data_table,
        drop_lines: ty.child("c:dropLines").is_some(),
        high_low_lines: ty.child("c:hiLowLines").is_some(),
        up_down_bars: ty.child("c:upDownBars").is_some(),
        error_bars: sers.first().and_then(|s| s.child("c:errBars")).and_then(error_bars_of),
    }
    .sanitized();
    // Editable only when nothing would be lost: writing the model again gives the same part.
    let again = xml::parse(chart_xml(&spec).as_bytes()).ok()?;
    same(space, &again, 0).then_some(spec)
}

/// The settings of the value axis [`chart_xml`] writes for a chart of type `kind` (scatter: the Y
/// axis). `None` for pie and doughnut charts, which have none.
fn axis_of(plot: &El, kind: ChartType) -> Option<ValueAxis> {
    if kind.is_round() {
        return None;
    }
    let ax = plot.children("c:valAx").find(|a| a.child("c:axId").and_then(|i| i.attr("val")) == Some(VAL_AX))?;
    let scaling = ax.child("c:scaling");
    let num = |e: Option<&El>| e.and_then(|e| e.attr("val")).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    Some(ValueAxis {
        min: num(scaling.and_then(|s| s.child("c:min"))),
        max: num(scaling.and_then(|s| s.child("c:max"))),
        major_unit: num(ax.child("c:majorUnit")),
        // A format linked to the source is the automatic one (a 100% chart's).
        number_format: ax.child("c:numFmt").filter(|f| f.attr("sourceLinked") != Some("1")).and_then(|f| f.attr("formatCode")).map(str::to_string),
    })
}

/// The axis titles and gridlines of the axes [`chart_xml`] writes for a chart of type `kind`
/// (pie and doughnut charts: none, and a new chart's gridlines).
fn looks_of(plot: &El, kind: ChartType) -> (AxisTitles, Gridlines) {
    if kind.is_round() {
        return (AxisTitles::default(), Gridlines::for_kind(kind));
    }
    let by_id =
        |id: &str| plot.els().find(|a| matches!(a.name.as_str(), "c:catAx" | "c:valAx") && a.child("c:axId").and_then(|i| i.attr("val")) == Some(id));
    let (cat, val) = (by_id(CAT_AX), by_id(VAL_AX));
    // The axis drawn across the bottom, and the one up the side.
    let (across, up) = if kind.is_across() { (val, cat) } else { (cat, val) };
    let title = |a: Option<&El>| a.and_then(|a| a.child("c:title")).and_then(|t| t.find("a:t")).map(|t| t.text());
    let has = |a: Option<&El>, n: &str| a.is_some_and(|a| a.child(n).is_some());
    (
        AxisTitles { horizontal: title(across), vertical: title(up) },
        Gridlines {
            major_horizontal: has(up, "c:majorGridlines"),
            major_vertical: has(across, "c:majorGridlines"),
            minor_horizontal: has(up, "c:minorGridlines"),
            minor_vertical: has(across, "c:minorGridlines"),
        },
    )
}

/// The points of a `c:strLit` / `c:numLit` (or a cache) as texts by index, `ptCount` long.
fn literal(e: &El) -> Vec<String> {
    let Some(lit) = e.els().find(|c| matches!(c.name.as_str(), "c:strLit" | "c:numLit")) else { return Vec::new() };
    let n = lit
        .child("c:ptCount")
        .and_then(|c| c.attr("val"))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(wordcraft_doc::chart::MAX_POINTS + 1);
    let mut out = vec![String::new(); n];
    for p in lit.children("c:pt") {
        if let Some(slot) = p.attr("idx").and_then(|i| i.parse::<usize>().ok()).and_then(|i| out.get_mut(i)) {
            *slot = p.child("c:v").map(|v| v.text()).unwrap_or_default();
        }
    }
    out
}

/// Whether two elements are the same markup: names, attributes (in any order), child elements in
/// order and text (whitespace-only text between elements ignored).
fn same(a: &El, b: &El, depth: usize) -> bool {
    if depth > MAX_DEPTH || a.name != b.name || a.attrs.len() != b.attrs.len() {
        return false;
    }
    if !a.attrs.iter().all(|(k, v)| b.attr(k) == Some(v.as_str()) && b.attrs.iter().any(|(bk, _)| bk == k)) {
        return false;
    }
    let text = |e: &El| -> String {
        e.kids
            .iter()
            .filter_map(|n| match n {
                Node::Text(t) if !t.trim().is_empty() => Some(t.as_str()),
                _ => None,
            })
            .collect()
    };
    if text(a) != text(b) {
        return false;
    }
    let (mut x, mut y) = (a.els(), b.els());
    loop {
        match (x.next(), y.next()) {
            (None, None) => return true,
            (Some(p), Some(q)) if same(p, q, depth + 1) => {}
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::THEME_COLORS;

    fn parse(spec: &ChartSpec) -> El {
        xml::parse(chart_xml(spec).as_bytes()).unwrap()
    }

    /// Children of `e` by name, in order.
    fn names(e: &El) -> Vec<&str> {
        e.els().map(|c| c.name.as_str()).collect()
    }

    #[test]
    fn a_chart_past_the_limits_is_written_within_them() {
        // A model deserialised as is (a `.json` document) never went through `sanitize`, and every
        // series repeats every category: 300 series of 4,500 points wrote 2.7 million points (#3648).
        use wordcraft_doc::chart::MAX_CELLS;
        let spec = ChartSpec {
            kind: ChartType::Column,
            categories: (0..4500).map(|i| i.to_string()).collect(),
            series: (0..300).map(|i| ChartSeries { name: format!("S{i}"), values: vec![Some(1.0); 4500], trendline: None }).collect(),
            title: None,
            legend: None,
            data_labels: false,
            value_axis: Default::default(),
            axis_titles: Default::default(),
            gridlines: Default::default(),
            ..Default::default()
        };
        let x = chart_xml(&spec);
        let series = x.matches("<c:ser>").count();
        let points = x.matches("<c:pt ").count();
        assert!((1..=MAX_SERIES).contains(&series), "{series} series");
        assert!(points <= 2 * MAX_CELLS, "{points} points");
        assert!(!x.contains(&format!("<c:pt idx=\"{MAX_POINTS}\"")), "past the point limit");
    }

    #[test]
    fn every_type_reads_back_as_itself() {
        for kind in ChartType::ALL {
            let mut spec = ChartSpec::sample(kind);
            spec.title = Some("Sales & <costs>".into());
            spec.data_labels = true;
            spec.legend = Some(LegendPos::Right);
            spec.series[0].values[1] = None;
            spec.categories[2] = String::new();
            let spec = spec.sanitized();
            assert_eq!(spec_of(&parse(&spec)).as_ref(), Some(&spec), "{kind:?}");
            assert!(!chart_items(&spec, &THEME_COLORS, 300.0, 200.0).is_empty(), "{kind:?} draws");
        }
        let plain = ChartSpec { legend: None, ..ChartSpec::sample(ChartType::Line) };
        assert_eq!(spec_of(&parse(&plain)), Some(plain));
    }

    #[test]
    fn a_chart_with_more_than_the_model_stays_read_only() {
        let spec = ChartSpec::sample(ChartType::Column);
        let x = chart_xml(&spec).replace("<c:roundedCorners val=\"0\"/>", "<c:roundedCorners val=\"0\"/><c:style val=\"2\"/>");
        assert_eq!(spec_of(&xml::parse(x.as_bytes()).unwrap()), None);
        let x = chart_xml(&spec).replace("<c:v>3.2</c:v>", "<c:v>3.20</c:v>");
        assert_eq!(spec_of(&xml::parse(x.as_bytes()).unwrap()), None);
    }

    #[test]
    fn elements_come_in_schema_order() {
        let mut spec = ChartSpec::sample(ChartType::ColumnStacked);
        spec.title = Some("T".into());
        spec.data_labels = true;
        let space = parse(&spec);
        assert_eq!(names(&space), ["c:roundedCorners", "c:chart", "c:spPr"]);
        let chart = space.child("c:chart").unwrap();
        assert_eq!(names(chart), ["c:title", "c:autoTitleDeleted", "c:plotArea", "c:legend", "c:plotVisOnly", "c:dispBlanksAs"]);
        let plot = chart.child("c:plotArea").unwrap();
        assert_eq!(names(plot), ["c:layout", "c:barChart", "c:catAx", "c:valAx"]);
        let bar = plot.child("c:barChart").unwrap();
        assert_eq!(
            names(bar),
            ["c:barDir", "c:grouping", "c:varyColors", "c:ser", "c:ser", "c:ser", "c:dLbls", "c:gapWidth", "c:overlap", "c:axId", "c:axId"]
        );
        assert_eq!(names(bar.child("c:ser").unwrap()), ["c:idx", "c:order", "c:tx", "c:invertIfNegative", "c:cat", "c:val"]);
        let val_ax = plot.child("c:valAx").unwrap();
        assert_eq!(
            names(val_ax),
            [
                "c:axId",
                "c:scaling",
                "c:delete",
                "c:axPos",
                "c:majorGridlines",
                "c:majorTickMark",
                "c:minorTickMark",
                "c:tickLblPos",
                "c:spPr",
                "c:crossAx",
                "c:crosses",
                "c:crossBetween"
            ]
        );
        let line = parse(&ChartSpec { data_labels: true, ..ChartSpec::sample(ChartType::Line) });
        let lc = line.child("c:chart").unwrap().child("c:plotArea").unwrap().child("c:lineChart").unwrap();
        assert_eq!(names(lc), ["c:grouping", "c:varyColors", "c:ser", "c:ser", "c:ser", "c:dLbls", "c:marker", "c:axId", "c:axId"]);
        assert_eq!(names(lc.child("c:ser").unwrap()), ["c:idx", "c:order", "c:tx", "c:marker", "c:cat", "c:val", "c:smooth"]);
        let sc = parse(&ChartSpec::sample(ChartType::Scatter));
        let sc = sc.child("c:chart").unwrap().child("c:plotArea").unwrap().child("c:scatterChart").unwrap();
        assert_eq!(names(sc.child("c:ser").unwrap()), ["c:idx", "c:order", "c:tx", "c:spPr", "c:xVal", "c:yVal", "c:smooth"]);
        let dn = parse(&ChartSpec::sample(ChartType::Doughnut));
        let dn = dn.child("c:chart").unwrap().child("c:plotArea").unwrap();
        assert_eq!(names(dn), ["c:layout", "c:doughnutChart"]);
        assert_eq!(names(dn.child("c:doughnutChart").unwrap()), ["c:varyColors", "c:ser", "c:firstSliceAng", "c:holeSize"]);
    }
}
