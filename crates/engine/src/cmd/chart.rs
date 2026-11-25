//! Insert › Chart and the Chart Design tab: insert a chart, change its type, data, title, legend,
//! data labels, axis titles, gridlines, data table, lines, trendlines, up/down bars and value axis
//! (Format Axis: bounds, major unit, number format).
//!
//! A chart is an inline [`InlineObject::Graphic`] whose graphic keeps its model
//! ([`ChartSpec`]); it is drawn by the same code that draws charts read from files, and saved as
//! a chart part with its data in it (see `wordcraft_docx::chart_xml`). Charts made by other
//! programs are shown as they are; the chart commands only edit charts with a model.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::chart::{
    ChartSeries, ChartSpec, ChartType, DataTable, ErrorBars, GridKind, LegendPos, MAX_AXIS_STEPS, MAX_FORMAT, MAX_POINTS, MAX_SERIES, Trendline,
};
use wordcraft_doc::graphic::{Graphic, GraphicKind};
use wordcraft_doc::para::{Float, InlineObject};
use wordcraft_doc::props::Rgb;

use super::objects::selected;
use super::{delete_selection, sel_result};
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

/// A new chart's size: 15 × 7.5 cm, points.
pub const DEFAULT_W: f32 = 15.0 / 2.54 * 72.0;
pub const DEFAULT_H: f32 = 7.5 / 2.54 * 72.0;

