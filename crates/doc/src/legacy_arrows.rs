//! Outlines of legacy OfficeArt / VML arrow shapes that have no matching WordCraft shape kind,
//! drawn at Word's default geometry as freeform paths.
//!
//! Legacy shapes are defined in a 21600 x 21600 space stretched over the shape's box, so every
//! point here is a fraction of the box (x from the left, y from the top) whatever its aspect
//! ratio. Only the default adjust values are drawn. Word also shades the back of the curved right
//! arrow's band a little darker and draws a seam line across it; a freeform has one fill for all
//! its paths, so that shading is left out.

use crate::freeform::{FreePath, MAX_POINTS};

/// Largest box side kept, points (hostile sizes).
const MAX_SIDE: f32 = 1.0e6;
/// Straight segments each Bézier curve is flattened into.
const CURVE_STEPS: usize = 24;

/// One piece of an outline, in box fractions.
enum Seg {
    Line([f32; 2]),
    /// Two control points, then the end point.
    Cubic([f32; 2], [f32; 2], [f32; 2]),
}

/// The right-arrow callout (type 78): body right edge 14400, head top 5400, head base 18000,
/// shaft top 8100 of 21600; the head bottom and shaft bottom mirror them about the middle.
const CALLOUT: [[f32; 2]; 11] = [
    [0.0, 0.0],
    [0.0, 1.0],
    [2.0 / 3.0, 1.0],
    [2.0 / 3.0, 0.625],
    [5.0 / 6.0, 0.625],
    [5.0 / 6.0, 0.75],
    [1.0, 0.5],
    [5.0 / 6.0, 0.25],
    [5.0 / 6.0, 0.375],
    [2.0 / 3.0, 0.375],
    [2.0 / 3.0, 0.0],
];

/// The curved right arrow (type 102): a band from the top right round the left side, ending in
/// an arrowhead pointing right near the bottom. Starts at (1, 0).
const CURVED_START: [f32; 2] = [1.0, 0.0];
const CURVED: [Seg; 9] = [
    Seg::Cubic([0.4477, 0.0], [0.0, 0.1567], [0.0, 0.35]),
    Seg::Line([0.0, 0.55]),
    Seg::Cubic([0.0, 0.6983], [0.2671, 0.8306], [2.0 / 3.0, 0.88]),
    Seg::Line([2.0 / 3.0, 0.98]),
    Seg::Line([1.0, 0.8]),
    Seg::Line([2.0 / 3.0, 0.58]),
    Seg::Line([2.0 / 3.0, 0.68]),
    Seg::Cubic([0.3653, 0.6427], [0.133, 0.5571], [0.0417, 0.45]),
    Seg::Cubic([0.168, 0.3017], [0.5577, 0.2], [1.0, 0.2]),
];

/// The closed outline, in points within a `w` x `h` box, of the legacy shape type `spt`
/// (78 right-arrow callout, 102 curved right arrow) at its default geometry; `None` for other
/// types.
pub fn legacy_arrow_path(spt: u32, w: f32, h: f32) -> Option<FreePath> {
    let fracs: Vec<[f32; 2]> = match spt {
        78 => CALLOUT.to_vec(),
        102 => flatten(CURVED_START, &CURVED),
        _ => return None,
    };
    let side = |v: f32| if v.is_finite() { v.clamp(0.0, MAX_SIDE) } else { 0.0 };
    let (bw, bh) = (side(w), side(h));
    let pts = fracs.into_iter().take(MAX_POINTS).map(|[x, y]| [x * bw, y * bh]).collect();
    Some(FreePath { pts, closed: true })
}

/// The points of an outline starting at `start`, each curve flattened into straight segments.
fn flatten(start: [f32; 2], segs: &[Seg]) -> Vec<[f32; 2]> {
    let mut pts = vec![start];
    let mut cur = start;
    for seg in segs {
        match *seg {
            Seg::Line(p) => {
                pts.push(p);
                cur = p;
            }
            Seg::Cubic(c1, c2, end) => {
                for i in 1..=CURVE_STEPS {
                    let t = i as f32 / CURVE_STEPS as f32;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    pts.push([a * cur[0] + b * c1[0] + c * c2[0] + d * end[0], a * cur[1] + b * c1[1] + c * c2[1] + d * end[1]]);
                }
                cur = end;
            }
        }
    }
    pts
}
