//! Surface charts from Word (ECMA-376 Part 1 §21.2.2.203 surface3DChart, §21.2.2.204 surfaceChart,
//! §21.2.2.231 wireframe, §21.2.2.14 bandFmts): a 2-D surface chart is a contour seen from above, its
//! cells coloured by value band (one band per major unit of the value axis, band k in accent k unless
//! a `c:bandFmt` gives it a colour), with one legend entry per band.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);
const W: f32 = 400.0;
const H: f32 = 300.0;

/// Three series (rows) of three categories; values 0..29, so with the axis 0-30 by 10 every one of
/// the three bands holds data.
const GRID: [[f64; 3]; 3] = [[0.0, 5.0, 12.0], [8.0, 15.0, 22.0], [14.0, 25.0, 29.0]];

fn accent(k: usize) -> Rgb {
    THEME_COLORS[4 + k]
}

fn ser(k: usize, vals: &[f64]) -> String {
    let pts: String = vals.iter().enumerate().map(|(i, v)| format!(r#"<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(
        r#"<c:ser><c:idx val="{k}"/><c:order val="{k}"/><c:tx><c:strRef><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Row {k}</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strRef><c:strCache><c:ptCount val="3"/><c:pt idx="0"><c:v>A</c:v></c:pt><c:pt idx="1"><c:v>B</c:v></c:pt><c:pt idx="2"><c:v>C</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="{}"/>{pts}</c:numCache></c:numRef></c:val></c:ser>"#,
        vals.len()
    )
}

const AXES: &str = r#"<c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="30"/><c:min val="0"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="1"/><c:majorUnit val="10"/></c:valAx><c:serAx><c:axId val="3"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:serAx>"#;

/// A chart of `kind` (`c:surfaceChart` / `c:surface3DChart`) over [`GRID`]; `head` goes before the
/// series (c:wireframe), `tail` after them (c:bandFmts).
fn surface(kind: &str, head: &str, tail: &str) -> Vec<GraphicItem> {
    let sers: String = GRID.iter().enumerate().map(|(k, r)| ser(k, r)).collect();
    let view = if kind == "c:surface3DChart" { r#"<c:view3D><c:rotX val="15"/><c:rotY val="20"/><c:rAngAx val="0"/></c:view3D>"# } else { "" };
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart>{view}<c:plotArea><{kind}>{head}{sers}{tail}<c:axId val="1"/><c:axId val="2"/><c:axId val="3"/></{kind}>{AXES}</c:plotArea><c:legend><c:legendPos val="r"/></c:legend></c:chart></c:chartSpace>"#
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, W, H)
}

fn texts(items: &[GraphicItem]) -> Vec<String> {
    items.iter().filter_map(|it| if let GraphicItem::Text { text, .. } = it { Some(text.clone()) } else { None }).collect()
}

/// Fill colours of filled paths (the contour's cells and legend keys).
fn path_fills(items: &[GraphicItem]) -> Vec<Rgb> {
    items.iter().filter_map(|it| if let GraphicItem::Path { fill: Some(c), .. } = it { Some(*c) } else { None }).collect()
}

/// Stroke colours of unfilled paths (wireframe lines).
fn path_lines(items: &[GraphicItem]) -> Vec<Rgb> {
    items.iter().filter_map(|it| if let GraphicItem::Path { fill: None, stroke: Some(c), .. } = it { Some(*c) } else { None }).collect()
}

fn no_placeholder(items: &[GraphicItem]) {
    let t = texts(items);
    assert!(!t.iter().any(|s| s.starts_with("Surface chart") || s.contains("not supported")), "drawn, not the placeholder: {t:?}");
}

#[test]
fn a_contour_chart_is_drawn_in_one_accent_per_band() {
    let items = surface("c:surfaceChart", "", "");
    no_placeholder(&items);
    let fills = path_fills(&items);
    for k in 0..3 {
        assert!(fills.contains(&accent(k)), "band {k} is filled in accent {k}: {fills:?}");
    }
    assert!(!fills.contains(&accent(3)), "only three bands hold data: {fills:?}");
}

#[test]
fn the_legend_lists_the_bands_not_the_series() {
    let t = texts(&surface("c:surfaceChart", "", ""));
    for band in ["0-10", "10-20", "20-30"] {
        assert!(t.iter().any(|s| s == band), "legend entry {band}: {t:?}");
    }
}

#[test]
fn a_wireframe_contour_draws_band_lines_without_fill() {
    for head in [r#"<c:wireframe val="1"/>"#, "<c:wireframe/>"] {
        let items = surface("c:surfaceChart", head, "");
        no_placeholder(&items);
        let lines = path_lines(&items);
        for k in 0..3 {
            assert!(lines.contains(&accent(k)), "{head}: band {k} drawn as a line in accent {k}: {lines:?}");
        }
        // Legend keys may be filled; the plot must not be: no more filled accent paths than bands.
        let filled = path_fills(&items).into_iter().filter(|c| (0..6).any(|k| *c == accent(k))).count();
        assert!(filled <= 3, "{head}: a wireframe fills no contour cells ({filled} filled accent paths)");
    }
}

#[test]
fn wireframe_val_0_is_a_filled_contour() {
    let fills = path_fills(&surface("c:surfaceChart", r#"<c:wireframe val="0"/>"#, ""));
    assert!((0..3).all(|k| fills.contains(&accent(k))), "{fills:?}");
}

#[test]
fn a_band_format_colours_its_band() {
    let bands =
        r#"<c:bandFmts><c:bandFmt><c:idx val="1"/><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></c:spPr></c:bandFmt></c:bandFmts>"#;
    let fills = path_fills(&surface("c:surfaceChart", "", bands));
    assert!(fills.contains(&RED), "band 1 is red: {fills:?}");
    assert!(!fills.contains(&accent(1)), "band 1's accent is replaced: {fills:?}");
    assert!(fills.contains(&accent(0)) && fills.contains(&accent(2)), "bands 0 and 2 keep their accents: {fills:?}");
}

#[test]
fn a_3d_surface_is_drawn_inside_the_chart() {
    let items = surface("c:surface3DChart", "", "");
    no_placeholder(&items);
    let fills = path_fills(&items);
    assert!(fills.len() >= 4, "the surface's facets are filled: {fills:?}");
    for it in &items {
        if let GraphicItem::Path { segs, .. } = it {
            for s in segs {
                if let PathSeg::Move(x, y) | PathSeg::Line(x, y) = s {
                    assert!((-0.5..=W + 0.5).contains(x) && (-0.5..=H + 0.5).contains(y), "({x}, {y}) inside the {W}x{H} chart");
                }
            }
        }
    }
}

#[test]
fn a_bubble_chart_is_drawn_not_a_placeholder() {
    // Bubble charts are drawn since storytold/wordcraft#5948 (see bubble_tests.rs).
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:plotArea><c:bubbleChart>{}</c:bubbleChart></c:plotArea></c:chart></c:chartSpace>"#,
        ser(0, &[1.0, 2.0, 3.0])
    );
    let t = texts(&chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, W, H));
    assert!(!t.iter().any(|s| s.contains("not supported")), "{t:?}");
}