const TYPES: &str = "column|columnStacked|columnPercent|bar|barStacked|barPercent|line|lineStacked|linePercent|area|areaStacked|areaPercent|pie|doughnut|scatter|radar|radarMarkers|radarFilled";
const DATA: &str = r#"{"categories": [string], "series": [{"name": string, "values": [number|null]}]}"#;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("insert.chart", "Chart", "Insert › Illustrations", insert).params(
            r#"{"type"?: "column|columnStacked|columnPercent|bar|barStacked|barPercent|line|lineStacked|linePercent|area|areaStacked|areaPercent|pie|doughnut|scatter|radar|radarMarkers|radarFilled", "data"?: {"categories": [string], "series": [{"name": string, "values": [number|null]}]}, "title"?: string, "legend"?: "right|left|top|bottom|none", "dataLabels"?: bool, "width"?: pt, "height"?: pt} (no params: the chart type picker)"#,
        ),
        CommandSpec::new("chart.type", "Change Chart Type", "Chart Design › Type", |s, v| {
            let kind = chart_type(v)?.ok_or_else(|| CmdError::Params(format!("`type` is required: {TYPES}")))?;
            edit(s, |c| {
                c.set_kind(kind);
                Ok(())
            })
        })
        .params(r#"{"type": "column|columnStacked|columnPercent|bar|barStacked|barPercent|line|lineStacked|linePercent|area|areaStacked|areaPercent|pie|doughnut|scatter|radar|radarMarkers|radarFilled"}"#)
        .when(has_chart),
        CommandSpec::new("chart.editData", "Edit Data", "Chart Design › Data", |s, v| {
            let d = v.get("data").unwrap_or(v);
            let (cats, series) = (d.get("categories"), d.get("series"));
            if cats.is_none() && series.is_none() {
                return Err(CmdError::Params(format!("`data` is required: {DATA}")));
            }
            let cats = cats.map(categories).transpose()?;
            let series = series.map(series_list).transpose()?;
            edit(s, move |c| {
                if let Some(cats) = &cats {
                    c.categories = cats.clone();
                }
                if let Some(series) = &series {
                    c.series = series.clone();
                }
                Ok(())
            })
        })
        .params(r#"{"data": {"categories"?: [string], "series"?: [{"name": string, "values": [number|null]}]}}"#)
        .when(has_chart),
        CommandSpec::new("chart.switchRowColumn", "Switch Row/Column", "Chart Design › Data", |s, _| {
            edit(s, |c| {
                *c = c.switch_row_column().map_err(CmdError::Params)?;
                Ok(())
            })?;
            let chart = selected_chart(s).ok_or_else(|| CmdError::Disabled("select a chart first".into()))?;
            Ok(json!({"categories": chart.categories.len(), "series": chart.series.len()}))
        })
        .when(has_chart),
        CommandSpec::new("chart.title", "Chart Title", "Chart Design › Chart Layouts › Add Chart Element", |s, v| {
            let text = match v.get("text") {
                Some(Value::String(t)) => Some(Some(t.clone())),
                Some(Value::Null) => Some(None),
                None => None,
                Some(_) => return Err(CmdError::Params("`text`: a string, or null for no title".into())),
            };
            edit(s, move |c| {
                c.title = match &text {
                    Some(t) => t.clone(),
                    // No text given: switch the title on (placeholder) or off.
                    None if c.title.is_some() => None,
                    None => Some("Chart Title".into()),
                };
                Ok(())
            })
        })
        .params(r#"{"text"?: string|null} (no text: switch the title on or off)"#)
        .when(has_chart),
        CommandSpec::new("chart.legend", "Legend", "Chart Design › Chart Layouts › Add Chart Element", |s, v| {
            let pos = match p::str(v, "pos").or_else(|| p::str(v, "position")) {
                Some(id) if id.eq_ignore_ascii_case("none") => Some(None),
                Some(id) => Some(Some(LegendPos::from_id(id).ok_or_else(|| CmdError::Params("`pos`: right|left|top|bottom|none".into()))?)),
                None => None,
            };
            edit(s, move |c| {
                c.legend = match pos {
                    Some(p) => p,
                    None if c.legend.is_some() => None,
                    None => Some(LegendPos::Bottom),
                };
                Ok(())
            })
        })
        .params(r#"{"pos"?: "right|left|top|bottom|none"} (no pos: switch the legend on or off)"#)
        .when(has_chart),
        CommandSpec::new("chart.dataLabels", "Data Labels", "Chart Design › Chart Layouts › Add Chart Element", |s, v| {
            p::check_switch(v)?;
            let on = p::bool(v, "on").or_else(|| p::bool(v, "value"));
            edit(s, move |c| {
                c.data_labels = on.unwrap_or(!c.data_labels);
                Ok(())
            })
        })
        .params(r#"{"on"?: bool} (no value: switch the data labels on or off)"#)
        .when(has_chart),
        CommandSpec::new("chart.axisTitle", "Axis Titles", "Chart Design › Chart Layouts › Add Chart Element", axis_title)
            .params(
                r#"{"axis": "horizontal|vertical", "text"?: string|null} (no text: switch the title on ("Axis Title") or off; null or "" removes it; returns both titles)"#,
            )
            .when(has_chart),
        CommandSpec::new("chart.gridlines", "Gridlines", "Chart Design › Chart Layouts › Add Chart Element", gridlines)
            .params(r#"{"kind": "majorHorizontal|majorVertical|minorHorizontal|minorVertical", "on"?: bool} (no on: switch them on or off; returns all four)"#)
            .when(has_chart),
        CommandSpec::new("chart.axis", "Axis Options", "Chart Design › Chart Layouts › Add Chart Element", axis)
            .params(
                r#"{"min"?: number|null, "max"?: number|null, "majorUnit"?: number|null, "numberFormat"?: string|null} (the value axis; a key left out keeps its setting, null = Auto, "" = General; returns the axis)"#,
            )
            .when(has_chart),
        CommandSpec::new("chart.dataTable", "Data Table", "Chart Design › Chart Layouts › Add Chart Element", data_table)
            .params(r#"{"show": "none|keys|noKeys"} (keys: With Legend Keys; column, bar, line and area charts)"#)
            .when(has_chart),
        CommandSpec::new("chart.lines", "Lines", "Chart Design › Chart Layouts › Add Chart Element", lines)
            .params(r#"{"dropLines"?: bool, "highLowLines"?: bool} (drop lines: line and area charts; high-low lines: line charts; a key left out keeps its setting)"#)
            .when(has_chart),
        CommandSpec::new("chart.trendline", "Trendline", "Chart Design › Chart Layouts › Add Chart Element", trendline)
            .params(
                r#"{"kind": "none|linear|exponential|linearForecast|movingAverage", "series"?: index} (no series: every series; unstacked column, bar, line, area and scatter charts; returns each series' trendline)"#,
            )
            .when(has_chart),
        CommandSpec::new("chart.errorBars", "Error Bars", "Chart Design › Chart Layouts › Add Chart Element", error_bars)
            .params(
                r#"{"kind": "none|standardError|percentage|standardDeviation"} (every series; percentage: 5%, standard deviation: 1; column, bar, line, area and scatter charts, stacked or not)"#,
            )
            .when(has_chart),
        CommandSpec::new("chart.upDownBars", "Up/Down Bars", "Chart Design › Chart Layouts › Add Chart Element", up_down_bars)
            .params(r#"{"on"?: bool} (line charts with at least two series; no value: switch them on or off)"#)
            .when(has_chart),
    ]
}

/// The selected chart, or why there is none to edit.
fn chart_now(s: &Session) -> Result<Arc<ChartSpec>, CmdError> {
    selected_chart(s).ok_or_else(|| CmdError::Disabled("select a chart first".into()))
}

/// A chart type's name for messages (`pie`, `stacked column`…).
fn type_name(k: ChartType) -> String {
    k.label().to_lowercase()
}

fn data_table_json(c: &ChartSpec) -> Value {
    let show = match c.data_table {
        None => "none",
        Some(DataTable { keys: true }) => "keys",
        Some(DataTable { keys: false }) => "noKeys",
    };
    json!({"show": show})
}

/// Add Chart Element › Data Table: none, with legend keys or without, and return it.
fn data_table(s: &mut Session, v: &Value) -> CmdResult {
    let table = match p::str(v, "show").map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("none") => None,
        Some("keys") => Some(DataTable { keys: true }),
        Some("nokeys") => Some(DataTable { keys: false }),
        _ => return Err(CmdError::Params("`show`: none|keys|noKeys".into())),
    };
    let spec = chart_now(s)?;
    if !spec.kind.takes_data_table() {
        return Err(CmdError::Disabled(format!("a {} chart has no data table", type_name(spec.kind))));
    }
    edit(s, move |c| {
        c.data_table = table;
        Ok(())
    })?;
    Ok(data_table_json(&*chart_now(s)?))
}

/// Add Chart Element › Lines: drop lines (line and area charts) and high-low lines (line
/// charts), and return both.
fn lines(s: &mut Session, v: &Value) -> CmdResult {
    let flag = |k: &str| match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(CmdError::Params(format!("`{k}`: true or false"))),
    };
    let (drop, high_low) = (flag("dropLines")?, flag("highLowLines")?);
    if drop.is_none() && high_low.is_none() {
        return Err(CmdError::Params("`dropLines` or `highLowLines` is required".into()));
    }
    let spec = chart_now(s)?;
    let k = spec.kind;
    if !k.takes_drop_lines() {
        return Err(CmdError::Disabled(format!("a {} chart has no drop lines or high-low lines", type_name(k))));
    }
    if high_low == Some(true) && !k.takes_high_low_lines() {
        return Err(CmdError::Disabled(format!("a {} chart has no high-low lines", type_name(k))));
    }
    edit(s, move |c| {
        if let Some(on) = drop {
            c.drop_lines = on;
        }
        if let Some(on) = high_low {
            c.high_low_lines = on;
        }
        Ok(())
    })?;
    let now = chart_now(s)?;
    Ok(json!({"dropLines": now.drop_lines, "highLowLines": now.high_low_lines}))
}

/// Add Chart Element › Trendline: one kind (or none) for one series or every series, and return
/// each series' trendline.
fn trendline(s: &mut Session, v: &Value) -> CmdResult {
    let kinds = "none|linear|exponential|linearForecast|movingAverage";
    let kind = match p::str(v, "kind") {
        Some(id) if id.trim().eq_ignore_ascii_case("none") => None,
        Some(id) => Some(Trendline::from_id(id).ok_or_else(|| CmdError::Params(format!("unknown trendline `{id}`: {kinds}")))?),
        None => return Err(CmdError::Params(format!("`kind`: {kinds}"))),
    };
    let series = match v.get("series") {
        None | Some(Value::Null) => None,
        Some(n) => Some(n.as_u64().and_then(|i| usize::try_from(i).ok()).ok_or_else(|| CmdError::Params("`series`: a series index from 0".into()))?),
    };
    let spec = chart_now(s)?;
    if !spec.kind.takes_trendline() {
        return Err(CmdError::Disabled(format!("a {} chart takes no trendline", type_name(spec.kind))));
    }
    if let Some(i) = series
        && i >= spec.series.len()
    {
        return Err(CmdError::Params(format!("`series` {i}: the chart has {} series", spec.series.len())));
    }
    edit(s, move |c| {
        for (i, ser) in c.series.iter_mut().enumerate() {
            if series.is_none_or(|n| n == i) {
                ser.trendline = kind;
            }
        }
        Ok(())
    })?;
    let now = chart_now(s)?;
    Ok(json!({"trendlines": now.series.iter().map(|ser| ser.trendline.map(Trendline::id)).collect::<Vec<_>>()}))
}

/// Add Chart Element › Error Bars: one kind (or none) for every series, and return it.
fn error_bars(s: &mut Session, v: &Value) -> CmdResult {
    let kinds = "none|standardError|percentage|standardDeviation";
    let kind = match p::str(v, "kind") {
        Some(id) if id.trim().eq_ignore_ascii_case("none") => None,
        Some(id) => Some(ErrorBars::from_id(id).ok_or_else(|| CmdError::Params(format!("unknown error bars `{id}`: {kinds}")))?),
        None => return Err(CmdError::Params(format!("`kind`: {kinds}"))),
    };
    let spec = chart_now(s)?;
    if !spec.kind.takes_error_bars() {
        return Err(CmdError::Disabled(format!("a {} chart takes no error bars", type_name(spec.kind))));
    }
    edit(s, move |c| {
        c.error_bars = kind;
        Ok(())
    })?;
    Ok(json!({"kind": chart_now(s)?.error_bars.map_or("none", ErrorBars::id)}))
}

/// Add Chart Element › Up/Down Bars (line charts with at least two series), and return it.
fn up_down_bars(s: &mut Session, v: &Value) -> CmdResult {
    p::check_switch(v)?;
    let on = p::bool(v, "on").or_else(|| p::bool(v, "value"));
    let spec = chart_now(s)?;
    if !spec.kind.takes_high_low_lines() {
        return Err(CmdError::Disabled(format!("a {} chart has no up/down bars", type_name(spec.kind))));
    }
    if spec.series.len() < 2 {
        return Err(CmdError::Disabled("up/down bars need at least two series".into()));
    }
    edit(s, move |c| {
        c.up_down_bars = on.unwrap_or(!c.up_down_bars);
        Ok(())
    })?;
    Ok(json!({"on": chart_now(s)?.up_down_bars}))
}

/// Format Axis for the selected chart's value axis: change the settings named in `v`, and
/// return the axis as it then is.
fn axis(s: &mut Session, v: &Value) -> CmdResult {
    let spec = selected_chart(s).ok_or_else(|| CmdError::Disabled("select a chart first".into()))?;
    if spec.kind.is_round() {
        return Err(CmdError::Params(format!("a {} chart has no value axis", spec.kind.label().to_lowercase())));
    }
    let mut next = spec.value_axis.clone();
    // A key left out keeps its value; null is Auto.
    let number = |k: &str| -> Result<Option<Option<f64>>, CmdError> {
        match v.get(k) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(None)),
            Some(n) => match n.as_f64().filter(|x| x.is_finite()) {
                Some(x) => Ok(Some(Some(x))),
                None => Err(CmdError::Params(format!("`{k}`: a number, or null for Auto"))),
            },
        }
    };
    if let Some(x) = number("min")? {
        next.min = x;
    }
    if let Some(x) = number("max")? {
        next.max = x;
    }
    if let Some(x) = number("majorUnit")? {
        next.major_unit = x;
    }
    match v.get("numberFormat") {
        None => {}
        Some(Value::Null) => next.number_format = None,
        Some(Value::String(f)) if f.len() > MAX_FORMAT => {
            return Err(CmdError::Params(format!("`numberFormat`: at most {MAX_FORMAT} bytes")));
        }
        Some(Value::String(f)) => next.number_format = (!f.is_empty()).then(|| f.clone()),
        Some(_) => return Err(CmdError::Params("`numberFormat`: a format code, or null or \"\" for General".into())),
    }
    if let (Some(lo), Some(hi)) = (next.min, next.max)
        && lo >= hi
    {
        return Err(CmdError::Params(format!("the minimum ({lo}) must be less than the maximum ({hi})")));
    }
    if let Some(u) = next.major_unit {
        if u <= 0.0 {
            return Err(CmdError::Params("`majorUnit`: a number greater than 0".into()));
        }
        if let (Some(lo), Some(hi)) = (next.min, next.max)
            && (hi - lo) / u > MAX_AXIS_STEPS
        {
            return Err(CmdError::Params(format!("`majorUnit` {u} gives more than {MAX_AXIS_STEPS} steps from {lo} to {hi}")));
        }
    }
    if next != spec.value_axis {
        let set = next.clone();
        edit(s, move |c| {
            c.value_axis = set.clone();
            Ok(())
        })?;
    }
    let now = selected_chart(s).map(|c| c.value_axis.clone()).unwrap_or(next);
    Ok(json!({"min": now.min, "max": now.max, "majorUnit": now.major_unit, "numberFormat": now.number_format}))
}

/// The selected chart, when it has axes (not a pie or doughnut chart).
fn chart_with_axes(s: &Session) -> Result<Arc<ChartSpec>, CmdError> {
    let spec = selected_chart(s).ok_or_else(|| CmdError::Disabled("select a chart first".into()))?;
    if spec.kind.is_round() {
        return Err(CmdError::Params(format!("a {} chart has no axes", spec.kind.label().to_lowercase())));
    }
    Ok(spec)
}

fn titles_json(c: &ChartSpec) -> Value {
    json!({"horizontal": c.axis_titles.horizontal, "vertical": c.axis_titles.vertical})
}

/// Add Chart Element › Axis Titles: set, remove or switch the title of the horizontal or the
/// vertical axis (as drawn), and return both titles.
fn axis_title(s: &mut Session, v: &Value) -> CmdResult {
    let vertical = match v.get("axis").and_then(Value::as_str).map(|a| a.trim().to_ascii_lowercase()).as_deref() {
        Some("horizontal") => false,
        Some("vertical") => true,
        _ => return Err(CmdError::Params("`axis`: horizontal|vertical".into())),
    };
    let text = match v.get("text") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(t)) => Some(Some(t.clone())),
        Some(_) => return Err(CmdError::Params("`text`: a string, or null for no title".into())),
    };
    chart_with_axes(s)?;
    edit(s, move |c| {
        let slot = if vertical { &mut c.axis_titles.vertical } else { &mut c.axis_titles.horizontal };
        *slot = match &text {
            Some(t) => t.clone(),
            // No text given: switch the title on (placeholder) or off.
            None if slot.is_some() => None,
            None => Some("Axis Title".into()),
        };
        Ok(())
    })?;
    let now = selected_chart(s).ok_or_else(|| CmdError::Disabled("select a chart first".into()))?;
    Ok(titles_json(&now))
}

/// Add Chart Element › Gridlines: switch one kind of gridline on or off, and return all four.
fn gridlines(s: &mut Session, v: &Value) -> CmdResult {
    let kind = v
        .get("kind")
        .and_then(Value::as_str)
        .and_then(GridKind::from_id)
        .ok_or_else(|| CmdError::Params("`kind`: majorHorizontal|majorVertical|minorHorizontal|minorVertical".into()))?;
    let on = match v.get("on") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err(CmdError::Params("`on`: true or false".into())),
    };
    chart_with_axes(s)?;
    edit(s, move |c| {
        let next = on.unwrap_or(!c.gridlines.get(kind));
        c.gridlines.set(kind, next);
        Ok(())
    })?;
    let now = selected_chart(s).ok_or_else(|| CmdError::Disabled("select a chart first".into()))?;
    serde_json::to_value(now.gridlines).map_err(|e| CmdError::Params(e.to_string()))
}

