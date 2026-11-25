//! Exploded slices in 3-D pie charts (`c:pie3DChart` with `c:explosion`, ECMA-376 Part 1
//! §21.2.2.61): a slice moves out along its bisector by the given percent of the radius, and the pie
//! shrinks so the farthest slice still fits.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const W: f32 = 400.0;
const H: f32 = 300.0;

/// A 3-D pie of four equal slices (slice 0 from 12 to 3 o'clock, slice 1 from 3 to 6, ...);
/// `ser` goes in the series after c:order (c:explosion, c:dPt).
fn pie3d(ser: &str) -> Vec<GraphicItem> {
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:view3D><c:rotX val="30"/><c:rotY val="0"/><c:rAngAx val="0"/></c:view3D><c:plotArea><c:pie3DChart><c:varyColors val="1"/><c:ser><c:idx val="0"/><c:order val="0"/>{ser}<c:cat><c:strRef><c:strCache><c:ptCount val="4"/><c:pt idx="0"><c:v>A</c:v></c:pt><c:pt idx="1"><c:v>B</c:v></c:pt><c:pt idx="2"><c:v>C</c:v></c:pt><c:pt idx="3"><c:v>D</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="4"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>1</c:v></c:pt><c:pt idx="2"><c:v>1</c:v></c:pt><c:pt idx="3"><c:v>1</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:pie3DChart></c:plotArea></c:chart></c:chartSpace>"#
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, W, H)
}

fn vertices(segs: &[PathSeg]) -> Vec<(f64, f64)> {
    segs.iter()
        .filter_map(|s| match s {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) | PathSeg::Cubic(_, _, _, _, x, y) => Some((f64::from(*x), f64::from(*y))),
            PathSeg::Close => None,
        })
        .collect()
}

/// The top face of slice `i`: the filled path in accent i itself (rims and walls are shaded).
fn top(items: &[GraphicItem], i: usize) -> Vec<(f64, f64)> {
    let col = THEME_COLORS[4 + i];
    let faces: Vec<_> = items
        .iter()
        .filter_map(|it| if let GraphicItem::Path { segs, fill: Some(c), .. } = it { (*c == col).then(|| vertices(segs)) } else { None })
        .collect();
    assert_eq!(faces.len(), 1, "one top face in accent {i}");
    faces[0].clone()
}

/// Slice 0 spans 12 to 3 o'clock: its top face's right edge is the centre plus rx.
fn rx(face0: &[(f64, f64)]) -> f64 {
    face0.iter().map(|p| p.0).fold(f64::MIN, f64::max) - face0[0].0
}

#[test]
fn an_unexploded_3d_pie_shares_one_centre() {
    let items = pie3d("");
    let apex = top(&items, 0)[0];
    for i in 1..4 {
        let a = top(&items, i)[0];
        assert!((a.0 - apex.0).abs() < 0.01 && (a.1 - apex.1).abs() < 0.01, "slice {i} apex {a:?} vs {apex:?}");
    }
}

#[test]
fn an_exploded_point_moves_out_along_its_bisector() {
    let plain = pie3d("");
    let items = pie3d(r#"<c:dPt><c:idx val="1"/><c:bubble3D val="0"/><c:explosion val="25"/></c:dPt>"#);
    let (f0, f1) = (top(&items, 0), top(&items, 1));
    let (c, a1) = (f0[0], f1[0]);
    // Slice 1 (3 to 6 o'clock) has its middle at 4:30: right and down.
    assert!(a1.0 > c.0 + 1.0 && a1.1 > c.1 + 0.5, "moved right and down: {a1:?} from {c:?}");
    let r = rx(&f0);
    let want = 0.25 * r * (135f64).to_radians().sin();
    assert!((a1.0 - c.0 - want).abs() < 0.5, "dx {} = 25% of rx {r} * sin 135 = {want}", a1.0 - c.0);
    // The pie shrank by 1/(1 + 0.25).
    let r0 = rx(&top(&plain, 0));
    assert!((r - r0 / 1.25).abs() < 0.5, "rx {r} = {r0} / 1.25");
}

#[test]
fn a_series_explosion_moves_every_slice() {
    let items = pie3d(r#"<c:explosion val="20"/>"#);
    let apexes: Vec<_> = (0..4).map(|i| top(&items, i)[0]).collect();
    for i in 0..4 {
        for j in i + 1..4 {
            let d = ((apexes[i].0 - apexes[j].0).powi(2) + (apexes[i].1 - apexes[j].1).powi(2)).sqrt();
            assert!(d > 1.0, "slices {i} and {j} apart: {apexes:?}");
        }
    }
}

#[test]
fn a_point_explosion_of_0_overrides_the_series_one() {
    let items = pie3d(r#"<c:explosion val="20"/><c:dPt><c:idx val="0"/><c:bubble3D val="0"/><c:explosion val="0"/></c:dPt>"#);
    let a0 = top(&items, 0)[0];
    let a2 = top(&items, 2)[0];
    // Slice 0 stays at the centre; slice 2 (6 to 9 o'clock) moves left and down from it.
    assert!(a2.0 < a0.0 - 1.0 && a2.1 > a0.1 + 0.5, "slice 2 {a2:?} moved from the centre {a0:?}");
}

#[test]
fn an_exploded_3d_pie_stays_inside_the_chart() {
    for ser in [r#"<c:explosion val="40"/>"#, r#"<c:dPt><c:idx val="3"/><c:bubble3D val="0"/><c:explosion val="60"/></c:dPt>"#] {
        for it in pie3d(ser) {
            if let GraphicItem::Path { segs, .. } = it {
                for (x, y) in vertices(&segs) {
                    assert!((-0.5..=f64::from(W) + 0.5).contains(&x) && (-0.5..=f64::from(H) + 0.5).contains(&y), "{ser}: ({x}, {y})");
                }
            }
        }
    }
}
