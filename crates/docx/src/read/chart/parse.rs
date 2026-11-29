use std::collections::HashMap;

use super::errbars;
use super::format::{date_text, excel_stamp, format_value, is_date_code};
use super::model::{
    Axis, AxisTitle, Blanks, BubbleOpts, Crosses, DataTable, Depth, Group, Grouping, Kind, LabelParts, LabelPos, PointFmt, Pos, Series, Stock,
    TextProps, TickMark, TickPos,
};
use super::of_pie::OfPie;
use super::plot::label;
use super::stock::outline;
use super::surface::Surface;
use super::three_d::View3d;
use super::trendline;
use super::{
    Chart, ChartLook, El, Fill, LINE_W, MAX_CELLS, MAX_POINTS, MAX_RADAR_SERIES, MAX_SERIES, MAX_SPOKES, Rgb, fill_colour, int, measure, read_fill,
    slot,
};

/// The most chart-type groups read from one plot area. A plot area holds each chart type at most
/// once per axis group; this is far above any real file and bounds the work hostile ones cause.
const MAX_CHART_GROUPS: usize = 16;
/// The most `c:axId`s read from a chart-type element: 2 for 2-D types, 3 for the 3-D ones with a
/// series axis (ECMA-376 Part 1 §21.2.2).
const MAX_AX_IDS: usize = 3;
/// The most `c:valAx` elements of a plot area considered when matching chart types to axes.
const MAX_VAL_AXES: usize = 16;

impl Chart {
    /// The chart of a `c:chartSpace`, read from the cached data of the plot area's supported
    /// chart types. `None` when there's no such type or it has no series (the caller then draws a
    /// placeholder, or nothing).
    pub(super) fn parse(space: &El, theme: &[Rgb]) -> Option<Chart> {
        let chart = space.child("c:chart")?;
        let plot = chart.child("c:plotArea")?;
        let ty = plot.els().find(|e| Kind::of(&e.name).is_some())?;
        let kind = Kind::of(&ty.name)?;
        // Scatter and bubble charts: points at their own x values, on two value axes.
        let scatter = kind.xy();
        let horizontal = kind == Kind::Bar && bar_across(ty);
        let date1904 = space.child("c:date1904").is_some_and(|d| d.attr("val").is_none_or(truthy));
        let auto = ChartLook::of(space);
        // Pie, doughnut and radar charts draw their first chart type alone; the others share the
        // frame with every chart type that fits it (scatters with scatters, bubbles with bubbles,
        // bars across with bars across, the rest together).
        let tys: Vec<(&El, Kind)> = if matches!(kind, Kind::Pie | Kind::Doughnut | Kind::Radar | Kind::Surface) {
            vec![(ty, kind)]
        } else {
            plot.els()
                .filter_map(|e| Some((e, Kind::of(&e.name)?)))
                .filter(|(e, k)| match k {
                    Kind::Scatter => kind == Kind::Scatter,
                    Kind::Bubble => kind == Kind::Bubble,
                    Kind::Bar => !scatter && bar_across(e) == horizontal,
                    Kind::Line | Kind::Area | Kind::Stock => !scatter && !horizontal,
                    Kind::Pie | Kind::Doughnut | Kind::Radar | Kind::Surface => false,
                })
                .take(MAX_CHART_GROUPS)
                .collect()
        };
        let (cat, val, sec, axes) = chart_axes(plot, scatter, &tys, theme, auto);
        let blanks = chart.child("c:dispBlanksAs").map(|b| b.attr("val"));
        let (mut budget, mut left) = (MAX_CELLS, MAX_SERIES);
        let mut groups: Vec<Group> = Vec::new();
        for ((ty, k), secondary) in tys.iter().zip(axes) {
            let mut series = read_series_in(ty, k.xy(), theme, &mut budget, &mut left);
            if series.is_empty() {
                continue;
            }
            let type_labels = show_values(ty.child("c:dLbls"));
            let type_parts = ty.child("c:dLbls").map(label_parts).unwrap_or_default();
            for s in &mut series {
                s.labels = Some(s.labels.or(type_labels).unwrap_or(false));
                resolve_labels(s, &type_parts, *k);
            }
            let num = |n: &str| ty.child(n).and_then(|g| g.attr("val")).and_then(int);
            let grouping = match ty.child("c:grouping").and_then(|g| g.attr("val")) {
                Some("stacked") if matches!(k, Kind::Bar | Kind::Area | Kind::Line) => Grouping::Stacked,
                Some("percentStacked") if matches!(k, Kind::Bar | Kind::Area | Kind::Line) => Grouping::Percent,
                _ => Grouping::Clustered,
            };
            groups.push(Group {
                kind: *k,
                grouping,
                gap: num("c:gapWidth").unwrap_or(150).clamp(0, 500) as f32 / 100.0,
                overlap: num("c:overlap").unwrap_or(0).clamp(-100, 100) as f32 / 100.0,
                series,
                secondary,
                first: 0,
                stock: if matches!(k, Kind::Line | Kind::Stock | Kind::Area) { Stock::parse(ty, theme) } else { Stock::default() },
                depth: Depth::parse(ty),
                ser_lines: ser_lines(ty, *k, grouping, theme),
                blanks: Blanks::resolve(blanks, *k, grouping),
            });
        }
        if groups.is_empty() {
            return None;
        }
        let cat_el = tys.iter().flat_map(|(ty, _)| ty.children("c:ser")).find_map(|s| s.child("c:cat"));
        let cats = cat_el.map(|c| labels(Some(c), MAX_POINTS, date1904)).unwrap_or_default();
        // Outer category levels, unless the category axis asks for the innermost one only.
        let no_multi =
            plot.els().find(|e| matches!(e.name.as_str(), "c:catAx" | "c:dateAx")).and_then(|a| a.child("c:noMultiLvlLbl")).is_some_and(flag);
        let cat_levels = match cat_el {
            Some(c) if !no_multi && !matches!(kind, Kind::Pie | Kind::Doughnut | Kind::Radar | Kind::Scatter | Kind::Bubble) => outer_levels(c),
            _ => Vec::new(),
        };
        let longest = groups.iter().flat_map(|g| &g.series).map(|s| s.values.len()).max().unwrap_or(0);
        let n = if kind == Kind::Radar {
            longest.max(cats.len()).min(MAX_SPOKES)
        } else if matches!(kind, Kind::Pie | Kind::Doughnut) {
            groups.first().and_then(|g| g.series.first()).map_or(0, |s| s.values.len()).max(cats.len())
        } else {
            longest.max(cats.len())
        };
        // Counted before the cell budget drops any series: Word counts them all.
        let series_n = groups.iter().flat_map(|g| &g.series).enumerate().map(|(j, s)| s.idx.unwrap_or(j).saturating_add(1)).max().unwrap_or(0);
        // Every series is padded to `n` points, so keep only as many as the cell budget holds.
        if let Some(keep) = MAX_CELLS.checked_div(n) {
            let mut keep = keep.max(1);
            for g in &mut groups {
                g.series.truncate(keep);
                keep -= g.series.len();
            }
            groups.retain(|g| !g.series.is_empty());
        }
        if kind == Kind::Radar {
            for g in &mut groups {
                g.series.truncate(MAX_RADAR_SERIES);
            }
        }
        let mut cats = cats;
        cats.resize(n, String::new());
        let radar_style = ty.child("c:radarStyle").and_then(|r| r.attr("val"));
        // A data table shows every value as the file has it.
        let data_table = data_table(plot, kind, horizontal, theme, auto);
        let mut first = 0;
        for g in &mut groups {
            pad_series(g, n, &cats, data_table.is_some());
            if g.grouping == Grouping::Percent {
                to_percent(&mut g.series, n);
            }
            g.first = first;
            first += g.series.len();
        }
        let sec = sec.filter(|_| groups.iter().any(|g| g.secondary));
        let val_fmt = axis_format(&val, groups.iter().filter(|g| !g.secondary));
        let sec_fmt = sec.as_ref().map_or_else(String::new, |a| axis_format(a, groups.iter().filter(|g| g.secondary)));
        let num = |n: &str| ty.child(n).and_then(|g| g.attr("val")).and_then(int);
        let all: Vec<&Series> = groups.iter().flat_map(|g| &g.series).collect();
        let title = title_of(chart, &all);
        let view = View3d::parse(chart, theme);
        let pie3d = ty.name == "c:pie3DChart";
        // A 3-D pie has no c:firstSliceAng: it starts at the view's rotation.
        let first_angle = if pie3d { view.rot_y } else { num("c:firstSliceAng").unwrap_or(0).clamp(0, 360) as f64 };
        let (text, title_style) = chart_text(space, chart, theme);
        let legend_el = chart.child("c:legend");
        let all_series = groups.iter().map(|g| g.series.len()).sum();
        // 3-D lines are drawn a series at a time in one colour, so they don't vary.
        let can_vary = varies(kind, radar_style, all_series) && ty.name != "c:line3DChart";
        let vary = can_vary && ty.child("c:varyColors").and_then(|v| v.attr("val")).is_none_or(truthy);
        let own_colours = groups.iter().flat_map(|g| &g.series).any(|s| s.points.iter().any(PointFmt::coloured));
        Some(Chart {
            kind,
            horizontal,
            groups,
            hole: num("c:holeSize").unwrap_or(50).clamp(10, 90) as f32 / 100.0,
            first_angle,
            radar_fill: radar_style == Some("filled"),
            radar_marks: radar_style == Some("marker"),
            vary,
            point_legend: matches!(kind, Kind::Pie | Kind::Doughnut) || vary || (can_vary && own_colours),
            n,
            series_n,
            cats,
            cat_levels,
            title,
            title_style,
            accents: (4..10).map(|i| slot(theme, i)).collect(),
            legend: legend_pos(chart),
            legend_box: legend_el.and_then(manual_layout),
            legend_text: legend_el.map(|l| text_props(l, theme)).unwrap_or_default().or(text),
            legend_deleted: legend_el.map(deleted_entries).unwrap_or_default(),
            data_table,
            plot_fill: plot.child("c:spPr").and_then(|p| own_fill(p, theme)),
            text,
            cat,
            val,
            sec,
            text_size: text_size(space, auto),
            label_size: given_text_size(space).unwrap_or(trendline::LABEL_SIZE),
            size: (0.0, 0.0),
            auto,
            val_fmt,
            sec_fmt,
            date1904,
            plot_border: plot.child("c:spPr").and_then(|p| p.child("a:ln")).and_then(|l| fill_colour(l, theme)),
            view,
            pie3d,
            of_pie: (ty.name == "c:ofPieChart").then(|| OfPie::parse(ty, theme)),
            surface: (kind == Kind::Surface).then(|| Surface::parse(ty, theme)),
            bubble: (kind == Kind::Bubble).then(|| bubble_opts(ty)),
        })
    }