/// The selected chart's model, when it has one.
pub fn selected_chart(s: &Session) -> Option<Arc<ChartSpec>> {
    match selected(s) {
        Some((_, InlineObject::Graphic { graphic, .. })) => graphic.chart.clone(),
        _ => None,
    }
}

fn has_chart(s: &Session) -> Option<&'static str> {
    match selected(s) {
        Some((_, InlineObject::Graphic { graphic, .. })) if graphic.chart.is_some() => None,
        Some((_, InlineObject::Graphic { graphic, .. })) if graphic.kind == GraphicKind::Chart => {
            Some("this chart was made in another program: WordCraft shows it but can't edit it")
        }
        _ => Some("select a chart first"),
    }
}

/// The graphic for `spec` drawn `w` × `h` points in the theme's colours.
pub fn chart_graphic(spec: ChartSpec, theme: &[Rgb], w: f32, h: f32) -> Graphic {
    let spec = spec.sanitized();
    let items = wordcraft_docx::chart_items(&spec, theme, w, h);
    Graphic { kind: GraphicKind::Chart, items, w, h, source: None, chart: Some(Arc::new(spec)), smart_art: None, chart_data: None }
}

/// `type` of the params, if given.
fn chart_type(v: &Value) -> Result<Option<ChartType>, CmdError> {
    match p::str(v, "type") {
        Some(id) => ChartType::from_id(id).map(Some).ok_or_else(|| CmdError::Params(format!("unknown chart type `{id}`: {TYPES}"))),
        None if v.get("type").is_some_and(|t| !t.is_null()) => Err(CmdError::Params(format!("`type`: {TYPES}"))),
        None => Ok(None),
    }
}

