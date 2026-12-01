//! The outlines of the polygonal preset shapes (hexagon, octagon, pentagon, parallelogram,
//! trapezoid, plus, chevron, decagon, flowchart preparation), from the DrawingML preset shape definitions (ECMA-376
//! Part 1 §20.1.10.56, `presetShapeDefinitions.xml`) with their default adjust values. The
//! raster renderer, the PDF writer and text wrapping all draw these from here.

use crate::graphic::PathSeg;
use crate::para::ShapeKind;

/// The shape kind drawn for DrawingML preset geometry `prst` (ECMA-376 Part 1 §20.1.10.56).
/// Presets WordCraft has no shape for are drawn as the nearest one it has: callouts as the box,
/// round or cloud they point from, flowchart boxes as rectangles.
pub fn preset_kind(prst: &str) -> ShapeKind {
    match prst {
        "roundRect"
        | "round1Rect"
        | "round2SameRect"
        | "round2DiagRect"
        | "snipRoundRect"
        | "wedgeRoundRectCallout"
        | "flowChartAlternateProcess"
        | "flowChartTerminator"
        | "plaque" => ShapeKind::RoundedRectangle,
        "ellipse" | "wedgeEllipseCallout" | "cloudCallout" | "cloud" | "flowChartConnector" | "donut" | "flowChartOnlineStorage" => {
            ShapeKind::Ellipse
        }
        "flowChartOr" => ShapeKind::FlowchartOr,
        "triangle" | "flowChartExtract" | "flowChartMerge" => ShapeKind::Triangle,
        "rtTriangle" => ShapeKind::RightTriangle,
        "diamond" | "flowChartDecision" => ShapeKind::Diamond,
        "line" | "lineInv" => ShapeKind::Line,
        "straightConnector1" => ShapeKind::StraightConnector,
        "bentConnector2" | "bentConnector3" | "bentConnector4" | "bentConnector5" => ShapeKind::ElbowConnector,
        "curvedConnector2" | "curvedConnector3" | "curvedConnector4" | "curvedConnector5" => ShapeKind::CurvedConnector,
        "rightArrow" | "notchedRightArrow" | "stripedRightArrow" => ShapeKind::Arrow,
        "leftArrow" => ShapeKind::ArrowLeft,
        "upArrow" => ShapeKind::ArrowUp,
        "downArrow" => ShapeKind::ArrowDown,
        "leftRightArrow" => ShapeKind::ArrowLeftRight,
        "upDownArrow" => ShapeKind::ArrowUpDown,
        "heart" => ShapeKind::Heart,
        "hexagon" => ShapeKind::Hexagon,
        "octagon" => ShapeKind::Octagon,
        "pentagon" => ShapeKind::Pentagon,
        "parallelogram" => ShapeKind::Parallelogram,
        "trapezoid" => ShapeKind::Trapezoid,
        "plus" => ShapeKind::Plus,
        "chevron" => ShapeKind::Chevron,
        "decagon" => ShapeKind::Decagon,
        "flowChartPreparation" => ShapeKind::FlowchartPreparation,
        "can" => ShapeKind::Can,
        "cube" => ShapeKind::Cube,
        "flowChartMagneticDisk" => ShapeKind::FlowchartMagneticDisk,
        // Each star preset keeps its own point count (`star4` … `star32`).
        prst => ShapeKind::from_star_preset(prst).unwrap_or(ShapeKind::Rectangle),
    }
}

