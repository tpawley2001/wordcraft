//! Charts (ECMA-376 Part 1 §21.2): the cached data of a `c:chartSpace` drawn as items in points.
//!
//! Bar and column (clustered, stacked or 100% stacked), line, area, stock, pie, doughnut, scatter
//! and bubble charts, their 3-D variants (drawn with depth, [`three_d`]) and pie-of-pie / bar-of-pie charts
//! ([`of_pie`]), with data labels where `c:dLbls` shows them (series name, category name, value and, in pies,
//! percentage, with the label's separator, number format, position and per-point `c:dLbl`). The chart
//! types of a plot area (§21.2.2.145) share one frame (combo charts): areas drawn first, then bars,
//! lines, scatters and bubbles, each on the primary value axis or a secondary one on the right. Stock charts
//! draw hi-low lines and up/down bars. Pie, doughnut and radar charts draw their first chart type
//! alone; radar charts (standard, with markers or filled) as spokes, concentric grid polygons and
//! one polygon per series. Column, line and area charts draw their data table (`c:dTable`) under
//! the plot, and the category axis where `c:crosses`/`c:crossesAt` puts it. Surface charts are
//! drawn as contours or 3-D surfaces coloured by value band ([`surface`]). Bubble charts draw a
//! circle per point, sized as Word sizes them ([`bubble`]). A chart of only other types draws a
//! placeholder: its frame, its title and the type it is. Text widths are estimated ([`CHAR_W`] em
//! a character), so label places are approximate.

use std::f64::consts::{FRAC_PI_2, TAU};

use wordcraft_doc::fill::Fill;
use wordcraft_doc::graphic::{GraphicItem, PathSeg, TextAlign};
use wordcraft_doc::para::ShapeKind;
use wordcraft_doc::props::Rgb;

use super::drawing_color::{fill as read_fill, fill_colour, slot};
use crate::units::{int, measure};
use crate::xml::El;

mod bubble;
mod canvas;
pub(crate) mod chartex;
mod errbars;
mod format;
mod model;
mod of_pie;
mod parse;
mod plot;
mod polar;
mod smooth;
mod stock;
mod sunburst;
mod surface;
mod three_d;
mod trendline;

#[cfg(test)]
use bubble::BUBBLE_COVER;
#[cfg(test)]
use canvas::SWATCH;
pub(super) use canvas::text_w;
use canvas::{Look, Rect, clip_text, legend, text_in};
#[cfg(test)]
use format::{civil, excel_stamp, format_value};
use model::{Axis, BubbleOpts, DataTable, Group, Kind, Pos, TextProps};
#[cfg(test)]
use of_pie::of_pie_second;
use of_pie::{OfPie, draw_of_pie};
use parse::{TitleStyle, read_series, text_size, title_of, title_style};
#[cfg(test)]
use parse::{axis, category_text, labels, numbers};
#[cfg(test)]
use plot::{Scale, narrow, nice_scale};
use plot::{backdrop, cartesian};
use polar::{pie, radar};
use three_d::{View3d, pie_3d};

/// Most series read from one chart.
const MAX_SERIES: usize = 256;
/// Most points read from one series.
const MAX_POINTS: usize = 10_000;
/// Most points read from one chart, all series together.
const MAX_CELLS: usize = 100_000;
/// Longest series name or category label kept.
const MAX_LABEL: usize = 200;
/// Most categories (spokes) of a radar chart.
const MAX_SPOKES: usize = 100;
/// Most series of a radar chart.
const MAX_RADAR_SERIES: usize = 50;
/// Most axis ticks drawn.
const MAX_TICKS: usize = 20;
/// Default text size, points.
const FONT: f32 = 9.0;
/// Average character width estimate, em (charts and diagrams measure text before shaping).
pub(super) const CHAR_W: f32 = 0.55;
/// Widest share of the chart a legend entry's text takes.
const LEGEND_SHARE: f32 = 0.4;
/// Most rows of a legend above or below the plot.
const MAX_LEGEND_ROWS: usize = 3;
const TITLE_SIZE: f32 = 14.0;
/// Space between the frame and the content, points.
const PAD: f32 = 6.0;
/// Line height as a multiple of the font size.
const LINE: f32 = 1.3;
/// Gap between a label and its axis, points.
const GAP: f32 = 4.0;
/// Default width of a line series, points (Word's 2.25 pt).
const LINE_W: f32 = 2.25;
const TEXT: Rgb = Rgb(0x59, 0x59, 0x59);
const GRID: Rgb = Rgb(0xD9, 0xD9, 0xD9);
const AXIS: Rgb = Rgb(0xBF, 0xBF, 0xBF);