fn insert(s: &mut Session, v: &Value) -> CmdResult {
    let kind = chart_type(v)?;
    // No type and no data: Insert › Chart's picker, as the ribbon button does.
    if kind.is_none() && v.get("data").is_none() {
        s.push_ui_request(json!({"open": "insertChart"}));
        return sel_result(s);
    }
    let kind = kind.unwrap_or_default();
    let mut spec = ChartSpec::sample(kind);
    if let Some(d) = v.get("data") {
        spec.categories = d.get("categories").map(categories).transpose()?.unwrap_or_default();
        spec.series = d.get("series").map(series_list).transpose()?.unwrap_or_default();
        if spec.series.is_empty() {
            return Err(CmdError::Params(format!("`data.series` needs at least one series: {DATA}")));
        }
    }
    spec.title = p::str(v, "title").map(str::to_string);
    match p::str(v, "legend") {
        Some(id) if id.eq_ignore_ascii_case("none") => spec.legend = None,
        Some(id) => spec.legend = Some(LegendPos::from_id(id).ok_or_else(|| CmdError::Params("`legend`: right|left|top|bottom|none".into()))?),
        None => {}
    }
    spec.data_labels = p::bool(v, "dataLabels").unwrap_or(false);
    // Fitted to the text width, as Word sizes a new chart.
    let max_w = s.doc.sections().first().map(|(_, sp)| sp.text_width()).unwrap_or(468.0).max(36.0);
    let w = p::f32(v, "width").unwrap_or(DEFAULT_W).clamp(36.0, 2000.0).min(max_w);
    let h = p::f32(v, "height").unwrap_or(DEFAULT_H).clamp(36.0, 2000.0);
    let graphic = chart_graphic(spec, &s.doc.settings.theme_colors, w, h);
    let out = json!({"chart": graphic.chart.as_deref(), "width": w, "height": h});
    let props = s.typing_props();
    let at = delete_selection(s)?;
    let obj = InlineObject::Graphic { w, h, alt: String::new(), float: Float::default(), graphic: Arc::new(graphic) };
    let end = s.doc.insert_object(&at, obj, &props)?;
    s.sel = Selection { anchor: at, focus: end };
    Ok(out)
}

