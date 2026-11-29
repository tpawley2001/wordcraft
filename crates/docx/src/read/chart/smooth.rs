//! Smoothed series lines (`c:smooth`, ECMA-376 Part 1 §21.2.2.194) on line and scatter charts: each
//! run of drawn points becomes cubic Béziers through the points, with tangents from the neighbours
//! (a run's end points stand in for their missing neighbours).

use super::canvas::{runs, stroke};
use super::{GraphicItem, PathSeg, Rgb};

/// The curve through one run of points: a Move to the first, then one cubic per segment. Empty when
/// the run is empty or has a non-finite coordinate.
pub(super) fn curve_segs(run: &[(f32, f32)]) -> Vec<PathSeg> {
    let Some(&first) = run.first() else { return Vec::new() };
    if run.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
        return Vec::new();
    }
    let at = |i: usize| run.get(i).copied().unwrap_or(first);
    let last = run.len() - 1;
    let mut segs = vec![PathSeg::Move(first.0, first.1)];
    for i in 0..last {
        let prev = if i == 0 { at(0) } else { at(i - 1) };
        let (p, q) = (at(i), at(i + 1));
        let next = at((i + 2).min(last));
        let c1 = (p.0 + (q.0 - prev.0) / 6.0, p.1 + (q.1 - prev.1) / 6.0);
        let c2 = (q.0 - (next.0 - p.0) / 6.0, q.1 - (next.1 - p.1) / 6.0);
        segs.push(PathSeg::Cubic(c1.0, c1.1, c2.0, c2.1, q.0, q.1));
    }
    segs
}

/// Strokes a series line through `pts` (a `None` breaks the line): straight segments, or curves
/// when the series is smoothed.
pub(super) fn stroke_series(out: &mut Vec<GraphicItem>, pts: impl Iterator<Item = Option<(f32, f32)>>, smooth: bool, color: Rgb, width: f32) {
    if !smooth {
        stroke(out, runs(pts), color, width);
        return;
    }
    let mut segs = Vec::new();
    let mut run = Vec::new();
    for p in pts.chain(std::iter::once(None)) {
        match p {
            Some(p) => run.push(p),
            None => segs.extend(curve_segs(&std::mem::take(&mut run))),
        }
    }
    stroke(out, segs, color, width);
}

/// [`stroke_series`] one segment at a time, each in the colour of the point it ends at
/// (`colour(i)` for the segment into point `i` of `pts`), as Word draws a series that varies
/// colours by point. A `None` breaks the line, unless `span` joins the points either side of it.
pub(super) fn stroke_by_point(
    out: &mut Vec<GraphicItem>,
    pts: &[Option<(f32, f32)>],
    span: bool,
    smooth: bool,
    colour: impl Fn(usize) -> Rgb,
    width: f32,
) {
    let mut run: Vec<(usize, (f32, f32))> = Vec::new();
    let mut flush = |run: &mut Vec<(usize, (f32, f32))>| {
        let at: Vec<(f32, f32)> = run.iter().map(|(_, p)| *p).collect();
        let segs = if smooth { curve_segs(&at) } else { Vec::new() };
        for (k, w) in run.windows(2).enumerate() {
            let (Some((_, a)), Some((i, b))) = (w.first(), w.get(1)) else { continue };
            // The curve's piece into point `k + 1`, else a straight segment.
            let piece = match segs.get(k + 1) {
                Some(cubic @ PathSeg::Cubic(..)) => *cubic,
                _ => PathSeg::Line(b.0, b.1),
            };
            stroke(out, vec![PathSeg::Move(a.0, a.1), piece], colour(*i), width);
        }
        run.clear();
    };
    for (i, p) in pts.iter().enumerate() {
        match p {
            Some(p) => run.push((i, *p)),
            None if span => {}
            None => flush(&mut run),
        }
    }
    flush(&mut run);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_points_make_a_straight_cubic_and_one_point_only_a_move() {
        let segs = curve_segs(&[(0.0, 0.0), (6.0, 12.0)]);
        assert!(matches!(segs.as_slice(), [PathSeg::Move(..), PathSeg::Cubic(1.0, 2.0, 5.0, 10.0, 6.0, 12.0)]), "{segs:?}");
        assert!(matches!(curve_segs(&[(3.0, 4.0)]).as_slice(), [PathSeg::Move(3.0, 4.0)]));
    }

    #[test]
    fn non_finite_points_draw_nothing() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(curve_segs(&[(0.0, 0.0), (bad, 1.0), (2.0, 2.0)]).is_empty());
            let mut out = Vec::new();
            stroke_series(
                &mut out,
                [Some((0.0, 0.0)), Some((1.0, bad)), None, Some((1.0, 1.0)), Some((2.0, 0.0))].into_iter(),
                true,
                Rgb(0, 0, 0),
                1.0,
            );
            let Some(GraphicItem::Path { segs, .. }) = out.first() else { panic!("the finite run is drawn: {out:?}") };
            assert_eq!(segs.len(), 2, "{segs:?}");
        }
    }
}