/// The shape kind drawn for a legacy VML preset shape type `spt` (`o:spt`, the MSOSPT numbers of
/// [MS-ODRAW] §2.4.24): that of the DrawingML preset of the same shape, through [`preset_kind`],
/// so a preset WordCraft has no shape for is drawn as the nearest one; None for shapes with no
/// preset geometry (freeforms, WordArt text, picture frames) and numbers MSOSPT doesn't define.
pub fn legacy_preset_kind(spt: u32) -> Option<ShapeKind> {
    let prst = match spt {
        // A text box's shapetype: a text box even without text, as DrawingML's `txBox`.
        202 => return Some(ShapeKind::TextBox),
        // Not primitive (freeform), WordArt text shapes, picture frame, host control.
        0 | 24..=31 | 75 | 136..=175 | 201 => return None,
        // Line and straight connector: corner to corner of the shape's box.
        20 | 32 => "line",
        2 => "roundRect",
        3 => "ellipse",
        4 => "diamond",
        5 => "triangle",
        6 => "rtTriangle",
        7 => "parallelogram",
        // Not 8: the legacy trapezoid is drawn the other way up from DrawingML's.
        9 => "hexagon",
        10 => "octagon",
        11 => "plus",
        12 => "star5",
        13 => "rightArrow",
        16 => "cube",
        21 => "plaque",
        22 => "can",
        23 => "donut",
        33 => "bentConnector2",
        55 => "chevron",
        56 => "pentagon",
        34 => "bentConnector3",
        35 => "bentConnector4",
        36 => "bentConnector5",
        37 => "curvedConnector2",
        38 => "curvedConnector3",
        39 => "curvedConnector4",
        40 => "curvedConnector5",
        58 => "star8",
        59 => "star16",
        60 => "star32",
        62 => "wedgeRoundRectCallout",
        63 => "wedgeEllipseCallout",
        66 => "leftArrow",
        67 => "downArrow",
        68 => "upArrow",
        69 => "leftRightArrow",
        70 => "upDownArrow",
        74 => "heart",
        92 => "star24",
        93 => "stripedRightArrow",
        94 => "notchedRightArrow",
        106 => "cloudCallout",
        110 => "flowChartDecision",
        116 => "flowChartTerminator",
        120 => "flowChartConnector",
        127 => "flowChartExtract",
        128 => "flowChartMerge",
        130 => "flowChartOnlineStorage",
        132 => "flowChartMagneticDisk",
        176 => "flowChartAlternateProcess",
        117 => "flowChartPreparation",
        187 => "star4",
        // Every other preset is drawn as its box, as `preset_kind` does.
        1..=201 => "rect",
        _ => return None,
    };
    Some(preset_kind(prst))
}

