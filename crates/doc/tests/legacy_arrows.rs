//! Legacy right-arrow callouts (type 78) and curved right arrows (type 102) are drawn at Word's
//! default geometry (Word-measured in a 216 x 108 pt box; points are fractions of the box).

use wordcraft_doc::legacy_arrows::legacy_arrow_path;

fn near(p: [f32; 2], q: (f32, f32), tol: f32) -> bool {
    (p[0] - q.0).abs() <= tol && (p[1] - q.1).abs() <= tol
}

#[test]
fn right_arrow_callout_has_words_eleven_corners() {
    for (w, h) in [(216.0f32, 108.0f32), (100.0, 100.0), (60.0, 180.0)] {
        let path = legacy_arrow_path(78, w, h).expect("type 78 has an outline");
        assert!(path.closed);
        let want = [
            (0.0, 0.0),
            (0.0, 1.0),
            (2.0 / 3.0, 1.0),
            (2.0 / 3.0, 0.625),
            (5.0 / 6.0, 0.625),
            (5.0 / 6.0, 0.75),
            (1.0, 0.5),
            (5.0 / 6.0, 0.25),
            (5.0 / 6.0, 0.375),
            (2.0 / 3.0, 0.375),
            (2.0 / 3.0, 0.0),
        ];
        let mut pts = path.pts.clone();
        if pts.len() == 12 && near(pts[11], (pts[0][0], pts[0][1]), 1e-3) {
            pts.pop();
        }
        assert_eq!(pts.len(), 11, "{w}x{h}: {pts:?}");
        for (p, (x, y)) in pts.iter().zip(want) {
            assert!(near(*p, (x * w, y * h), 0.05), "{w}x{h}: {pts:?}");
        }
    }
}

#[test]
fn curved_right_arrow_follows_words_outline() {
    let (w, h) = (216.0f32, 108.0f32);
    let path = legacy_arrow_path(102, w, h).expect("type 102 has an outline");
    assert!(path.closed);
    let pts = &path.pts;
    assert!(pts.len() >= 4 * 16, "curves flattened: {} points", pts.len());
    for (x, y) in [
        (1.0, 0.0),
        (0.0, 0.35),
        (0.0, 0.55),
        (2.0 / 3.0, 0.88),
        (2.0 / 3.0, 0.98),
        (1.0, 0.8),
        (2.0 / 3.0, 0.58),
        (2.0 / 3.0, 0.68),
        (0.0417, 0.45),
        (1.0, 0.2),
    ] {
        assert!(pts.iter().any(|p| near(*p, (x * w, y * h), 0.1)), "corner ({x}, {y}) missing: {pts:?}");
    }
    // Midpoint of the outer quarter ellipse (1-cos45, 0.35(1-sin45)): on the flattened outline.
    let mid = (0.292_9 * w, 0.102_5 * h);
    let dist = pts
        .windows(2)
        .map(|s| {
            let (a, b) = (s[0], s[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 { (((mid.0 - a[0]) * dx + (mid.1 - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            ((a[0] + t * dx - mid.0).powi(2) + (a[1] + t * dy - mid.1).powi(2)).sqrt()
        })
        .fold(f32::INFINITY, f32::min);
    assert!(dist <= 0.5, "outer curve midpoint {dist} pt from the outline");
    assert!(pts.iter().all(|p| (-0.01..=w + 0.01).contains(&p[0]) && (-0.01..=h + 0.01).contains(&p[1])), "inside the box");
}

#[test]
fn other_types_and_junk_sizes() {
    for spt in [0, 1, 13, 99, 100, 117, 202] {
        assert!(legacy_arrow_path(spt, 100.0, 50.0).is_none(), "type {spt}");
    }
    for (w, h) in [(f32::NAN, 10.0), (-5.0, 10.0), (f32::INFINITY, f32::INFINITY), (0.0, 0.0)] {
        for spt in [78, 102] {
            let path = legacy_arrow_path(spt, w, h).expect("still an outline");
            assert!(path.pts.iter().all(|p| p[0].is_finite() && p[1].is_finite()), "{spt} {w}x{h}");
        }
    }
}