/// The defaults a chart draws what has no formatting of its own in.
///
/// A chart space with its own `c:spPr` or `c:txPr` (Word 2010 and later write both) gets the
/// modern look: grey text, light gridlines and axes, no border. One with neither and the default
/// chart style (`c:style` absent or 2, ECMA-376 Part 1 §21.2.2.203) is drawn as Word draws it: in
/// the style's automatic look, with black text, bold titles and a grey border, gridlines and axes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ChartLook {
    /// Chart text: tick labels, legend, titles.
    text: Rgb,
    grid: Rgb,
    axis: Rgb,
    /// Outline of the chart area when the chart space has no `c:spPr`.
    border: Option<Rgb>,
    /// Text size when the chart space sets none, points.
    text_size: f32,
    /// Chart title size when its run sets none, points.
    title_size: f32,
    /// Axis titles are bold unless their run says otherwise.
    axis_title_bold: bool,
}

impl ChartLook {
    const MODERN: ChartLook =
        ChartLook { text: TEXT, grid: GRID, axis: AXIS, border: None, text_size: FONT, title_size: TITLE_SIZE, axis_title_bold: false };
    /// Measured in Word's PDF of a chart with no formatting of its own.
    const AUTOMATIC: ChartLook = ChartLook {
        text: Rgb(0, 0, 0),
        grid: AUTO_LINE,
        axis: AUTO_LINE,
        border: Some(AUTO_LINE),
        text_size: 10.0,
        title_size: 18.0,
        axis_title_bold: true,
    };

    fn of(space: &El) -> ChartLook {
        let own = space.child("c:spPr").is_some() || space.child("c:txPr").is_some();
        let style = space
            .child("c:style")
            .or_else(|| space.children("mc:AlternateContent").find_map(|a| a.child("mc:Fallback")).and_then(|f| f.child("c:style")));
        let default_style = style.is_none_or(|s| s.attr("val").is_some_and(|v| v.trim() == "2"));
        if !own && default_style { ChartLook::AUTOMATIC } else { ChartLook::MODERN }
    }
}

/// Lines and the chart area's outline of the automatic look.
const AUTO_LINE: Rgb = Rgb(0x86, 0x86, 0x86);

/// Items for a chart part, sized `w` x `h` points: a placeholder when only unsupported chart
/// types are in it, empty when there's nothing to draw.
pub(crate) fn chart_items(space: &El, theme: &[Rgb], w: f32, h: f32) -> Vec<GraphicItem> {
    let mut out = Vec::new();
    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
        return out;
    }
    let Some(mut chart) = Chart::parse(space, theme) else {
        placeholder(&mut out, space, theme, w, h);
        return out;
    };
    chart.size = (w, h);
    backdrop(&mut out, space, theme, chart.auto.border, w, h);
    let mut area = Rect { x: PAD, y: PAD, w: (w - 2.0 * PAD).max(1.0), h: (h - 2.0 * PAD).max(1.0) };
    // A hand-placed title is drawn after the plot, so a filled pie or bar can't cover it.
    let mut placed = None;
    if let Some(t) = &chart.title {
        let (item, rest) = title_block(t, chart.title_style, chart.auto, area, w, h);
        area = rest;
        if chart.title_style.at.is_some() { placed = Some(item) } else { out.push(item) }
    }
    if let Some(pos) = chart.legend {
        // Word lists a one-type chart's series in the order they are drawn: reversed for
        // clustered horizontal bars, and, with a vertical legend, for stacked columns and stacked
        // (or 100% stacked) lines and areas, so the top of the stack comes first. Other charts,
        // horizontal legends of stacked lines and areas and combo charts keep file order.
        let vertical = matches!(pos, Pos::Left | Pos::Right);
        let reverse = chart.groups.len() == 1
            && match chart.kind {
                Kind::Bar => {
                    if chart.horizontal {
                        !chart.stacked()
                    } else {
                        chart.stacked() && vertical
                    }
                }
                Kind::Line | Kind::Area => chart.stacked() && vertical,
                _ => false,
            };
        // A surface chart's legend lists its value bands, not its series.
        let entries = if chart.kind == Kind::Surface { surface::legend_entries(&chart) } else { chart.legend_entries(reverse) };
        let look = chart.look(chart.legend_text);
        match chart.legend_box {
            // Placed by hand: drawn in its box over the chart, taking no room from the plot.
            Some([x, y, bw, bh]) => {
                let (bx, by) = (x * w, y * h);
                let bw = if bw > 0.0 { bw * w } else { (w - bx - PAD).max(1.0) };
                let bh = if bh > 0.0 { bh * h } else { (h - by - PAD).max(1.0) };
                let side = if matches!(pos, Pos::Left | Pos::Right) { Pos::Left } else { Pos::Top };
                legend(&mut out, &entries, side, Rect { x: bx, y: by, w: bw.max(1.0), h: bh.max(1.0) }, look);
            }
            None => area = legend(&mut out, &entries, pos, area, look),
        }
    }
    match chart.kind {
        Kind::Pie if chart.of_pie.is_some() => draw_of_pie(&mut out, &chart, area),
        Kind::Pie if chart.pie3d => pie_3d(&mut out, &chart, area),
        Kind::Pie | Kind::Doughnut => pie(&mut out, &chart, area),
        Kind::Radar => radar(&mut out, &chart, area),
        Kind::Surface => surface::draw(&mut out, &chart, area),
        _ => cartesian(&mut out, &chart, area),
    }
    out.extend(placed);
    out
}

