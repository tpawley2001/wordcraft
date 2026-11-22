//! Exploded pie slices (`c:explosion`, ECMA-376 Part 1 §21.2.2.61) and drop lines (`c:dropLines`,
//! §21.2.2.53) on charts from Word.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);
const BLUE: Rgb = Rgb(0, 0, 0xFF);

fn items(plot: &str) -> Vec<GraphicItem> {
    let x = format!(r#"<c:chartSpace {NS}><c:chart><c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#);
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

fn num_cache(vals: &[f64]) -> String {
    let pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(r#"<c:numRef><c:numCache><c:ptCount val="{}"/>{pts}</c:numCache></c:numRef>"#, vals.len())
}

/// A pie of four equal slices; `ser` goes in the series after c:order (c:explosion, c:dPt).
fn pie(ser: &str) -> Vec<GraphicItem> {
    items(&format!(
        r#"<c:pieChart><c:varyColors val="1"/><c:ser><c:idx val="0"/><c:order val="0"/>{ser}<c:cat><c:strRef><c:strCache><c:ptCount val="4"/><c:pt idx="0"><c:v>A</c:v></c:pt><c:pt idx="1"><c:v>B</c:v></c:pt><c:pt idx="2"><c:v>C</c:v></c:pt><c:pt idx="3"><c:v>D</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val>{}</c:val></c:ser></c:pieChart>"#,
        num_cache(&[1.0; 4])
    ))
}

/// The filled paths' vertices (one Vec per slice, in drawing order).
fn slices(items: &[GraphicItem]) -> Vec<Vec<(f64, f64)>> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, fill: Some(_), .. } => Some(
                segs.iter()
                    .filter_map(|s| match s {
                        PathSeg::Move(x, y) | PathSeg::Line(x, y) | PathSeg::Cubic(_, _, _, _, x, y) => Some((f64::from(*x), f64::from(*y))),
                        PathSeg::Close => None,
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .filter(|v: &Vec<(f64, f64)>| v.len() >= 3)
        .collect()
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Each slice's apex (its first vertex) and radius (the farthest vertex from the apex).
fn apex_radius(s: &[(f64, f64)]) -> ((f64, f64), f64) {
    let apex = s[0];
    (apex, s.iter().map(|p| dist(*p, apex)).fold(0.0, f64::max))
}

#[test]
fn an_unexploded_pie_shares_one_centre() {
    let sl = slices(&pie(""));
    assert_eq!(sl.len(), 4, "{sl:?}");
    let c = sl[0][0];
    assert!(sl.iter().all(|s| dist(s[0], c) < 0.01), "{sl:?}");
}

#[test]
fn one_exploded_point_moves_out_by_its_percent_of_the_shrunk_radius() {
    let plain = slices(&pie(""));
    let (centre0, r0) = apex_radius(&plain[0]);
    let sl = slices(&pie(r#"<c:dPt><c:idx val="1"/><c:bubble3D val="0"/><c:explosion val="50"/></c:dPt>"#));
    assert_eq!(sl.len(), 4, "{sl:?}");
    let (c0, r) = apex_radius(&sl[0]);
    assert!((r - r0 / 1.5).abs() < 0.5, "the pie shrinks to r / (1 + 0.5): {r:.2} vs {:.2}", r0 / 1.5);
    assert!(dist(c0, centre0) < 0.5, "unexploded slices stay at the plot's centre");
    for k in [2, 3] {
        assert!(dist(sl[k][0], c0) < 0.01, "slice {k} is not exploded");
    }
    let (a1, r1) = apex_radius(&sl[1]);
    assert!((r1 - r).abs() < 0.5, "an exploded slice keeps the radius");
    assert!((dist(a1, c0) - 0.5 * r).abs() < 0.5, "moved 50% of r out: {:.2} vs {:.2}", dist(a1, c0), 0.5 * r);
    // Outward: the exploded apex lies on the slice's own bisector, away from the others.
    let mid = sl[1][sl[1].len() / 2];
    let (ux, uy) = ((mid.0 - a1.0) / r, (mid.1 - a1.1) / r);
    let (vx, vy) = ((a1.0 - c0.0) / dist(a1, c0), (a1.1 - c0.1) / dist(a1, c0));
    assert!(ux * vx + uy * vy > 0.9, "moved along the bisector: u ({ux:.2}, {uy:.2}) v ({vx:.2}, {vy:.2})");
}

#[test]
fn a_series_explosion_moves_every_slice() {
    let plain = slices(&pie(""));
    let (centre, r0) = apex_radius(&plain[0]);
    let sl = slices(&pie(r#"<c:explosion val="20"/>"#));
    assert_eq!(sl.len(), 4);
    for (k, s) in sl.iter().enumerate() {
        let (a, r) = apex_radius(s);
        assert!((r - r0 / 1.2).abs() < 0.5, "slice {k}: r {r:.2}");
        assert!((dist(a, centre) - 0.2 * r).abs() < 0.5, "slice {k}: out by {:.2}", dist(a, centre));
    }
}

#[test]
fn a_point_explosion_overrides_the_series_one() {
    let sl = slices(&pie(r#"<c:explosion val="20"/><c:dPt><c:idx val="0"/><c:explosion val="0"/></c:dPt>"#));
    let (_, r0) = apex_radius(&slices(&pie(""))[0]);
    let r = r0 / 1.2;
    let (a1, _) = apex_radius(&sl[1]);
    let (a0, _) = apex_radius(&sl[0]);
    // Slice 0 sits at the centre; slice 1 is 0.2 r out from it.
    assert!((dist(a1, a0) - 0.2 * r).abs() < 0.5, "{:.2}", dist(a1, a0));
}

/// A line chart of `ys` (red line), value axis fixed 0..10, with `drop` after the series.
fn line(ys: &[f64], drop: &str) -> Vec<GraphicItem> {
    let n = ys.len();
    let cats: String = (0..n).map(|k| format!(r#"<c:pt idx="{k}"><c:v>c{k}</c:v></c:pt>"#)).collect();
    items(&format!(
        r#"<c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="0"/><c:order val="0"/><c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></c:spPr><c:marker><c:symbol val="none"/></c:marker><c:cat><c:strRef><c:strCache><c:ptCount val="{n}"/>{cats}</c:strCache></c:strRef></c:cat><c:val>{}</c:val></c:ser>{drop}<c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="10"/><c:min val="0"/></c:scaling><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
        num_cache(ys)
    ))
}

fn stroked(items: &[GraphicItem], color: Rgb) -> Vec<Vec<(f64, f64)>> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, stroke: Some(c), .. } if *c == color => Some(
                segs.iter()
                    .filter_map(|s| match s {
                        PathSeg::Move(x, y) | PathSeg::Line(x, y) => Some((f64::from(*x), f64::from(*y))),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

const DROP: &str = r#"<c:dropLines><c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:ln></c:spPr></c:dropLines>"#;

#[test]
fn no_drop_lines_without_the_element() {
    assert!(stroked(&line(&[2.0, 4.0, 5.0, 8.0], ""), BLUE).is_empty());
}

#[test]
fn drop_lines_run_from_each_point_down_to_the_category_axis() {
    let ys = [2.0, 4.0, 5.0, 8.0];
    let it = line(&ys, DROP);
    let red: Vec<(f64, f64)> = stroked(&it, RED).concat();
    assert!(red.len() >= 4);
    let ay = (red[3].1 - red[0].1) / (ys[3] - ys[0]);
    let zero = red[0].1 - ys[0] * ay;
    let blue: Vec<(f64, f64)> = stroked(&it, BLUE).concat();
    for (k, p) in red.iter().take(4).enumerate() {
        let at: Vec<_> = blue.iter().filter(|b| (b.0 - p.0).abs() < 0.5).collect();
        assert!(at.len() >= 2, "category {k}: a vertical drop line at x {:.1}: {blue:?}", p.0);
        let top = at.iter().map(|b| b.1).fold(f64::INFINITY, f64::min);
        let bottom = at.iter().map(|b| b.1).fold(f64::NEG_INFINITY, f64::max);
        assert!((top - p.1).abs() < 0.5 && (bottom - zero).abs() < 0.5, "category {k}: {top:.1}..{bottom:.1}, want {:.1}..{zero:.1}", p.1);
    }
}

#[test]
fn drop_lines_on_an_area_chart() {
    let n = 3;
    let cats: String = (0..n).map(|k| format!(r#"<c:pt idx="{k}"><c:v>c{k}</c:v></c:pt>"#)).collect();
    let it = items(&format!(
        r#"<c:areaChart><c:grouping val="standard"/><c:ser><c:idx val="0"/><c:order val="0"/><c:cat><c:strRef><c:strCache><c:ptCount val="{n}"/>{cats}</c:strCache></c:strRef></c:cat><c:val>{}</c:val></c:ser>{DROP}<c:axId val="1"/><c:axId val="2"/></c:areaChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
        num_cache(&[3.0, 6.0, 4.0])
    ));
    assert!(!stroked(&it, BLUE).is_empty(), "area charts draw drop lines too");
}