    pub(super) fn stacked(&self) -> bool {
        self.groups.first().is_some_and(Group::stacked)
    }

    pub(super) fn accent(&self, i: usize) -> Rgb {
        self.accents.get(i % 6).copied().unwrap_or(Rgb::BLACK)
    }

    /// Automatic colour `i` of `n`, as Word picks it: accent `i % 6`, with the `n` colours in
    /// `n / 6 + 1` groups of six (so six colours already make two), the early groups shaded and
    /// the late ones tinted, the further from the middle the more (measured in Word).
    pub(super) fn auto_colour(&self, i: usize, n: usize) -> Rgb {
        let accent = self.accent(i);
        let groups = (n / 6 + 1) as f64;
        // From the middle group: < 0 for the early groups, > 0 for the late ones.
        let d = 2.0 * (i / 6) as f64 - (groups - 1.0);
        let f = 1.0 - 0.7 * d.abs() / (groups + 1.0);
        if d < 0.0 {
            shade_linear(accent, f)
        } else if d > 0.0 {
            tint_linear(accent, f)
        } else {
            accent
        }
    }

    /// Colour of series `j` of group `g`: its own, else the automatic colour its `c:idx` picks
    /// (as Word does; `c:order` doesn't matter), else the one its place among all the chart's
    /// series picks.
    pub(super) fn series_colour(&self, g: &Group, j: usize) -> Rgb {
        let s = g.series.get(j);
        s.and_then(|s| s.color).unwrap_or_else(|| self.auto_colour(s.and_then(|s| s.idx).unwrap_or(g.first + j), self.series_n))
    }

    /// Colour of point `i` of series `j` of group `g`: its `c:dPt` fill, else the varied
    /// automatic colour when the chart varies and the series has no colour of its own (Word lets
    /// a series' `c:spPr` colour win over `c:varyColors`), else the series colour.
    pub(super) fn point_colour(&self, g: &Group, j: usize, i: usize) -> Rgb {
        point(g, j, i).and_then(|p| p.fill).unwrap_or_else(|| self.auto_point_colour(g, j, i))
    }

    /// Colour of the line segment into point `i` of series `j` (line, scatter, radar): its
    /// `c:dPt` line colour, else the varied automatic colour or the series colour. A point's
    /// fill doesn't colour a line.
    pub(super) fn line_colour(&self, g: &Group, j: usize, i: usize) -> Rgb {
        point(g, j, i).and_then(|p| p.line).unwrap_or_else(|| self.auto_point_colour(g, j, i))
    }

    /// Colour of the marker of point `i` of series `j`: its `c:dPt` marker colour, else the
    /// varied automatic colour or the series colour. A point's fill doesn't colour a marker
    /// (Word).
    pub(super) fn marker_colour(&self, g: &Group, j: usize, i: usize) -> Rgb {
        point(g, j, i).and_then(|p| p.marker).unwrap_or_else(|| self.auto_point_colour(g, j, i))
    }

    /// Whether series `j`'s line is drawn a segment at a time: the chart varies colours by point
    /// (and no series colour keeps them one colour), or a point has a line colour of its own.
    /// Never for a filled radar, whose points' colours Word ignores.
    pub(super) fn segmented(&self, g: &Group, j: usize) -> bool {
        let Some(s) = g.series.get(j) else { return false };
        !self.radar_fill && ((self.vary && s.color.is_none()) || s.points.iter().any(|p| p.line.is_some()))
    }

    /// Colour of point `i`'s legend key: the colour of what the point is drawn with, else the
    /// varied automatic colour or the series colour. For a bar, slice or bubble that's its fill
    /// (Word outlines the key in a point's line colour but fills it as the bar); for a line,
    /// scatter or radar point, its marker or else its line colour (Word draws the key's marker
    /// and line in them, and ignores a fill).
    fn key_colour(&self, g: &Group, j: usize, i: usize) -> Rgb {
        let own = point(g, j, i).and_then(|p| match g.kind {
            Kind::Line | Kind::Scatter | Kind::Radar | Kind::Stock => p.marker.or(p.line),
            Kind::Bar | Kind::Area | Kind::Pie | Kind::Doughnut | Kind::Surface | Kind::Bubble => p.fill,
        });
        own.unwrap_or_else(|| self.auto_point_colour(g, j, i))
    }

