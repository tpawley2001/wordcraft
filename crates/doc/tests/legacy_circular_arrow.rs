//! The legacy circular arrow (OfficeArt types 99 and 100) at its default geometry, as Word draws
//! it (measured from Word's PDF of an RTF shape 144 x 144 pt).

use wordcraft_doc::freeform::legacy_circular_arrow_path;

fn has(pts: &[[f32; 2]], x: f32, y: f32) -> bool {
    pts.iter().any(|p| (p[0] - x).abs() <= 0.01 && (p[1] - y).abs() <= 0.01)
}

#[test]
fn square_box_gives_the_upper_half_ring_with_its_head_down_at_the_right() {
    let p = legacy_circular_arrow_path(144.0, 144.0);
    assert!(p.closed);
    for (x, y) in [(0.0, 72.0), (144.0, 72.0), (72.0, 0.0), (72.0, 36.0), (162.0, 72.0), (126.0, 108.0), (90.0, 72.0), (108.0, 72.0)] {
        assert!(has(&p.pts, x, y), "({x}, {y}) missing");
    }
    assert!(p.pts.iter().all(|[x, y]| *y <= 108.0 + 1e-3 && (-1e-3..=162.0 + 1e-3).contains(x)));
}

#[test]
fn wide_box_stretches_the_ring_into_an_ellipse() {
    let p = legacy_circular_arrow_path(200.0, 100.0);
    for (x, y) in [(100.0, 0.0), (100.0, 25.0), (175.0, 75.0), (225.0, 50.0)] {
        assert!(has(&p.pts, x, y), "({x}, {y}) missing");
    }
}

#[test]
fn degenerate_sizes_stay_finite() {
    for (w, h) in [(0.0, 0.0), (f32::NAN, 10.0), (-5.0, f32::INFINITY)] {
        let p = legacy_circular_arrow_path(w, h);
        assert!(p.pts.iter().flatten().all(|v| v.is_finite()));
    }
}