/// The outline of a polygonal preset `kind` in a `w` × `h` box: its corners in drawing order, in
/// unit coordinates (0..1 across the box). `None` for the other kinds. Corners that the presets
/// set from the shorter side (a hexagon's, an octagon's…) stay that far in whatever the box's
/// shape; a zero or junk size gives a flat outline, still inside the unit square.
pub fn polygon(kind: ShapeKind, w: f32, h: f32) -> Option<Vec<(f32, f32)>> {
    let pos = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0e6) } else { 0.0 };
    let (w, h) = (pos(w), pos(h));
    let ss = w.min(h);
    // A distance across (`fx`) or down (`fy`) the box as a fraction of it.
    let fx = |d: f32| if w > 0.0 { (d / w).clamp(0.0, 1.0) } else { 0.0 };
    let fy = |d: f32| if h > 0.0 { (d / h).clamp(0.0, 1.0) } else { 0.0 };
    let (sin, cos) = (|deg: f32| deg.to_radians().sin(), |deg: f32| deg.to_radians().cos());
    let pts = match kind {
        // `adj` 25000 (a quarter of the shorter side), `vf` 115470: the slanted sides meet the
        // top and bottom.
        ShapeKind::Hexagon => {
            let x = fx(ss * 0.25).min(0.5);
            let dy = 0.5 * 1.154_70 * sin(60.0);
            vec![(0.0, 0.5), (x, 0.5 - dy), (1.0 - x, 0.5 - dy), (1.0, 0.5), (1.0 - x, 0.5 + dy), (x, 0.5 + dy)]
        }
        // `adj` 29289: the corners cut 29.289% of the shorter side, which makes a square's regular.
        ShapeKind::Octagon => {
            let (x, y) = (fx(ss * 0.292_89).min(0.5), fy(ss * 0.292_89).min(0.5));
            vec![(0.0, y), (x, 0.0), (1.0 - x, 0.0), (1.0, y), (1.0, 1.0 - y), (1.0 - x, 1.0), (x, 1.0), (0.0, 1.0 - y)]
        }
        // `hf` 105146, `vf` 110557 stretch a regular pentagon to fill the box.
        ShapeKind::Pentagon => {
            let (swd2, shd2) = (0.5 * 1.051_46, 0.5 * 1.105_57);
            let svc = shd2;
            let (dx1, dx2) = (swd2 * cos(18.0), swd2 * cos(306.0));
            let (y1, y2) = (svc - shd2 * sin(18.0), svc - shd2 * sin(306.0));
            vec![(0.5 - dx1, y1), (0.5, 0.0), (0.5 + dx1, y1), (0.5 + dx2, y2), (0.5 - dx2, y2)]
        }
        // `adj` 25000: the top slides a quarter of the shorter side right.
        ShapeKind::Parallelogram => {
            let x = fx(ss * 0.25);
            vec![(0.0, 1.0), (x, 0.0), (1.0, 0.0), (1.0 - x, 1.0)]
        }
        // `adj` 25000: the top is a quarter of the shorter side in at each end.
        ShapeKind::Trapezoid => {
            let x = fx(ss * 0.25).min(0.5);
            vec![(0.0, 1.0), (x, 0.0), (1.0 - x, 0.0), (1.0, 1.0)]
        }
        // `adj` 25000: the arms are a quarter of the shorter side in from each side.
        ShapeKind::Plus => {
            let (x, y) = (fx(ss * 0.25).min(0.5), fy(ss * 0.25).min(0.5));
            vec![
                (0.0, y),
                (x, y),
                (x, 0.0),
                (1.0 - x, 0.0),
                (1.0 - x, y),
                (1.0, y),
                (1.0, 1.0 - y),
                (1.0 - x, 1.0 - y),
                (1.0 - x, 1.0),
                (x, 1.0),
                (x, 1.0 - y),
                (0.0, 1.0 - y),
            ]
        }
        // `adj` 50000: the point and the notch are half the shorter side deep.
        ShapeKind::Chevron => {
            let x = fx(ss * 0.5);
            vec![(0.0, 0.0), (1.0 - x, 0.0), (1.0, 0.5), (1.0 - x, 1.0), (0.0, 1.0), (x, 0.5)]
        }
        // `vf` 105146 stretches a regular decagon to fill the box's height.
        ShapeKind::Decagon => {
            let shd2 = 0.5 * 1.051_46;
            let (dx1, dx2) = (0.5 * cos(36.0), 0.5 * cos(72.0));
            let (dy1, dy2) = (shd2 * sin(72.0), shd2 * sin(36.0));
            vec![
                (0.0, 0.5),
                (0.5 - dx1, 0.5 - dy2),
                (0.5 - dx2, 0.5 - dy1),
                (0.5 + dx2, 0.5 - dy1),
                (0.5 + dx1, 0.5 - dy2),
                (1.0, 0.5),
                (0.5 + dx1, 0.5 + dy2),
                (0.5 + dx2, 0.5 + dy1),
                (0.5 - dx2, 0.5 + dy1),
                (0.5 - dx1, 0.5 + dy2),
            ]
        }
        // `flowChartPreparation` has no adjust values: the corners are a fifth of the way in along
        // the top and bottom, whatever the box's shape.
        ShapeKind::FlowchartPreparation => vec![(0.0, 0.5), (0.2, 0.0), (0.8, 0.0), (1.0, 0.5), (0.8, 1.0), (0.2, 1.0)],
        _ => return None,
    };
    // The presets' constants put some corners a hair past the box's edge.
    Some(pts.into_iter().map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))).collect())
}

/// How a part of a [`Solid`] shades the shape's solid fill (ECMA-376 Part 1 §20.1.9.15
/// ST_PathFillMode); measured in Word, which draws a `#4080C0` can's top `#8CB3D9`, a cube's top
/// `#6599CC` and its side `#33679A`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// `lighten`: 40% of the way to white.
    Lighten,
    /// `lightenLess`: 20% of the way to white.
    LightenLess,
    /// `darkenLess`: 80% of the colour.
    DarkenLess,
}

impl Shade {
    /// The colour `c` shaded.
    pub fn apply(self, c: crate::Rgb) -> crate::Rgb {
        let ch = |v: u8| -> u8 {
            let v = f32::from(v);
            let out = match self {
                Shade::Lighten => v + (255.0 - v) * 0.4,
                Shade::LightenLess => v + (255.0 - v) * 0.2,
                Shade::DarkenLess => v * 0.8,
            };
            out.round().clamp(0.0, 255.0) as u8
        };
        crate::Rgb(ch(c.0), ch(c.1), ch(c.2))
    }
}