    /// A point's colour when it has none of its own: the varied automatic colour, or the series
    /// colour.
    fn auto_point_colour(&self, g: &Group, j: usize, i: usize) -> Rgb {
        if self.vary && g.series.get(j).is_some_and(|s| s.color.is_none()) { self.auto_colour(i, self.n) } else { self.series_colour(g, j) }
    }

    /// The legend's entries, in file order, or last series first when `reverse`; a series'
    /// trendline entries stay right after it either way.
    ///
    /// Pie and doughnut charts, a chart that varies colours by point (even when a series colour
    /// keeps the points one colour, as Word does) and a one-series chart that could vary with a
    /// point coloured on its own list one entry per category instead, in its point's key colour;
    /// points without a category name (scatter) are numbered.
    pub(super) fn legend_entries(&self, reverse: bool) -> Vec<(String, Rgb)> {
        if self.point_legend {
            let Some(g) = self.groups.first() else { return Vec::new() };
            let mut entries: Vec<(String, Rgb)> = self
                .cats
                .iter()
                .enumerate()
                .filter(|(i, _)| !self.legend_deleted.contains(i))
                .map(|(i, c)| (if c.is_empty() { (i + 1).to_string() } else { c.clone() }, self.key_colour(g, 0, i)))
                .collect();
            if reverse {
                entries.reverse();
            }
            return entries;
        }
        // One run of entries per series: its own, then each drawn trendline's. Each entry keeps
        // the number a `c:legendEntry` names it by: a series' `c:idx` (else its place), and for
        // trendlines their place after all the series entries.
        let mut runs: Vec<(i64, Vec<(Option<usize>, String, Rgb)>)> = self
            .groups
            .iter()
            .flat_map(|g| g.series.iter().enumerate().map(move |(j, s)| (g, j, s)))
            .map(|(g, j, s)| {
                let k = g.first + j;
                let name = if s.name.is_empty() { format!("Series {}", k + 1) } else { s.name.clone() };
                let colour = self.series_colour(g, j);
                let order = s.order.unwrap_or(k as i64);
                // Each drawn trendline follows its series, in its own line colour.
                let trends = s.trendlines.iter().filter(|t| !t.hidden && trendline::drawn_in(g));
                let trends = trends.map(|t| (None, trendline::legend_name(t, &name), t.stroke.0.unwrap_or(colour))).collect::<Vec<_>>();
                (order, std::iter::once((Some(s.idx.unwrap_or(k)), name, colour)).chain(trends).collect())
            })
            .collect();
        // Several chart types: one list in the series' order across them.
        if self.groups.len() > 1 {
            runs.sort_by_key(|r| r.0);
        }
        let mut next_trend = runs.len();
        for (_, run) in &mut runs {
            for e in run.iter_mut().filter(|e| e.0.is_none()) {
                e.0 = Some(next_trend);
                next_trend += 1;
            }
        }
        if reverse {
            runs.reverse();
        }
        runs.into_iter()
            .flat_map(|(_, run)| run)
            .filter(|(i, _, _)| i.is_none_or(|i| !self.legend_deleted.contains(&i)))
            .map(|(_, name, colour)| (name, colour))
            .collect()
    }
}

/// The `c:dPt` colours read for point `i` of series `j` of group `g` (each `None` that the file
/// doesn't set); `None` for a series or point that doesn't exist.
fn point(g: &Group, j: usize, i: usize) -> Option<&PointFmt> {
    g.series.get(j).and_then(|s| s.points.get(i))
}

/// Whether a chart of this kind and series count can vary colours by point (`c:varyColors`), as
/// Word draws it ([MS-OI29500] §21.2.2.227, and measured): area, filled radar, stock and surface
/// charts never do; pie and doughnut always can; the others only with a single series.
fn varies(kind: Kind, radar_style: Option<&str>, series: usize) -> bool {
    match kind {
        Kind::Pie | Kind::Doughnut => true,
        Kind::Area | Kind::Stock | Kind::Surface => false,
        Kind::Radar if radar_style == Some("filled") => false,
        Kind::Bar | Kind::Line | Kind::Scatter | Kind::Radar | Kind::Bubble => series == 1,
    }
}

/// A `c:bubbleChart`'s `c:bubbleScale`, `c:sizeRepresents` and `c:showNegBubbles`.
fn bubble_opts(ty: &El) -> BubbleOpts {
    // ISO/IEC 29500-4:2016 also allows the scale as a percent ("150%"); ECMA-376 a bare number.
    let scale = ty
        .child("c:bubbleScale")
        .and_then(|b| b.attr("val"))
        .and_then(|v| int(v.trim().trim_end_matches('%')))
        .map_or(100.0, |v| v.clamp(0, 300) as f64);
    BubbleOpts {
        scale,
        by_width: ty.child("c:sizeRepresents").and_then(|s| s.attr("val")).map(str::trim) == Some("w"),
        // CT_Boolean: an element without `val` is true.
        negative: ty.child("c:showNegBubbles").is_some_and(flag),
    }
}

/// `c` darkened as Word shades an automatic chart colour: each channel × `f` in linear RGB.
fn shade_linear(c: Rgb, f: f64) -> Rgb {
    let ch = |v: u8| to_srgb(to_linear(v) * f);
    Rgb(ch(c.0), ch(c.1), ch(c.2))
}

/// `c` lightened as Word tints an automatic chart colour: each channel's distance from white × `f`
/// in linear RGB.
fn tint_linear(c: Rgb, f: f64) -> Rgb {
    let ch = |v: u8| to_srgb(1.0 - (1.0 - to_linear(v)) * f);
    Rgb(ch(c.0), ch(c.1), ch(c.2))
}

/// An sRGB channel as linear light, 0..1.
fn to_linear(v: u8) -> f64 {
    let v = f64::from(v) / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// Linear light (clamped to 0..1) as an sRGB channel.
fn to_srgb(x: f64) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let v = if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Pads every series of `g` to `n` points, keeps the values data labels show, and draws empty
/// cells within a series' own points at 0 when the chart asks for that (not the padding after them).
/// `keep_raw`: the chart has a data table, which shows the values as the file has them.
fn pad_series(g: &mut Group, n: usize, cats: &[String], keep_raw: bool) {
    let zero = g.blanks.zero_fills(g.kind);
    for s in &mut g.series {
        let len = s.values.len();
        s.values.resize(n, None);
        s.xs.resize(n, None);
        keep_label_data(s, cats);
        if keep_raw {
            s.raw = s.values.clone();
        }
        if zero {
            s.values.iter_mut().take(len).filter(|v| v.is_none()).for_each(|v| *v = Some(0.0));
        }
    }
}

/// Whether a `c:barChart` draws bars across (`c:barDir` = `bar`), not columns.
fn bar_across(ty: &El) -> bool {
    ty.child("c:barDir").and_then(|d| d.attr("val")) == Some("bar")
}

/// The series of a chart type element, within the chart's cell budget.
pub(super) fn read_series(ty: &El, scatter: bool, theme: &[Rgb]) -> Vec<Series> {
    let (mut budget, mut left) = (MAX_CELLS, MAX_SERIES);
    read_series_in(ty, scatter, theme, &mut budget, &mut left)
}

/// The series of a chart type element within what is `left` of the chart's cell `budget` and
/// series count, which they use up.
fn read_series_in(ty: &El, scatter: bool, theme: &[Rgb], budget: &mut usize, left: &mut usize) -> Vec<Series> {
    let mut series = Vec::new();
    for ser in ty.children("c:ser").take(*left) {
        let s = Series::parse(ser, scatter, theme, (*budget).min(MAX_POINTS));
        *budget = budget.saturating_sub(s.values.len().max(s.xs.len()).max(s.sizes.len()));
        series.push(s);
    }
    *left -= series.len();
    series
}

/// The number format of a value axis' tick labels: percent for 100% stacked groups, else the
/// axis' own, else that of its groups' data.
fn axis_format<'a>(axis: &Axis, mut groups: impl Iterator<Item = &'a Group> + Clone) -> String {
    if groups.clone().any(|g| g.grouping == Grouping::Percent) {
        return "0%".to_string();
    }
    axis.fmt.clone().or_else(|| groups.find_map(|g| g.series.iter().find_map(|s| s.fmt.clone()))).unwrap_or_else(|| "General".to_string())
}

