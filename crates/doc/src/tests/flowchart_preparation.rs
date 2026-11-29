//! The flowchart Preparation shape (`flowChartPreparation`, MSOSPT 117) is drawn as its six-sided
//! outline: corners at a fifth and four fifths across the top and bottom, whatever the box's shape.

use crate::preset::{legacy_preset_kind, polygon, preset_kind};

const CORNERS: [(f32, f32); 6] = [(0.0, 0.5), (0.2, 0.0), (0.8, 0.0), (1.0, 0.5), (0.8, 1.0), (0.2, 1.0)];

fn assert_corners(pts: &[(f32, f32)], what: &str) {
    assert_eq!(pts.len(), 6, "{what}: six corners, got {pts:?}");
    for (got, want) in pts.iter().zip(CORNERS) {
        assert!((got.0 - want.0).abs() < 1e-4 && (got.1 - want.1).abs() < 1e-4, "{what}: {pts:?}");
    }
}

#[test]
fn flowchart_preparation_preset_has_its_six_corners() {
    let kind = preset_kind("flowChartPreparation");
    for (w, h) in [(100.0, 50.0), (50.0, 100.0), (72.0, 72.0)] {
        let pts = polygon(kind, w, h).unwrap_or_else(|| panic!("flowChartPreparation drawn as {kind:?} with no outline"));
        assert_corners(&pts, &format!("{w}x{h}"));
    }
}

#[test]
fn legacy_shape_type_117_is_the_preparation_shape() {
    assert_eq!(legacy_preset_kind(117), Some(preset_kind("flowChartPreparation")));
    let kind = legacy_preset_kind(117).unwrap();
    assert_corners(&polygon(kind, 144.0, 36.0).unwrap_or_default(), "spt 117");
}

#[test]
fn preparation_outline_stays_in_the_box_at_zero_size() {
    let kind = preset_kind("flowChartPreparation");
    let pts = polygon(kind, 0.0, 0.0).unwrap_or_else(|| panic!("no outline for {kind:?}"));
    assert!(pts.iter().all(|&(x, y)| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)), "{pts:?}");
}