/// The parts of a shape drawn as a solid (a [`ShapeKind::Can`], [`ShapeKind::Cube`] or
/// [`ShapeKind::FlowchartMagneticDisk`]), in points from its box's top-left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    /// The whole shape's silhouette, filled with the shape's fill (and its clip, shadow, picture).
    pub silhouette: Vec<PathSeg>,
    /// Parts drawn over it in the fill shaded (a solid fill only; others draw no faces).
    pub faces: Vec<(Shade, Vec<PathSeg>)>,
    /// What the shape's line draws: the silhouette and the edges inside it.
    pub outline: Vec<PathSeg>,
    /// The outline's corners are round (a can's), not mitred (a cube's).
    pub round_joins: bool,
}

/// How deep a solid preset's ends are (a can's ends' half-height, a cube's top and side), in
/// points, for a `w` × `h` box and `adj` (see [`crate::connector::ShapeExtra::corner`]; `None`
/// is the presets' default 25000). `None` for other kinds.
pub fn solid_depth(kind: ShapeKind, w: f32, h: f32, adj: Option<u32>) -> Option<f32> {
    let pos = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0e6) } else { 0.0 };
    let (w, h) = (pos(w), pos(h));
    let ss = w.min(h);
    let a = adj.map_or(25_000.0, |v| v as f32);
    let d = match kind {
        // `maxAdj = 50000 * h / ss`, `y1 = ss * a / 200000`: at most half the height.
        ShapeKind::Can => {
            let max = if ss > 0.0 { 50_000.0 * h / ss } else { 0.0 };
            ss * a.clamp(0.0, max) / 200_000.0
        }
        ShapeKind::Cube => ss * a.clamp(0.0, 100_000.0) / 100_000.0,
        ShapeKind::FlowchartMagneticDisk => h / 6.0,
        _ => return None,
    };
    Some(d.clamp(0.0, if kind == ShapeKind::Cube { ss } else { h / 2.0 }))
}

/// The parts of a can, cube or magnetic disk `w` × `h` with `adj` (see [`solid_depth`]),
/// following the presets' paths. `None` for other kinds.
pub fn solid(kind: ShapeKind, w: f32, h: f32, adj: Option<u32>) -> Option<Solid> {
    let y1 = solid_depth(kind, w, h, adj)?;
    let pos = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0e6) } else { 0.0 };
    let (w, h) = (pos(w), pos(h));
    if kind == ShapeKind::Cube {
        let (x4, y4) = (w - y1, h - y1);
        let poly = |pts: &[(f32, f32)], close: bool| {
            let mut v: Vec<PathSeg> =
                pts.iter().enumerate().map(|(i, &(x, y))| if i == 0 { PathSeg::Move(x, y) } else { PathSeg::Line(x, y) }).collect();
            if close {
                v.push(PathSeg::Close);
            }
            v
        };
        let silhouette = poly(&[(0.0, y1), (y1, 0.0), (w, 0.0), (w, y4), (x4, h), (0.0, h)], true);
        let side = poly(&[(x4, y1), (w, 0.0), (w, y4), (x4, h)], true);
        let top = poly(&[(0.0, y1), (y1, 0.0), (w, 0.0), (x4, y1)], true);
        let mut outline = silhouette.clone();
        outline.extend(poly(&[(0.0, y1), (x4, y1), (w, 0.0)], false));
        outline.extend(poly(&[(x4, y1), (x4, h)], false));
        return Some(Solid { silhouette, faces: vec![(Shade::DarkenLess, side), (Shade::LightenLess, top)], outline, round_joins: false });
    }
    let y3 = h - y1;
    let (cx, rx) = (w / 2.0, w / 2.0);
    // Half of the ellipse centred (cx, cy) with radii rx × y1, from one end of its across
    // diameter to the other: the lower half when `lower`, from the left when `rightward`.
    let half = |cy: f32, lower: bool, rightward: bool| -> [PathSeg; 2] {
        const K: f32 = 0.552_284_8;
        let (s, d) = (if lower { 1.0 } else { -1.0 }, if rightward { 1.0 } else { -1.0 });
        let ry = y1 * s;
        [
            PathSeg::Cubic(cx - d * rx, cy + ry * K, cx - d * rx * K, cy + ry, cx, cy + ry),
            PathSeg::Cubic(cx + d * rx * K, cy + ry, cx + d * rx, cy + ry * K, cx + d * rx, cy),
        ]
    };
    let mut silhouette = vec![PathSeg::Move(0.0, y1)];
    silhouette.extend(half(y1, false, true));
    silhouette.push(PathSeg::Line(w, y3));
    silhouette.extend(half(y3, true, false));
    silhouette.push(PathSeg::Close);
    let mut top = vec![PathSeg::Move(0.0, y1)];
    top.extend(half(y1, false, true));
    top.extend(half(y1, true, false));
    top.push(PathSeg::Close);
    if kind == ShapeKind::FlowchartMagneticDisk {
        let mut outline = silhouette.clone();
        outline.push(PathSeg::Move(0.0, y1));
        outline.extend(half(y1, true, true));
        return Some(Solid { silhouette, faces: Vec::new(), outline, round_joins: true });
    }
    let mut outline = top.clone();
    outline.push(PathSeg::Move(w, y1));
    outline.push(PathSeg::Line(w, y3));
    outline.extend(half(y3, true, false));
    outline.push(PathSeg::Line(0.0, y1));
    Some(Solid { silhouette, faces: vec![(Shade::Lighten, top)], outline, round_joins: true })
}