/// Values as their share of each category's total (100% stacked charts).
fn to_percent(series: &mut [Series], n: usize) {
    for i in 0..n {
        let total: f64 = series.iter().map(|s| s.values.get(i).copied().flatten().map_or(0.0, f64::abs)).sum();
        for s in series.iter_mut() {
            if let Some(Some(v)) = s.values.get_mut(i) {
                *v = if total > 0.0 { *v / total } else { 0.0 };
            }
        }
    }
}

/// The category axis (scatter: the horizontal value axis) and the (primary) value axis of a plot
/// area, the secondary value axis (that of the first chart type not on the primary one) and for
/// each chart type whether it is on it.
fn chart_axes(plot: &El, scatter: bool, tys: &[(&El, Kind)], theme: &[Rgb], auto: ChartLook) -> (Axis, Axis, Option<Axis>, Vec<bool>) {
    let axis = |a: Option<&El>, theme: &[Rgb]| axis_in(a, theme, auto);
    let vals_ax: Vec<&El> = plot.children("c:valAx").take(MAX_VAL_AXES).collect();
    let horiz_pos = |a: &&El| matches!(a.child("c:axPos").and_then(|p| p.attr("val")), Some("b" | "t"));
    let cat_el = plot.els().find(|e| matches!(e.name.as_str(), "c:catAx" | "c:dateAx"));
    if scatter {
        let x = vals_ax.iter().copied().find(horiz_pos).or_else(|| vals_ax.first().copied());
        let y = vals_ax.iter().copied().find(|a| !horiz_pos(a)).or_else(|| vals_ax.iter().copied().find(|a| Some(*a) != x));
        return (axis(x, theme), axis(y, theme), None, vec![false; tys.len()]);
    }
    // One id -> axis map (the first axis with an id wins), so matching stays linear in the axes.
    let mut by_id: HashMap<&str, &El> = HashMap::new();
    for a in &vals_ax {
        if let Some(id) = a.child("c:axId").and_then(|i| i.attr("val")) {
            by_id.entry(id).or_insert(*a);
        }
    }
    let refs: Vec<Option<&El>> = tys.iter().map(|(ty, _)| value_axis_of(&by_id, ty)).collect();
    // One chart type keeps the first value axis; with several, the primary one is the first of
    // theirs not on the right.
    let primary = if tys.len() > 1 {
        let right = |a: &&El| a.child("c:axPos").and_then(|p| p.attr("val")) == Some("r");
        refs.iter().flatten().copied().find(|a| !right(a)).or_else(|| refs.iter().flatten().copied().next()).or_else(|| vals_ax.first().copied())
    } else {
        vals_ax.first().copied()
    };
    let secondary: Vec<bool> = refs.iter().map(|r| tys.len() > 1 && r.is_some_and(|a| primary.is_some_and(|p| !std::ptr::eq(a, p)))).collect();
    let sec = refs.iter().zip(&secondary).find(|(_, s)| **s).map(|(r, _)| axis(*r, theme));
    (axis(cat_el, theme), axis(primary, theme), sec, secondary)
}

/// The value axis a chart type element names by its `c:axId`s: the first of its first
/// [`MAX_AX_IDS`] ids found among the plot area's value axes.
fn value_axis_of<'a>(by_id: &HashMap<&str, &'a El>, ty: &El) -> Option<&'a El> {
    ty.children("c:axId").take(MAX_AX_IDS).filter_map(|a| a.attr("val")).find_map(|id| by_id.get(id).copied())
}

/// The chart's title. An empty `c:title` shows Word's automatic title unless it is deleted: the
/// series name of a one-series chart, else the placeholder "Chart Title".
pub(super) fn title_of<S: std::borrow::Borrow<Series>>(chart: &El, series: &[S]) -> Option<String> {
    let auto_deleted = chart.child("c:autoTitleDeleted").and_then(|a| a.attr("val")).is_some_and(truthy);
    let auto = || match series {
        _ if auto_deleted => None,
        [s] => Some(s.borrow().name.clone()).filter(|n| !n.is_empty()),
        _ => Some("Chart Title".to_string()),
    };
    chart.child("c:title").and_then(|t| title_text(t).or_else(auto))
}

/// Whether a `c:dLbls` shows the values (`None` when there's none, or it doesn't say).
fn show_values(d: Option<&El>) -> Option<bool> {
    let d = d?;
    if d.child("c:delete").and_then(|e| e.attr("val")).is_some_and(truthy) {
        return Some(false);
    }
    d.child("c:showVal").map(|v| v.attr("val").is_none_or(truthy))
}

/// Keeps what a labelled series' labels draw from: its values as the file has them, their sum
/// (for percentages) and the category names when a label shows them.
fn keep_label_data(s: &mut Series, cats: &[String]) {
    if s.labels != Some(true) {
        return;
    }
    s.raw = s.values.clone();
    s.label_total = s.values.iter().map(|v| v.unwrap_or(0.0).max(0.0)).sum();
    if std::iter::once(&s.label_parts).chain(s.point_labels.iter().flatten()).any(|p| p.cat_name == Some(true)) {
        s.label_cats = cats.to_vec();
    }
}

/// The longest data label separator kept, in characters.
const MAX_SEPARATOR: usize = 255;

/// The settings of a `c:dLbls` or `c:dLbl`. A deleted one shows nothing. A flag without `val`
/// means true.
fn label_parts(d: &El) -> LabelParts {
    let flag = |n: &str| d.child(n).map(|v| v.attr("val").is_none_or(truthy));
    if d.child("c:delete").and_then(|e| e.attr("val")).is_some_and(truthy) {
        let off = Some(false);
        return LabelParts { ser_name: off, cat_name: off, val: off, percent: off, ..LabelParts::default() };
    }
    let fmt = d
        .child("c:numFmt")
        .filter(|f| !f.attr("sourceLinked").is_some_and(truthy))
        .and_then(|f| f.attr("formatCode"))
        .filter(|f| !f.is_empty() && f.len() <= MAX_FORMAT_CODE)
        .map(str::to_string);
    let pos = d.child("c:dLblPos").and_then(|p| p.attr("val")).map(|v| match v {
        "bestFit" => LabelPos::BestFit,
        "ctr" => LabelPos::Center,
        "inEnd" => LabelPos::InsideEnd,
        "inBase" => LabelPos::InsideBase,
        "outEnd" => LabelPos::OutsideEnd,
        _ => LabelPos::Other,
    });
    LabelParts {
        ser_name: flag("c:showSerName"),
        cat_name: flag("c:showCatName"),
        val: flag("c:showVal"),
        percent: flag("c:showPercent"),
        separator: d.child("c:separator").map(|t| t.text().chars().take(MAX_SEPARATOR).collect()),
        fmt,
        pos,
    }
}