/// Change the selected chart's model with `f`, then draw it again at its size.
fn edit(s: &mut Session, f: impl Fn(&mut ChartSpec) -> Result<(), CmdError>) -> CmdResult {
    let (pos, obj) = selected(s).ok_or_else(|| CmdError::Disabled("select a chart first".into()))?;
    let InlineObject::Graphic { w, h, graphic, .. } = obj else { return Err(CmdError::Disabled("select a chart first".into())) };
    let mut spec = graphic.chart.as_deref().cloned().ok_or_else(|| CmdError::Disabled("this chart can't be edited".into()))?;
    f(&mut spec)?;
    let next = Arc::new(chart_graphic(spec, &s.doc.settings.theme_colors, w, h));
    let out = json!({"chart": next.chart.as_deref()});
    let para = s.doc.para_mut(pos.story, &pos.path)?;
    if let Some(InlineObject::Graphic { graphic, .. }) = para.object_at_mut(pos.off) {
        *graphic = next;
    }
    para.touch();
    Ok(out)
}

/// Draw the chart of `o` again at its current size (after a resize, or when it opens), if it
/// has a model. It keeps the chart as read (its `source`): the chart itself is unchanged, and
/// saving writes that back with the look WordCraft doesn't model.
pub fn redraw(o: &mut InlineObject, theme: &[Rgb]) {
    if let InlineObject::Graphic { w, h, graphic, .. } = o
        && let Some(spec) = graphic.chart.as_deref()
    {
        let source = graphic.source.clone();
        *graphic = Arc::new(Graphic { source, ..chart_graphic(spec.clone(), theme, *w, *h) });
    }
}