/// A solid preset's silhouette (see [`solid`]) as a polygon in unit coordinates (0..1 across the
/// box), its curves flattened: what text wraps around.
pub fn solid_outline(kind: ShapeKind, w: f32, h: f32, adj: Option<u32>) -> Option<Vec<(f32, f32)>> {
    let sd = solid(kind, w, h, adj)?;
    let (fx, fy) = (|x: f32| if w > 0.0 { (x / w).clamp(0.0, 1.0) } else { 0.0 }, |y: f32| if h > 0.0 { (y / h).clamp(0.0, 1.0) } else { 0.0 });
    let mut pts = Vec::new();
    let mut last = (0.0, 0.0);
    for seg in sd.silhouette {
        match seg {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) => {
                pts.push((fx(x), fy(y)));
                last = (x, y);
            }
            PathSeg::Cubic(x1, y1, x2, y2, x, y) => {
                for k in 1..=8 {
                    let t = k as f32 / 8.0;
                    let u = 1.0 - t;
                    let b = |p0: f32, p1: f32, p2: f32, p3: f32| u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3;
                    pts.push((fx(b(last.0, x1, x2, x)), fy(b(last.1, y1, y2, y))));
                }
                last = (x, y);
            }
            PathSeg::Close => {}
        }
    }
    Some(pts)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: [(ShapeKind, usize); 9] = [
        (ShapeKind::Hexagon, 6),
        (ShapeKind::Octagon, 8),
        (ShapeKind::Pentagon, 5),
        (ShapeKind::Parallelogram, 4),
        (ShapeKind::Trapezoid, 4),
        (ShapeKind::Plus, 12),
        (ShapeKind::Chevron, 6),
        (ShapeKind::Decagon, 10),
        (ShapeKind::FlowchartPreparation, 6),
    ];

    #[test]
    fn presets_are_closed_outlines_inside_their_box() {
        for (kind, n) in NEW {
            for (w, h) in [(100.0, 60.0), (60.0, 100.0), (10.0, 10.0)] {
                let pts = polygon(kind, w, h).unwrap_or_else(|| panic!("{kind:?} has an outline"));
                assert_eq!(pts.len(), n, "{kind:?} {w}×{h}");
                assert!(pts.iter().all(|(x, y)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y)), "{kind:?} {w}×{h}: {pts:?}");
                // It reaches all four sides of its box.
                let (min_x, max_x) = pts.iter().fold((1.0f32, 0.0f32), |(a, b), (x, _)| (a.min(*x), b.max(*x)));
                let (min_y, max_y) = pts.iter().fold((1.0f32, 0.0f32), |(a, b), (_, y)| (a.min(*y), b.max(*y)));
                assert!(min_x < 0.001 && max_x > 0.999 && min_y < 0.001 && max_y > 0.999, "{kind:?} {w}×{h}: {pts:?}");
            }
            // Degenerate boxes: still inside the unit square, no panic.
            for (w, h) in [(0.0, 0.0), (0.0, 50.0), (50.0, 0.0), (f32::NAN, 10.0), (f32::INFINITY, -1.0), (-5.0, 5.0)] {
                let pts = polygon(kind, w, h).unwrap_or_default();
                assert!(pts.iter().all(|(x, y)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y)), "{kind:?} {w}×{h}: {pts:?}");
            }
        }
        // Other kinds have their own outlines.
        assert!(polygon(ShapeKind::Rectangle, 10.0, 10.0).is_none());
        assert!(polygon(ShapeKind::Heart, 10.0, 10.0).is_none());
    }

    #[test]
    fn presets_follow_their_default_adjust_values() {
        // A hexagon 100 × 60: its corners are a quarter of the shorter side (15) in from the ends.
        let hex = polygon(ShapeKind::Hexagon, 100.0, 60.0).unwrap();
        assert!((hex[1].0 - 0.15).abs() < 0.001 && hex[1].1.abs() < 0.001, "{hex:?}");
        // An octagon's cut is 29.289% of the shorter side.
        let oct = polygon(ShapeKind::Octagon, 100.0, 100.0).unwrap();
        assert!((oct[1].0 - 0.29289).abs() < 0.001, "{oct:?}");
        // A plus's arms are a quarter of the shorter side in.
        let plus = polygon(ShapeKind::Plus, 100.0, 100.0).unwrap();
        assert!((plus[0].1 - 0.25).abs() < 0.001, "{plus:?}");
        // A regular pentagon's top point is at the middle, its sides' ends 38.2% down.
        let pent = polygon(ShapeKind::Pentagon, 100.0, 100.0).unwrap();
        assert!((pent[1].0 - 0.5).abs() < 0.001 && pent[1].1.abs() < 0.001, "{pent:?}");
        assert!((pent[0].1 - 0.382).abs() < 0.002, "{pent:?}");
        // A chevron's point is half the shorter side deep, at the right middle.
        let chev = polygon(ShapeKind::Chevron, 100.0, 60.0).unwrap();
        assert!((chev[1].0 - 0.7).abs() < 0.001 && (chev[2].0 - 1.0).abs() < 0.001 && (chev[2].1 - 0.5).abs() < 0.001, "{chev:?}");
        // A trapezoid is narrow at the top.
        let trap = polygon(ShapeKind::Trapezoid, 100.0, 60.0).unwrap();
        assert!((trap[1].0 - 0.15).abs() < 0.001 && trap[1].1.abs() < 0.001, "{trap:?}");
    }
}