/// The per-point label settings of a series' `c:dLbls` (`c:dLbl`), one per point (the first
/// for an index wins; indexes past the series' points are ignored).
fn point_label_parts(d: Option<&El>, points: usize) -> Vec<Option<LabelParts>> {
    let Some(d) = d else { return Vec::new() };
    let mut out: Vec<Option<LabelParts>> = Vec::new();
    for l in d.children("c:dLbl") {
        let Some(i) = l.child("c:idx").and_then(|e| e.attr("val")).and_then(int).and_then(|i| usize::try_from(i).ok()) else { continue };
        if i >= points {
            continue;
        }
        if out.is_empty() {
            out.resize(points, None);
        }
        if let Some(slot) = out.get_mut(i).filter(|s| s.is_none()) {
            *slot = Some(label_parts(l));
        }
    }
    out
}

/// Settles what each of a series' labels shows: its own settings over the chart type's, each
/// point's over the series', with the percentage only in pie and doughnut charts. Marks the
/// series as labelled when any point shows a label.
fn resolve_labels(s: &mut Series, type_parts: &LabelParts, kind: Kind) {
    let pie = matches!(kind, Kind::Pie | Kind::Doughnut);
    let fix = |p: &mut LabelParts| {
        if !pie {
            p.percent = Some(false);
        }
    };
    let mut parts = s.label_parts.over(type_parts);
    // The value flag keeps its own inheritance (a series' `c:delete` beats the chart type's).
    parts.val = s.labels;
    fix(&mut parts);
    let mut any = parts.shows();
    for p in s.point_labels.iter_mut().flatten() {
        let mut q = p.over(&parts);
        fix(&mut q);
        any |= q.shows();
        *p = q;
    }
    s.label_parts = parts;
    s.labels = Some(any);
}

/// The most `c:legendEntry` elements read from a legend.
const MAX_LEGEND_ENTRIES: usize = 4096;

/// The entries a legend's `c:legendEntry` elements delete (`c:delete`, ECMA-376 Part 1
/// §21.2.2.40, §21.2.2.94), by their `c:idx`.
fn deleted_entries(legend: &El) -> Vec<usize> {
    legend
        .children("c:legendEntry")
        .take(MAX_LEGEND_ENTRIES)
        .filter(|e| e.child("c:delete").is_some_and(flag))
        .filter_map(|e| e.child("c:idx")?.attr("val").and_then(int).and_then(|i| usize::try_from(i).ok()))
        .collect()
}

/// The most category levels read from a multi-level cache.
const MAX_LEVELS: usize = 8;

/// The outer levels of a `c:cat` holding a multi-level string cache (`c:multiLvlStrCache`,
/// ECMA-376 Part 1 §21.2.2.115, `c:lvl` §21.2.2.99), innermost first after the first level
/// (which [`labels`] reads). Each is a list of groups: first category, the category after the
/// last, and the label. A group runs from its point's index to the next point's, or to the end.
pub(super) fn outer_levels(cat: &El) -> Vec<Vec<(usize, usize, String)>> {
    let Some(cache) = cat.find("c:multiLvlStrCache") else { return Vec::new() };
    let count = cache.child("c:ptCount").and_then(|c| c.attr("val")).and_then(int).unwrap_or(0).clamp(0, MAX_POINTS as i64) as usize;
    cache
        .children("c:lvl")
        .take(MAX_LEVELS)
        .skip(1)
        .map(|lvl| {
            let mut starts: Vec<(usize, String)> = lvl
                .children("c:pt")
                .take(MAX_POINTS)
                .filter_map(|p| {
                    let i = p.attr("idx").and_then(int).and_then(|i| usize::try_from(i).ok()).filter(|i| *i < count)?;
                    Some((i, label(&p.child("c:v").map(|v| v.text()).unwrap_or_default())))
                })
                .collect();
            starts.sort_by_key(|(i, _)| *i);
            starts.dedup_by_key(|(i, _)| *i);
            let ends: Vec<usize> = starts.iter().skip(1).map(|(i, _)| *i).chain(std::iter::once(count)).collect();
            starts.into_iter().zip(ends).map(|((a, text), b)| (a, b, text)).collect::<Vec<_>>()
        })
        .filter(|groups: &Vec<(usize, usize, String)>| !groups.is_empty())
        .collect()
}

fn legend_pos(chart: &El) -> Option<Pos> {
    chart.child("c:legend").map(|l| match l.child("c:legendPos").and_then(|p| p.attr("val")).unwrap_or("r") {
        "l" => Pos::Left,
        "t" | "tr" => Pos::Top,
        "b" => Pos::Bottom,
        _ => Pos::Right,
    })
}

/// The chart's text size (its `c:txPr` default run size, else the look's), points.
pub(super) fn text_size(space: &El, auto: ChartLook) -> f32 {
    given_text_size(space).unwrap_or(auto.text_size)
}

/// The `c:txPr` default run size of `space` (a chart space or an axis), points, when the file
/// sets one.
fn given_text_size(space: &El) -> Option<f32> {
    space.child("c:txPr").and_then(|t| t.find("a:defRPr")).and_then(|d| d.attr("sz")).and_then(int).map(|v| (v as f32 / 100.0).clamp(6.0, 24.0))
}

impl Series {
    /// One `c:ser`: its name, colours, line, values (`c:val`; for scatter and bubble charts
    /// `c:yVal`, `c:xVal` and `c:bubbleSize`), point colours and outlines from `c:dPt`, labels,
    /// trendlines and error bars. At most `cap` points.
    fn parse(ser: &El, scatter: bool, theme: &[Rgb], cap: usize) -> Series {
        let name = ser.child("c:tx").and_then(|t| t.find("c:v")).map(|v| label(v.text().trim())).unwrap_or_default();
        let idx = ser.child("c:idx").and_then(|e| e.attr("val")).and_then(|v| v.trim().parse::<u32>().ok()).and_then(|v| usize::try_from(v).ok());
        let sp = ser.child("c:spPr");
        let ln = sp.and_then(|p| p.child("a:ln"));
        let marker = ser.child("c:marker").and_then(|m| m.child("c:spPr")).and_then(|p| fill_colour(p, theme));
        let color = sp.and_then(|p| fill_colour(p, theme)).or_else(|| ln.and_then(|l| fill_colour(l, theme))).or(marker);
        let line_w = ln.and_then(|l| l.attr("w")).and_then(|v| measure(v, 12_700.0)).map_or(LINE_W, |w| w.clamp(0.0, 20.0));
        let line = ln.is_none_or(|l| l.child("a:noFill").is_none());
        let (values, fmt) = numbers(ser.child(if scatter { "c:yVal" } else { "c:val" }), cap);
        let (mut xs, x_fmt) = if scatter { numbers(ser.child("c:xVal"), cap) } else { (Vec::new(), None) };
        if scatter && xs.is_empty() {
            xs = (1..=values.len()).map(|i| Some(i as f64)).collect();
        }
        // Only bubble series have `c:bubbleSize`.
        let (sizes, _) = if scatter { numbers(ser.child("c:bubbleSize"), cap) } else { (Vec::new(), None) };
        let mut points = vec![PointFmt::default(); values.len()];
        // A visible line's colour (`fill_colour` is `None` for `a:noFill`).
        let mut outlines = vec![ln.and_then(|l| fill_colour(l, theme)); values.len()];
        let mut point_invert = vec![None; values.len()];
        let mut explosion = vec![explosion_of(ser).unwrap_or(0); values.len()];
        for dpt in ser.children("c:dPt") {
            let i = dpt.child("c:idx").and_then(|e| e.attr("val")).and_then(int).and_then(|i| usize::try_from(i).ok());
            let sp = dpt.child("c:spPr");
            if let Some(slot) = i.and_then(|i| points.get_mut(i)) {
                // A later `c:dPt` for the same point replaces only what it has, its `c:spPr` (fill
                // and line) and its `c:marker` each as a whole, as Word reads it.
                if let Some(sp) = sp {
                    slot.fill = fill_colour(sp, theme);
                    slot.line = sp.child("a:ln").and_then(|l| fill_colour(l, theme));
                }
                if let Some(m) = dpt.child("c:marker") {
                    slot.marker = m.child("c:spPr").and_then(|p| fill_colour(p, theme));
                }
            }
            // The point's own `a:ln`, even `a:noFill`, replaces the series line.
            if let (Some(l), Some(slot)) = (sp.and_then(|p| p.child("a:ln")), i.and_then(|i| outlines.get_mut(i))) {
                *slot = fill_colour(l, theme);
            }
            if let Some(slot) = i.and_then(|i| point_invert.get_mut(i)) {
                *slot = dpt.child("c:invertIfNegative").map(flag);
            }
            if let (Some(e), Some(slot)) = (explosion_of(dpt), i.and_then(|i| explosion.get_mut(i))) {
                *slot = e;
            }
        }
        // Only a solid (or automatic) series fill inverts.
        let solid = sp.is_none_or(|p| !p.els().any(|e| matches!(e.name.as_str(), "a:gradFill" | "a:pattFill" | "a:blipFill")));
        let invert = solid && ser.child("c:invertIfNegative").is_some_and(flag);
        let invert_fill = invert_colour(ser, theme);
        let labels = show_values(ser.child("c:dLbls"));
        let label_parts = ser.child("c:dLbls").map(label_parts).unwrap_or_default();
        let point_labels = point_label_parts(ser.child("c:dLbls"), values.len());
        let order = ser.child("c:order").and_then(|e| e.attr("val")).and_then(int);
        let smooth = ser.child("c:smooth").is_some_and(|e| e.attr("val").is_none_or(truthy));
        Series {
            name,
            idx,
            order,
            color,
            line_w,
            line,
            values,
            xs,
            sizes,
            points,
            outlines,
            fmt,
            x_fmt,
            labels,
            label_parts,
            point_labels,
            label_cats: Vec::new(),
            label_total: 0.0,
            raw: Vec::new(),
            trendlines: trendline::parse(ser, theme),
            invert,
            invert_fill,
            point_invert,
            smooth,
            explosion,
            err_bars: errbars::parse(ser, theme),
            shading: sp.and_then(|p| p.child("a:gradFill")).and_then(|g| read_fill(g, theme, None)).filter(|f| matches!(f, Fill::Gradient(_))),
        }
    }
}