/// The title at the top of `area`, or where the file's manual layout puts it in the `w` x `h`
/// chart (a doughnut's title in its hole), shifted back inside the chart if it would stick out.
/// Returns the title and the room left for the plot: under the top line, as Word keeps it for a
/// title that doesn't overlay the plot, or all of `area` for one that does.
fn title_block(t: &str, style: TitleStyle, auto: ChartLook, area: Rect, w: f32, h: f32) -> (GraphicItem, Rect) {
    let size = style.size.unwrap_or(auto.title_size);
    let lh = size * LINE;
    let (rect, align) = match style.at {
        Some((x, y)) => {
            let tw = (text_w(t, size) + 4.0).min(w);
            (Rect { x: (x * w).min(w - tw).max(0.0), y: (y * h).min(h - lh).max(0.0), w: tw, h: lh }, TextAlign::Left)
        }
        None => (Rect { x: area.x, y: area.y, w: area.w, h: lh }, TextAlign::Center),
    };
    let (color, bold) = (style.color.unwrap_or(auto.text), style.bold.unwrap_or(true));
    let item = GraphicItem::Text { rect: rect.arr(), text: t.to_string(), size, color, bold, align, font: None, rotation: 0.0 };
    let rest = if style.overlay { area } else { Rect { y: area.y + lh + PAD, h: (area.h - lh - PAD).max(1.0), ..area } };
    (item, rest)
}

/// A chart whose plot area holds only chart types WordCraft doesn't draw: its
/// frame with a light border, its title and a line saying the chart isn't supported, so it isn't blank
/// space. Nothing when the plot area has no chart type at all, or a supported one with nothing
/// to draw.
fn placeholder(out: &mut Vec<GraphicItem>, space: &El, theme: &[Rgb], w: f32, h: f32) {
    let Some(chart) = space.child("c:chart") else { return };
    let Some(plot) = chart.child("c:plotArea") else { return };
    if plot.els().any(|e| Kind::of(&e.name).is_some()) {
        return;
    }
    let Some(ty) = plot.els().find(|e| e.name.ends_with("Chart")) else { return };
    let auto = ChartLook::of(space);
    backdrop(out, space, theme, auto.border, w, h);
    out.push(GraphicItem::Shape { rect: [0.0, 0.0, w, h], kind: ShapeKind::Rectangle, fill: None, stroke: Some(auto.axis), stroke_width: 0.75 });
    let mut area = Rect { x: PAD, y: PAD, w: (w - 2.0 * PAD).max(1.0), h: (h - 2.0 * PAD).max(1.0) };
    if let Some(t) = title_of(chart, &read_series(ty, false, theme)) {
        let (item, rest) = title_block(&t, title_style(chart, theme), auto, area, w, h);
        out.push(item);
        area = rest;
    }
    let size = text_size(space, auto);
    let lh = size * LINE;
    let msg = "Chart (not supported yet)";
    let line = Rect { x: area.x, y: area.y + ((area.h - lh) / 2.0).max(0.0), w: area.w, h: lh };
    text_in(out, line, &clip_text(msg, area.w, size), Look { size, bold: false, color: auto.text }, TextAlign::Center);
}

impl Chart {
    /// How text with the properties `p` is drawn: what `p` leaves out comes from the chart's own
    /// text properties, then the defaults (the chart's text size, regular, in its look's colour).
    fn look(&self, p: TextProps) -> Look {
        let p = p.or(self.text);
        Look { size: p.size.unwrap_or(self.text_size), bold: p.bold.unwrap_or(false), color: p.color.unwrap_or(self.auto.text) }
    }
}

