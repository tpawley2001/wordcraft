//! Legacy (VML / Word 97-2003 OfficeArt type 19) arcs: an open path on the ellipse centred on the
//! bottom-left corner of the 21600 x 21600 shape space, from the start to the end angle
//! (clockwise, y down), with the geoLeft/geoTop/geoRight/geoBottom window mapped onto the box.
//! Expected points computed from that geometry (cos/sin), not measured from any file.

use wordcraft_doc::freeform::legacy_arc_path;

const DEFAULT_GEO: [f32; 4] = [0.0, 0.0, 21600.0, 21600.0];

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() <= 0.05 && (a[1] - b[1]).abs() <= 0.05
}

#[test]
fn default_quarter_arc_runs_from_top_left_to_bottom_right() {
    let p = legacy_arc_path(-90.0, 0.0, DEFAULT_GEO, 72.0, 36.0);
    assert!(!p.closed);
    assert!(p.pts.len() >= 3, "{:?}", p.pts);
    assert!(near(p.pts[0], [0.0, 0.0]), "{:?}", p.pts[0]);
    assert!(near(*p.pts.last().unwrap(), [72.0, 36.0]), "{:?}", p.pts.last());
    // The point at -45 degrees lies on the path (within flattening of at most 3 degrees).
    let mid = [50.9117, 10.5442];
    let best = p.pts.iter().map(|q| ((q[0] - mid[0]).powi(2) + (q[1] - mid[1]).powi(2)).sqrt()).fold(f32::MAX, f32::min);
    assert!(best <= 1.5, "nearest point to {mid:?} is {best} away");
    // At most 3 degrees per segment: a 90-degree sweep needs at least 31 points.
    assert!(p.pts.len() >= 31, "{} points", p.pts.len());
}

#[test]
fn end_angle_moves_the_last_point() {
    let p = legacy_arc_path(-90.0, -31.3, DEFAULT_GEO, 100.0, 100.0);
    assert!(near(p.pts[0], [0.0, 0.0]), "{:?}", p.pts[0]);
    assert!(near(*p.pts.last().unwrap(), [85.4459, 48.0481]), "{:?}", p.pts.last());
}

#[test]
fn geo_window_maps_a_sweep_below_the_centre_into_the_box() {
    let p = legacy_arc_path(-90.0, 81.0, [0.0, 0.0, 21600.0, 43200.0], 50.0, 100.0);
    assert!(near(p.pts[0], [0.0, 0.0]), "{:?}", p.pts[0]);
    assert!(near(*p.pts.last().unwrap(), [7.8217, 99.3844]), "{:?}", p.pts.last());
    for q in &p.pts {
        assert!(q[0] >= -0.01 && q[0] <= 50.01 && q[1] >= -0.01 && q[1] <= 100.01, "{q:?} outside the box");
    }
}

#[test]
fn end_before_start_wraps_round() {
    let p = legacy_arc_path(0.0, -90.0, DEFAULT_GEO, 40.0, 20.0);
    assert!(near(p.pts[0], [40.0, 20.0]), "{:?}", p.pts[0]);
    // 270 degrees: through the bottom (90 deg, y = 2h) and the left (180 deg, x = -w).
    assert!(p.pts.iter().any(|q| (q[1] - 40.0).abs() <= 0.05), "never reaches the bottom of the ellipse");
    assert!(near(*p.pts.last().unwrap(), [0.0, 0.0]), "{:?}", p.pts.last());
}

#[test]
fn degenerate_box_and_hostile_angles_do_not_panic() {
    let p = legacy_arc_path(-90.0, 0.0, DEFAULT_GEO, 0.0, 0.0);
    assert!(p.pts.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
    let p = legacy_arc_path(f32::NAN, 1.0e9, [0.0, 0.0, 0.0, 0.0], 10.0, 10.0);
    assert!(p.pts.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
    assert!(p.pts.len() <= wordcraft_doc::freeform::MAX_POINTS);
}