/// A boolean element's `val` (`xsd:boolean`, default true).
fn flag(e: &El) -> bool {
    e.attr("val").is_none_or(truthy)
}

/// Word 2010's colour for a series' negative bars: the solid fill of `c14:invertSolidFillFmt`
/// in the series' extension `{6F2FDCE9-48DA-4B69-8628-5D25D57E5C99}` ([MS-ODRAWXML] 2.7.1.1).
fn invert_colour(ser: &El, theme: &[Rgb]) -> Option<Rgb> {
    ser.child("c:extLst")?
        .children("c:ext")
        .filter(|x| x.attr("uri").is_some_and(|u| u.trim().eq_ignore_ascii_case("{6F2FDCE9-48DA-4B69-8628-5D25D57E5C99}")))
        .flat_map(|x| x.els())
        .filter(|f| f.local() == "invertSolidFillFmt")
        .flat_map(|f| f.els())
        .filter(|p| p.local() == "spPr" && p.child("a:solidFill").is_some())
        .find_map(|p| fill_colour(p, theme))
}

/// Largest pie slice explosion honoured, percent of the radius.
const MAX_EXPLOSION: i64 = 400;

/// The `c:explosion` of a series or data point, percent of the radius (clamped to 0..400).
fn explosion_of(el: &El) -> Option<u32> {
    let v = el.child("c:explosion")?.attr("val").and_then(int)?;
    u32::try_from(v.clamp(0, MAX_EXPLOSION)).ok()
}

/// Longest number-format code honoured (the limit spreadsheet apps use); longer ones are ignored.
const MAX_FORMAT_CODE: usize = 255;

/// Category labels of a `c:cat` (string or number cache), capped. Numbers show in the cache's
/// format code (dates included); text and `General` numbers as they are stored.
pub(super) fn labels(el: Option<&El>, cap: usize, date1904: bool) -> Vec<String> {
    let Some(el) = el else { return Vec::new() };
    // A multi-level cache: its first level holds a label per category (its count is the cache's).
    if let Some(multi) = el.find("c:multiLvlStrCache") {
        let count = multi.child("c:ptCount").and_then(|c| c.attr("val")).and_then(int).unwrap_or(0).clamp(0, cap as i64) as usize;
        let Some(lvl) = multi.child("c:lvl") else { return vec![String::new(); count] };
        let mut out = pts(lvl, cap);
        if out.len() < count {
            out.resize(count, None);
        }
        return out.into_iter().map(|p| label(&p.unwrap_or_default())).collect();
    }
    let Some(cache) = el.find("c:strCache").or_else(|| el.find("c:numCache")).or_else(|| el.find("c:strLit")).or_else(|| el.find("c:numLit")) else {
        return Vec::new();
    };
    let code =
        cache.child("c:formatCode").map(|f| f.text()).filter(|f| !f.is_empty() && f.len() <= MAX_FORMAT_CODE && !f.eq_ignore_ascii_case("General"));
    pts(cache, cap)
        .into_iter()
        .map(|p| {
            let text = p.unwrap_or_default();
            match (code.as_deref(), text.trim().parse::<f64>()) {
                (Some(code), Ok(v)) if v.is_finite() => label(&category_text(v, code, 1.0, date1904)),
                _ => label(&text),
            }
        })
        .collect()
}

/// A number in its format code: a date or time for date codes (serial days, from 1904 when
/// `date1904`), else as [`format_value`] with tick step `step`.
pub(super) fn category_text(v: f64, code: &str, step: f64, date1904: bool) -> String {
    match excel_stamp(v, date1904) {
        Some(t) if is_date_code(code) => date_text(t, code),
        _ => format_value(v, code, step),
    }
}

/// Values of a `c:val`-style element (number cache or literal), capped; with its format code.
pub(super) fn numbers(el: Option<&El>, cap: usize) -> (Vec<Option<f64>>, Option<String>) {
    let Some(cache) = el.and_then(|e| e.find("c:numCache").or_else(|| e.find("c:numLit"))) else {
        return (Vec::new(), None);
    };
    let fmt = cache.child("c:formatCode").map(|f| f.text()).filter(|f| !f.is_empty() && f.len() <= MAX_FORMAT_CODE);
    let vals = pts(cache, cap).into_iter().map(|p| p.and_then(|t| t.trim().parse::<f64>().ok()).filter(|v| v.is_finite())).collect();
    (vals, fmt)
}

/// The `c:pt` texts of a cache by index. Indexes and counts from the file are capped.
fn pts(cache: &El, cap: usize) -> Vec<Option<String>> {
    let declared = cache.child("c:ptCount").and_then(|c| c.attr("val")).and_then(int).unwrap_or(0).clamp(0, cap as i64) as usize;
    let mut out: Vec<Option<String>> = vec![None; declared];
    for p in cache.children("c:pt") {
        let Some(i) = p.attr("idx").and_then(int).and_then(|i| usize::try_from(i).ok()) else { continue };
        if i >= cap {
            continue;
        }
        if out.len() <= i {
            out.resize(i + 1, None);
        }
        if let Some(slot) = out.get_mut(i) {
            *slot = p.child("c:v").map(|v| v.text());
        }
    }
    out
}

/// An axis in the modern look.
#[cfg(test)]
pub(super) fn axis(a: Option<&El>, theme: &[Rgb]) -> Axis {
    axis_in(a, theme, ChartLook::MODERN)
}

