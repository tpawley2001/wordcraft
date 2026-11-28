//! The size, place and shape of the emphasis marks Word draws (`w:em`, ECMA-376 17.3.2.12), in
//! units of the run's font size (em). Measured 2026-11-28 in Microsoft 365 Word's PDF export of a
//! synthetic document (16 pt text with each mark on Latin and East Asian letters), ink edges at
//! 600 dpi:
//!
//! | mark | ink width | ink height | horizontally (char centre cx) | vertically (baseline b) |
//! |---|---|---|---|---|
//! | dot | 0.120 | 0.120 | centred on cx | centre 1.069 above b |
//! | comma | 0.225 | 0.2325 | cx - 0.0675 .. cx + 0.1575 | 1.143 .. 0.911 above b |
//! | circle | 0.210 | 0.195 (ring 0.041 thick) | centred on cx | centre 1.059 above b |
//! | underDot | 0.1275 | 0.135 | centred on cx | centre 0.309 below b |
//!
//! The comma is the ideographic comma shape: a stroke slanting down to the right, thin at its
//! top-left end and swelling to a rounded end at the bottom right.
use crate::display::{Draw, page_display};
use crate::*;
use wordcraft_doc::graphic::PathSeg;
use wordcraft_doc::para_block;
use wordcraft_doc::props::EmphasisMark;

const SIZE: f32 = 20.0;

/// Ink box of a mark: (left, top, right, bottom), page points.
type Ink = (f32, f32, f32, f32);

/// Samples a path's outline (curves at 64 points each) for its extent and its points.
fn path_points(segs: &[PathSeg]) -> Vec<(f32, f32)> {
    let mut pts = Vec::new();
    let mut cur = (0.0f32, 0.0f32);
    for s in segs {
        match *s {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) => {
                cur = (x, y);
                pts.push(cur);
            }
            PathSeg::Cubic(x1, y1, x2, y2, x, y) => {
                for i in 1..=64 {
                    let t = i as f32 / 64.0;
                    let u = 1.0 - t;
                    let px = u * u * u * cur.0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x;
                    let py = u * u * u * cur.1 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y;
                    pts.push((px, py));
                }
                cur = (x, y);
            }
            PathSeg::Close => {}
        }
    }
    pts
}

/// The baseline of the letter "M" and the ink box of every non-glyph draw (the mark), for one
/// paragraph "M" in Inter at [`SIZE`] with `mark`. Also returns the sampled outline of a path mark
/// and a circle's stroke width.
fn mark_of(mark: EmphasisMark) -> (f32, Ink, Vec<(f32, f32)>, f32) {
    crate::test_fonts();
    let mut d = Document::new();
    let props = CharProps { font: Some("Inter".into()), size: Some(SIZE), emphasis: Some(mark), ..CharProps::default() };
    d.body = vec![para_block(Paragraph::with_text("M", props))];
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let page = l.pages.first().expect("one page");
    let draws = page_display(&d, page, &Default::default());
    let base = draws
        .iter()
        .find_map(|d| match d {
            Draw::Glyphs { glyphs, text, .. } if text.contains('M') => glyphs.first().map(|g| g.2),
            _ => None,
        })
        .expect("M is drawn");
    let mut found = None;
    for d in &draws {
        match d {
            Draw::Shape { rect, stroke, stroke_width, .. } => {
                let half = if stroke.is_some() { stroke_width / 2.0 } else { 0.0 };
                let ink = (rect.x - half, rect.y - half, rect.x + rect.w + half, rect.y + rect.h + half);
                let sw = if stroke.is_some() { *stroke_width } else { 0.0 };
                found = Some((ink, Vec::new(), sw));
            }
            Draw::Path { segs, .. } => {
                let pts = path_points(segs);
                let ink = pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
                found = Some((ink, pts, 0.0));
            }
            _ => {}
        }
    }
    let (ink, pts, sw) = found.expect("the mark is drawn as a shape or a path");
    (base, ink, pts, sw)
}