#[cfg(test)]
mod solid_tests {
    //! #8230: Can, Cube and Magnetic Disk, measured against Word's PDFs of 100 × 150 pt shapes.
    use super::*;
    use crate::Rgb;

    /// The bounds (min x, min y, max x, max y) of a path's points (control points included: the
    /// ellipses' reach their extremes at segment ends).
    fn bounds(segs: &[PathSeg]) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut add = |x: f32, y: f32| b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        for s in segs {
            match *s {
                PathSeg::Move(x, y) | PathSeg::Line(x, y) => add(x, y),
                PathSeg::Cubic(a, c, d, e, x, y) => {
                    add(a, c);
                    add(d, e);
                    add(x, y);
                }
                PathSeg::Close => {}
            }
        }
        b
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn can_cube_and_magnetic_disk_have_their_own_kinds() {
        assert_eq!(preset_kind("can"), ShapeKind::Can);
        assert_eq!(preset_kind("cube"), ShapeKind::Cube);
        assert_eq!(preset_kind("flowChartMagneticDisk"), ShapeKind::FlowchartMagneticDisk);
        assert_eq!(legacy_preset_kind(22), Some(ShapeKind::Can));
        assert_eq!(legacy_preset_kind(16), Some(ShapeKind::Cube));
        assert_eq!(legacy_preset_kind(132), Some(ShapeKind::FlowchartMagneticDisk));
    }