/// An axis as the file states it, with `auto`'s defaults for what it leaves out.
fn axis_in(a: Option<&El>, theme: &[Rgb], auto: ChartLook) -> Axis {
    let Some(a) = a else { return Axis { deleted: true, ..Default::default() } };
    let (grid, grid_style) = gridlines(a.child("c:majorGridlines"), theme, auto.grid);
    let (minor_grid, minor_style) = gridlines(a.child("c:minorGridlines"), theme, MINOR_GRID);
    let scaling = a.child("c:scaling");
    let num =
        |n: &str| scaling.and_then(|s| s.child(n)).and_then(|e| e.attr("val")).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
    let (disp_unit, disp_label) = a.child("c:dispUnits").map_or((None, None), disp_units);
    Axis {
        deleted: a.child("c:delete").and_then(|d| d.attr("val")).is_some_and(truthy),
        grid,
        grid_style,
        minor_grid,
        minor_style,
        title: a.child("c:title").map(|t| axis_title(t, theme, auto)),
        line: a.child("c:spPr").and_then(|p| p.child("a:ln")).and_then(|l| l.child("a:noFill")).is_none(),
        mid: a.child("c:crossBetween").and_then(|c| c.attr("val")) == Some("midCat"),
        min: num("c:min"),
        max: num("c:max"),
        major: a.child("c:majorUnit").and_then(|e| e.attr("val")).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0),
        fmt: a
            .child("c:numFmt")
            .filter(|f| f.attr("sourceLinked") != Some("1"))
            .and_then(|f| f.attr("formatCode"))
            .filter(|f| f.len() <= MAX_FORMAT_CODE)
            .map(str::to_string),
        reversed: scaling.and_then(|s| s.child("c:orientation")).and_then(|o| o.attr("val")) == Some("maxMin"),
        label_interval: interval(a, "c:tickLblSkip"),
        mark_interval: interval(a, "c:tickMarkSkip"),
        log_base: num("c:logBase").filter(|b| (2.0..=1000.0).contains(b)),
        disp_unit,
        disp_label,
        label_size: given_text_size(a),
        crosses: crosses(a),
        tick_pos: match a.child("c:tickLblPos").and_then(|e| e.attr("val")) {
            Some("low") => TickPos::Low,
            Some("high") => TickPos::High,
            Some("none") => TickPos::None,
            _ => TickPos::NextTo,
        },
        line_style: line_style(a.child("c:spPr"), theme),
        text: text_props(a, theme),
        major_tick: a.child("c:majorTickMark").map_or(TickMark::None, |t| TickMark::of(t.attr("val"))),
        minor_tick: a.child("c:minorTickMark").map_or(TickMark::None, |t| TickMark::of(t.attr("val"))),
    }
}

/// Where axis `a` crosses the other axis: `c:crossesAt` (a finite value), else `c:crosses`.
fn crosses(a: &El) -> Option<Crosses> {
    if let Some(v) = a.child("c:crossesAt").and_then(|e| e.attr("val")).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()) {
        return Some(Crosses::At(v));
    }
    Some(match a.child("c:crosses")?.attr("val")?.trim() {
        "min" => Crosses::Min,
        "max" => Crosses::Max,
        _ => Crosses::AutoZero,
    })
}

/// The colour and width (default 0.75 pt) of the line `sp`'s `a:ln` states, when it states a
/// colour.
fn line_style(sp: Option<&El>, theme: &[Rgb]) -> Option<(Rgb, f32)> {
    let ln = sp?.child("a:ln")?;
    let color = fill_colour(ln, theme)?;
    let width = ln.attr("w").and_then(|v| measure(v, 12_700.0)).filter(|w| w.is_finite()).map_or(0.75, |w| w.clamp(0.25, 20.0));
    Some((color, width))
}

/// The text properties chart element `e` states (a title, legend, axis or data table): each of
/// size, weight and colour from its rich text's first run, else its rich text's default run
/// properties, else its `c:txPr`'s.
pub(super) fn text_props(e: &El, theme: &[Rgb]) -> TextProps {
    let rich = e.child("c:tx").and_then(|t| t.child("c:rich"));
    let props: Vec<&El> = [
        rich.and_then(|r| r.find("a:r")).and_then(|r| r.child("a:rPr")),
        rich.and_then(|r| r.find("a:defRPr")),
        e.child("c:txPr").and_then(|t| t.find("a:defRPr")),
    ]
    .into_iter()
    .flatten()
    .collect();
    TextProps {
        size: props.iter().find_map(|p| p.attr("sz")).and_then(int).map(|v| (v as f32 / 100.0).clamp(6.0, 72.0)),
        bold: props.iter().find_map(|p| p.attr("b")).map(truthy),
        color: props.iter().find_map(|p| fill_colour(p, theme)),
    }
}

/// The chart's own text properties (its `c:txPr` default run properties), which its title,
/// legend, axes and data table inherit, and its title's style with them filled in. The size is
/// the chart's text size, kept apart in [`text_size`].
fn chart_text(space: &El, chart: &El, theme: &[Rgb]) -> (TextProps, TitleStyle) {
    let d = space.child("c:txPr").and_then(|t| t.find("a:defRPr"));
    let text = TextProps { size: None, bold: d.and_then(|d| d.attr("b")).map(truthy), color: d.and_then(|d| fill_colour(d, theme)) };
    let mut title = title_style(chart, theme);
    title.bold = title.bold.or(text.bold);
    title.color = title.color.or(text.color);
    (text, title)
}

/// A plot area's data table (`c:dTable`): its borders and text. Only under a category frame:
/// columns, lines and areas (not bars across, nor scatter, pie, doughnut or radar charts).
fn data_table(plot: &El, kind: Kind, horizontal: bool, theme: &[Rgb], auto: ChartLook) -> Option<DataTable> {
    if horizontal || matches!(kind, Kind::Scatter | Kind::Bubble | Kind::Pie | Kind::Doughnut | Kind::Radar | Kind::Surface) {
        return None;
    }
    let d = plot.child("c:dTable")?;
    let flag = |n: &str| d.child(n).is_some_and(|e| e.attr("val").is_none_or(truthy));
    Some(DataTable {
        horz: flag("c:showHorzBorder"),
        vert: flag("c:showVertBorder"),
        outline: flag("c:showOutline"),
        keys: flag("c:showKeys"),
        text: text_props(d, theme),
        line: line_style(d.child("c:spPr"), theme).unwrap_or((auto.axis, 0.75)),
    })
}

/// Where `c:layout/c:manualLayout` puts chart element `e` (edge mode only): x, y, width and
/// height as fractions of the chart (width and height 0 when the file gives none).
fn manual_layout(e: &El) -> Option<[f32; 4]> {
    let m = e.child("c:layout")?.child("c:manualLayout")?;
    let edge = |n: &str| m.child(n).and_then(|e| e.attr("val")) == Some("edge");
    if !edge("c:xMode") || !edge("c:yMode") {
        return None;
    }
    let frac = |n: &str| {
        m.child(n).and_then(|e| e.attr("val")).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0))
    };
    Some([frac("c:x")?, frac("c:y")?, frac("c:w").unwrap_or(0.0), frac("c:h").unwrap_or(0.0)])
}

/// The fill a `c:spPr` states for its area: solid, pattern (its foreground) or gradient.
pub(super) fn own_fill(sp: &El, theme: &[Rgb]) -> Option<Fill> {
    let f = sp.els().find(|e| matches!(e.name.as_str(), "a:solidFill" | "a:gradFill" | "a:pattFill"))?;
    read_fill(f, theme, None)
}

