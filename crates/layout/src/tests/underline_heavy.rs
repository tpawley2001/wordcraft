//! Heavy and long-dash underlines (#7119): each heavy style draws its light style's pattern at
//! the thick underline's weight, and a long dash has longer dashes than a dash.
use super::underline_style_geometry::lay;
use crate::display::Stroke;
use wordcraft_doc::props::Underline;

const PAIRS: [(Underline, Underline); 6] = [
    (Underline::DottedHeavy, Underline::Dotted),
    (Underline::DashedHeavy, Underline::Dash),
    (Underline::DashLongHeavy, Underline::DashLong),
    (Underline::DashDotHeavy, Underline::DotDash),
    (Underline::DashDotDotHeavy, Underline::DotDotDash),
    (Underline::WavyHeavy, Underline::Wave),
];

/// The one underline line of `u` at `size`: (width, stroke).
fn line(size: f32, u: Underline) -> (f32, Stroke) {
    let (_, lines) = lay("Source Serif 4", size, u);
    assert_eq!(lines.len(), 1, "{u:?}: one line, got {lines:?}");
    (lines[0].3, lines[0].4)
}

#[test]
fn a_heavy_underline_is_drawn_heavier_than_its_light_style() {
    for size in [11.0f32, 24.0] {
        let (thick, _) = line(size, Underline::Thick);
        for (heavy, light) in PAIRS {
            let (hw, hs) = line(size, heavy);
            let (lw, ls) = line(size, light);
            if light == Underline::Wave {
                assert!(hs.underline_wave_pen() > ls.underline_wave_pen(), "{size} pt {heavy:?}: a heavier pen");
            } else {
                assert!(hw > lw, "{size} pt {heavy:?} ({hw}) wider than {light:?} ({lw})");
                assert!((hw - thick).abs() < 0.01, "{size} pt {heavy:?}: the thick underline's weight");
                assert_eq!(hs, ls, "{size} pt {heavy:?}: the same pattern as {light:?}");
            }
        }
    }
}

#[test]
fn a_long_dash_is_longer_than_a_dash() {
    let (_, long) = line(11.0, Underline::DashLong);
    let (_, dash) = line(11.0, Underline::Dash);
    let first = |s: Stroke| s.underline_pattern().and_then(|p| p.first().copied()).unwrap_or(0.0);
    assert!(first(long) > first(dash), "{long:?} vs {dash:?}");
}