    #[test]
    fn can_ends_are_as_deep_as_word_draws_them() {
        let can = solid(ShapeKind::Can, 100.0, 150.0, None).unwrap();
        // The lighter top is the whole top ellipse: centre 12.5 below the top, radii 50 × 12.5.
        let (shade, top) = &can.faces[0];
        assert_eq!(*shade, Shade::Lighten);
        let t = bounds(top);
        assert!(near(t.0, 0.0) && near(t.2, 100.0) && near(t.1, 0.0) && near(t.3, 25.0), "{t:?}");
        // The silhouette fills the box: the bottom ellipse's centre is 12.5 above the bottom.
        let s = bounds(&can.silhouette);
        assert!(near(s.1, 0.0) && near(s.3, 150.0), "{s:?}");
        assert!(can.silhouette.contains(&PathSeg::Line(100.0, 137.5)), "{:?}", can.silhouette);
        assert!(near(solid_depth(ShapeKind::Can, 100.0, 150.0, Some(50_000)).unwrap(), 25.0));
        // A magnetic disk's ends are a sixth of its height, whatever its adjust value.
        assert!(near(solid_depth(ShapeKind::FlowchartMagneticDisk, 100.0, 150.0, Some(0)).unwrap(), 25.0));
        let disk = solid(ShapeKind::FlowchartMagneticDisk, 100.0, 150.0, None).unwrap();
        assert!(disk.faces.is_empty());
        assert!(disk.outline.len() > disk.silhouette.len(), "the top ellipse's front edge is drawn too");
    }

    #[test]
    fn cube_faces_are_where_word_draws_them() {
        let cube = solid(ShapeKind::Cube, 100.0, 150.0, None).unwrap();
        let face = |sh: Shade| bounds(&cube.faces.iter().find(|(s, _)| *s == sh).unwrap().1);
        // The side: 75..100 across; the top: a 25 pt band.
        let side = face(Shade::DarkenLess);
        assert!(near(side.0, 75.0) && near(side.2, 100.0) && near(side.3, 150.0), "{side:?}");
        let top = face(Shade::LightenLess);
        assert!(near(top.1, 0.0) && near(top.3, 25.0), "{top:?}");
        // The front's inner edges.
        assert!(cube.outline.contains(&PathSeg::Line(75.0, 150.0)) && cube.outline.contains(&PathSeg::Line(75.0, 25.0)));
        // adj 50000: the front is 0..50 across, 50..150 down.
        let deep = solid(ShapeKind::Cube, 100.0, 150.0, Some(50_000)).unwrap();
        let side = bounds(&deep.faces[0].1);
        assert!(near(side.0, 50.0) && near(side.1, 0.0), "{side:?}");
    }

    #[test]
    fn flat_and_junk_solids_stay_finite() {
        for kind in [ShapeKind::Can, ShapeKind::Cube, ShapeKind::FlowchartMagneticDisk] {
            for (w, h, adj) in [(100.0, 150.0, Some(0)), (0.0, 0.0, None), (f32::NAN, 5.0, Some(u32::MAX)), (-3.0, f32::INFINITY, None)] {
                let sd = solid(kind, w, h, adj).unwrap();
                let (a, b, c, d) = bounds(&sd.outline);
                assert!([a, b, c, d].iter().all(|v| v.is_finite()), "{kind:?} {w}×{h}");
                let pts = solid_outline(kind, w, h, adj).unwrap();
                assert!(pts.iter().all(|(x, y)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y)), "{kind:?} {w}×{h}: {pts:?}");
            }
        }
        assert!(solid(ShapeKind::Rectangle, 10.0, 10.0, None).is_none());
    }

    #[test]
    fn shades_match_word() {
        let c = Rgb(64, 128, 192);
        let close = |a: Rgb, b: Rgb| a.0.abs_diff(b.0) <= 2 && a.1.abs_diff(b.1) <= 2 && a.2.abs_diff(b.2) <= 2;
        assert!(close(Shade::Lighten.apply(c), Rgb(140, 179, 217)), "{:?}", Shade::Lighten.apply(c));
        assert!(close(Shade::LightenLess.apply(c), Rgb(101, 153, 204)), "{:?}", Shade::LightenLess.apply(c));
        assert!(close(Shade::DarkenLess.apply(c), Rgb(51, 103, 154)), "{:?}", Shade::DarkenLess.apply(c));
    }
}