/// Most categories between labels or tick marks (`c:tickLblSkip`, `c:tickMarkSkip`); Word's own
/// limit is a little lower.
const MAX_INTERVAL: u32 = 32_000;

/// A category interval (`c:tickLblSkip`, `c:tickMarkSkip`) as the file states it; one out of
/// range counts as 1, every category.
fn interval(a: &El, name: &str) -> Option<u32> {
    let v = a.child(name)?.attr("val")?.trim().parse::<i64>().ok()?;
    Some(u32::try_from(v).ok().filter(|n| (1..=MAX_INTERVAL).contains(n)).unwrap_or(1))
}

/// A value axis' `c:dispUnits` (§21.2.2.46): the unit the tick labels are divided by (a built-in
/// one or `c:custUnit`, finite and > 0) and, with `c:dispUnitsLbl`, the label's text: its own rich
/// text, else the built-in unit's name (none for a custom unit).
fn disp_units(d: &El) -> (Option<f64>, Option<String>) {
    let (unit, name) = match d.child("c:builtInUnit").and_then(|b| b.attr("val")) {
        Some(v) => match v.trim() {
            "hundreds" => (Some(1e2), Some("Hundreds")),
            "thousands" => (Some(1e3), Some("Thousands")),
            "tenThousands" => (Some(1e4), Some("10000")),
            "hundredThousands" => (Some(1e5), Some("100000")),
            "millions" => (Some(1e6), Some("Millions")),
            "tenMillions" => (Some(1e7), Some("10000000")),
            "hundredMillions" => (Some(1e8), Some("100000000")),
            "billions" => (Some(1e9), Some("Billions")),
            "trillions" => (Some(1e12), Some("Trillions")),
            _ => (None, None),
        },
        None => {
            let cust = d.child("c:custUnit").and_then(|c| c.attr("val")).and_then(|v| v.trim().parse::<f64>().ok());
            (cust.filter(|u| u.is_finite() && *u > 0.0), None)
        }
    };
    let label = d.child("c:dispUnitsLbl").and_then(|l| title_text(l).or_else(|| name.map(str::to_string)));
    (unit, unit.and(label))
}

/// Default minor gridlines: text colour at 5 % on white.
const MINOR_GRID: Rgb = Rgb(0xF2, 0xF2, 0xF2);
/// Default axis title: 10 pt, not bold, in the chart text colour.
const AXIS_TITLE_SIZE: f32 = 10.0;

/// Whether gridlines `g` are drawn (present and their line not `a:noFill`) and their colour and
/// width (`c:spPr/a:ln`, else `default` at 0.75 pt).
fn gridlines(g: Option<&El>, theme: &[Rgb], default: Rgb) -> (bool, (Rgb, f32)) {
    let Some(g) = g else { return (false, (default, 0.75)) };
    let ln = g.child("c:spPr").and_then(|p| p.child("a:ln"));
    let on = ln.and_then(|l| l.child("a:noFill")).is_none();
    let color = ln.and_then(|l| fill_colour(l, theme)).unwrap_or(default);
    let width = ln.and_then(|l| l.attr("w")).and_then(|v| measure(v, 12_700.0)).filter(|w| w.is_finite()).unwrap_or(0.75).clamp(0.25, 6.0);
    (on, (color, width))
}

/// An axis's `c:title`: its text (Word's placeholder "Axis Title" when it has none) in the size,
/// colour and weight of its first run, else of the paragraph's or the title's own `c:txPr`
/// defaults, else 10 pt in the chart look's text colour and weight.
fn axis_title(t: &El, theme: &[Rgb], auto: ChartLook) -> AxisTitle {
    let text = title_text(t).unwrap_or_else(|| "Axis Title".to_string());
    let rich = t.child("c:tx").and_then(|x| x.child("c:rich"));
    let props: Vec<&El> =
        [rich.and_then(|r| r.find("a:rPr")), rich.and_then(|r| r.find("a:defRPr")), t.child("c:txPr").and_then(|x| x.find("a:defRPr"))]
            .into_iter()
            .flatten()
            .collect();
    let size = props.iter().find_map(|p| p.attr("sz")).and_then(int).map_or(AXIS_TITLE_SIZE, |v| (v as f32 / 100.0).clamp(6.0, 36.0));
    let bold = props.iter().find_map(|p| p.attr("b")).map_or(auto.axis_title_bold, truthy);
    let color = props.iter().find_map(|p| fill_colour(p, theme)).unwrap_or(auto.text);
    AxisTitle { text, size, color, bold }
}

/// How the file draws the title: where `c:layout/c:manualLayout` puts its top-left corner (edge
/// mode only, as fractions of the chart's width and height) and its first run's size, weight and
/// colour. Anything the file leaves out keeps the default.
#[derive(Clone, Copy, Default)]
pub(super) struct TitleStyle {
    pub(super) at: Option<(f32, f32)>,
    /// `c:overlay`: the title is drawn over the plot and takes no room from it.
    pub(super) overlay: bool,
    pub(super) size: Option<f32>,
    pub(super) bold: Option<bool>,
    pub(super) color: Option<Rgb>,
}

pub(super) fn title_style(chart: &El, theme: &[Rgb]) -> TitleStyle {
    let Some(t) = chart.child("c:title") else { return TitleStyle::default() };
    let at = t.child("c:layout").and_then(|l| l.child("c:manualLayout")).and_then(|m| {
        let edge = |mode: &str| m.child(mode).and_then(|e| e.attr("val")) == Some("edge");
        let frac = |name: &str| m.child(name).and_then(|e| e.attr("val")).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite());
        (edge("c:xMode") && edge("c:yMode")).then_some(())?;
        Some((frac("c:x")?.clamp(0.0, 1.0), frac("c:y")?.clamp(0.0, 1.0)))
    });
    // The first run's properties, else the paragraph defaults: never a later run's.
    let rpr = t.child("c:tx").and_then(|tx| tx.find("a:r")).and_then(|r| r.child("a:rPr")).or_else(|| t.find("a:defRPr"));
    TitleStyle {
        at,
        overlay: t.child("c:overlay").and_then(|o| o.attr("val")).is_some_and(truthy),
        size: rpr.and_then(|r| r.attr("sz")).and_then(int).map(|v| (v as f32 / 100.0).clamp(6.0, 72.0)),
        bold: rpr.and_then(|r| r.attr("b")).map(truthy),
        color: rpr.and_then(|r| fill_colour(r, theme)),
    }
}

fn title_text(t: &El) -> Option<String> {
    let tx = t.child("c:tx")?;
    let s = match tx.child("c:rich") {
        Some(rich) => {
            let mut s = String::new();
            rich_into(rich, &mut s);
            s
        }
        None => tx.find("c:v").map(|v| v.text()).unwrap_or_default(),
    };
    let s = label(s.trim());
    (!s.is_empty()).then_some(s)
}

/// The `a:t` runs under an element, in order.
fn rich_into(e: &El, s: &mut String) {
    for c in e.els() {
        if c.name == "a:t" {
            s.push_str(&c.text());
        } else {
            rich_into(c, s);
        }
    }
}

pub(super) fn truthy(v: &str) -> bool {
    matches!(v.trim(), "1" | "true")
}

/// Series lines (`c:serLines`) of a stacked bar chart type: their colour and width. They join
/// stacked segments only; clustered bars ignore them.
fn ser_lines(ty: &El, kind: Kind, grouping: Grouping, theme: &[Rgb]) -> Option<(Rgb, f32)> {
    if kind != Kind::Bar || grouping == Grouping::Clustered {
        return None;
    }
    ty.child("c:serLines").and_then(|l| outline(l.child("c:spPr"), theme))
}