/// Category labels from JSON: strings, or numbers written as text.
fn categories(v: &Value) -> Result<Vec<String>, CmdError> {
    let a = v.as_array().ok_or_else(|| CmdError::Params("`categories`: an array of strings".into()))?;
    Ok(a.iter().take(MAX_POINTS).map(cell_text).collect())
}

fn cell_text(v: &Value) -> String {
    match v {
        Value::String(t) => wordcraft_doc::chart::clean_text(t),
        Value::Null => String::new(),
        other => wordcraft_doc::chart::clean_text(&other.to_string()),
    }
}

/// Series from JSON: `[{"name", "values": [number|null|numeric string]}]`.
fn series_list(v: &Value) -> Result<Vec<ChartSeries>, CmdError> {
    let a = v.as_array().ok_or_else(|| CmdError::Params(format!("`series`: {DATA}")))?;
    a.iter()
        .take(MAX_SERIES)
        .map(|s| {
            let name = s.get("name").map(cell_text).unwrap_or_default();
            let values = match s.get("values") {
                Some(Value::Array(vals)) => vals.iter().take(MAX_POINTS).map(number).collect(),
                None | Some(Value::Null) => Vec::new(),
                Some(_) => return Err(CmdError::Params("`values`: an array of numbers (null for none)".into())),
            };
            Ok(ChartSeries { name, values, trendline: None })
        })
        .collect()
}

/// A value: a number, or text that reads as one; anything else (or not finite) is no value.
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(t) => t.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|x| x.is_finite())
}