/// The character centre: where the dot (which Word centres on the letter) is centred.
fn centre_x() -> f32 {
    let (_, ink, _, _) = mark_of(EmphasisMark::Dot);
    (ink.0 + ink.2) / 2.0
}

fn close(what: &str, got: f32, want: f32, tol: f32) {
    assert!((got - want).abs() <= tol, "{what}: got {got:.4} em, want {want:.4} em (± {tol})");
}

#[test]
fn the_dot_is_0_12_em_across_1_069_em_above_the_baseline() {
    let (base, ink, _, _) = mark_of(EmphasisMark::Dot);
    close("dot width", (ink.2 - ink.0) / SIZE, 0.12, 0.008);
    close("dot height", (ink.3 - ink.1) / SIZE, 0.12, 0.008);
    close("dot centre above the baseline", (base - (ink.1 + ink.3) / 2.0) / SIZE, 1.069, 0.02);
}

#[test]
fn the_comma_is_word_sized_and_sits_right_of_the_centre() {
    let cx = centre_x();
    let (base, ink, _, _) = mark_of(EmphasisMark::Comma);
    close("comma width", (ink.2 - ink.0) / SIZE, 0.225, 0.02);
    close("comma height", (ink.3 - ink.1) / SIZE, 0.2325, 0.02);
    close("comma left edge from the centre", (ink.0 - cx) / SIZE, -0.0675, 0.02);
    close("comma right edge from the centre", (ink.2 - cx) / SIZE, 0.1575, 0.02);
    close("comma top above the baseline", (base - ink.1) / SIZE, 1.143, 0.02);
    close("comma bottom above the baseline", (base - ink.3) / SIZE, 0.911, 0.02);
}

#[test]
fn the_comma_slants_down_to_the_right_and_swells_at_the_bottom() {
    let (_, ink, pts, _) = mark_of(EmphasisMark::Comma);
    assert!(!pts.is_empty(), "the comma is drawn as a path");
    let top = pts.iter().copied().fold((0.0, f32::MAX), |a, p| if p.1 < a.1 { p } else { a });
    let bottom = pts.iter().copied().fold((0.0, f32::MIN), |a, p| if p.1 > a.1 { p } else { a });
    assert!((bottom.0 - top.0) / SIZE >= 0.08, "the lowest point {bottom:?} lies right of the highest {top:?}");
    // Wider in its lower half than in its upper half.
    let mid = (ink.1 + ink.3) / 2.0;
    let span = |upper: bool| {
        let xs: Vec<f32> = pts.iter().filter(|p| (p.1 < mid) == upper).map(|p| p.0).collect();
        xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min)
    };
    assert!(span(false) > span(true), "lower half {} wide, upper half {}", span(false), span(true));
}

#[test]
fn the_circle_is_a_ring_0_21_by_0_195_em() {
    let cx = centre_x();
    let (base, ink, _, sw) = mark_of(EmphasisMark::Circle);
    close("circle width", (ink.2 - ink.0) / SIZE, 0.21, 0.012);
    close("circle height", (ink.3 - ink.1) / SIZE, 0.195, 0.012);
    close("ring thickness", sw / SIZE, 0.041, 0.006);
    close("circle centre from the char centre", ((ink.0 + ink.2) / 2.0 - cx) / SIZE, 0.0, 0.01);
    close("circle centre above the baseline", (base - (ink.1 + ink.3) / 2.0) / SIZE, 1.059, 0.02);
}

#[test]
fn the_dot_below_is_0_13_em_across_0_309_em_below_the_baseline() {
    let cx = centre_x();
    let (base, ink, _, _) = mark_of(EmphasisMark::UnderDot);
    close("dot-below width", (ink.2 - ink.0) / SIZE, 0.1275, 0.01);
    close("dot-below height", (ink.3 - ink.1) / SIZE, 0.135, 0.01);
    close("dot-below centre from the char centre", ((ink.0 + ink.2) / 2.0 - cx) / SIZE, 0.0, 0.01);
    close("dot-below centre under the baseline", ((ink.1 + ink.3) / 2.0 - base) / SIZE, 0.309, 0.02);
}