struct Chart {
    /// The first chart type of the plot area: it picks the frame (pie, radar, scatter or bars
    /// across).
    kind: Kind,
    horizontal: bool,
    /// The chart types drawn, in file order (one for pie, doughnut and radar charts).
    groups: Vec<Group>,
    /// Doughnut hole, fraction of the outer radius.
    hole: f32,
    first_angle: f64,
    /// Radar: series polygons are filled (`c:radarStyle` = `filled`).
    radar_fill: bool,
    /// Radar: points carry markers (`c:radarStyle` = `marker`).
    radar_marks: bool,
    /// Points take their own automatic colours (`c:varyColors`, where the chart type and its
    /// series count allow it).
    vary: bool,
    /// The legend lists the categories, not the series: pie and doughnut charts, a chart that
    /// varies colours by point, and one that could (one series, not area or filled radar) with a
    /// point coloured on its own, as Word does.
    point_legend: bool,
    /// Number of categories (scatter: points per series at most).
    n: usize,
    /// How many automatic series colours Word counts: the highest series `c:idx` (else place in
    /// the file) + 1.
    series_n: usize,
    cats: Vec<String>,
    /// The outer levels of multi-level category labels, innermost first: each a list of groups
    /// (first category, the category after the last, label). Empty for one-level labels or
    /// with `c:noMultiLvlLbl`.
    cat_levels: Vec<Vec<(usize, usize, String)>>,
    accents: Vec<Rgb>,
    title: Option<String>,
    title_style: TitleStyle,
    legend: Option<Pos>,
    /// Where the file puts the legend by hand (`c:legend/c:layout`): x, y, width and height as
    /// fractions of the chart.
    legend_box: Option<[f32; 4]>,
    legend_text: TextProps,
    /// The legend entries deleted in the file (`c:legendEntry` with `c:delete`), by `c:idx`.
    legend_deleted: Vec<usize>,
    /// The data table under the plot (`c:dTable`).
    data_table: Option<DataTable>,
    /// The plot area's own fill (`c:plotArea/c:spPr`), solid or gradient.
    plot_fill: Option<Fill>,
    /// The chart's own text properties (`c:txPr`): weight and colour (the size is `text_size`).
    text: TextProps,
    /// Category axis (scatter: the x axis).
    cat: Axis,
    val: Axis,
    /// Secondary value axis, when a group is plotted on one.
    sec: Option<Axis>,
    text_size: f32,
    /// Size of a trendline label without its own: the chart's text size if the file sets one,
    /// else Word's 10 pt.
    label_size: f32,
    /// The chart's width and height, points.
    size: (f32, f32),
    /// The defaults for what has no formatting of its own.
    auto: ChartLook,
    val_fmt: String,
    sec_fmt: String,
    /// Serial days count from 1904 (`c:date1904`), not 1900.
    date1904: bool,
    /// Outline of the plot area, when the file draws one.
    plot_border: Option<Rgb>,
    /// The 3-D view (`c:view3D`), for chart types drawn with depth.
    view: View3d,
    /// A 3-D pie (`c:pie3DChart`).
    pie3d: bool,
    /// A pie-of-pie or bar-of-pie chart (`c:ofPieChart`).
    of_pie: Option<OfPie>,
    /// A surface or contour chart's form and band formats (`c:surfaceChart`, `c:surface3DChart`).
    surface: Option<surface::Surface>,
    /// Bubble sizing; `None` for other chart types.
    bubble: Option<BubbleOpts>,
}

#[cfg(test)]
mod axis_fit_chart_tests;
#[cfg(test)]
mod axis_fit_tests;
#[cfg(test)]
mod axis_interval_tests;
#[cfg(test)]
mod axis_order_tests;
#[cfg(test)]
mod axis_title_tests;
#[cfg(test)]
mod bare_style_tests;
#[cfg(test)]
mod blanks_tests;
#[cfg(test)]
mod bubble_tests;
#[cfg(test)]
mod chartex_box_tests;
#[cfg(test)]
mod chartex_polish_tests;
#[cfg(test)]
mod chartex_tests;
#[cfg(test)]
mod combo_tests;
#[cfg(test)]
mod data_label_pos_tests;
#[cfg(test)]
mod data_label_tests;
#[cfg(test)]
mod errbar_tests;
#[cfg(test)]
mod explode_tests;
#[cfg(test)]
mod invert_tests;
#[cfg(test)]
mod legend_order_tests;
#[cfg(test)]
mod log_axis_tests;
#[cfg(test)]
mod multilevel_tests;
#[cfg(test)]
mod pie3d_explode_tests;
#[cfg(test)]
mod point_colour_tests;
#[cfg(test)]
mod pull4507_port_tests;
#[cfg(test)]
mod pull4507_tests;
#[cfg(test)]
mod serlines_tests;
#[cfg(test)]
mod smooth_tests;
#[cfg(test)]
mod sunburst_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
#[allow(clippy::manual_contains)]
mod three_d_tests;
#[cfg(test)]
mod tick_mark_tests;
#[cfg(test)]
mod treemap_tests;
#[cfg(test)]
mod trendline_label_tests;
#[cfg(test)]
mod trendline_tests;
