//! The automatic value-axis step picked from the axis' length and its tick-label size, as Word
//! does: the smallest step of 1, 2 or 5 times a power of ten whose tick spacing is at least 1.8
//! times the label size. Expected values measured in Word's PDFs of real charts.

use super::plot::{AxisFit, Scale, nice_scale, nice_scale_fit};

fn fit(len_pt: f64, label_pt: f64) -> Option<AxisFit> {
    Some(AxisFit { len_pt, label_pt })
}

fn s(lo: f64, hi: f64, step: f64) -> Scale {
    Scale { lo, hi, step }
}

fn close(a: Scale, b: Scale) {
    let ok = |x: f64, y: f64| (x - y).abs() < 1e-9 * (1.0 + y.abs());
    assert!(ok(a.lo, b.lo) && ok(a.hi, b.hi) && ok(a.step, b.step), "got {a:?}, want {b:?}");
}

#[test]
fn a_tall_plot_gets_half_steps_for_data_up_to_4_5() {
    close(nice_scale_fit(0.0, 4.5, true, None, None, None, fit(168.8, 9.0)), s(0.0, 5.0, 0.5));
}

#[test]
fn data_up_to_5_on_the_same_plot_keeps_whole_steps() {
    close(nice_scale_fit(0.0, 5.0, true, None, None, None, fit(168.8, 9.0)), s(0.0, 6.0, 1.0));
}

#[test]
fn data_up_to_7_5_steps_by_one() {
    close(nice_scale_fit(0.0, 7.5, true, None, None, None, fit(168.8, 9.0)), s(0.0, 8.0, 1.0));
}

#[test]
fn stacked_sum_12_3_steps_by_two_on_short_and_taller_plots() {
    close(nice_scale_fit(0.0, 12.3, true, None, None, None, fit(168.8, 9.0)), s(0.0, 14.0, 2.0));
    close(nice_scale_fit(0.0, 12.3, true, None, None, None, fit(215.9, 10.0)), s(0.0, 14.0, 2.0));
}

#[test]
fn data_up_to_9_65_on_a_126_pt_plot() {
    close(nice_scale_fit(0.0, 9.65, true, None, None, None, fit(126.1, 10.0)), s(0.0, 12.0, 2.0));
}

#[test]
fn a_short_plot_never_uses_2_5_and_steps_by_five() {
    close(nice_scale_fit(0.0, 14.3, true, None, None, None, fit(83.7, 10.0)), s(0.0, 20.0, 5.0));
}

#[test]
fn area_data_up_to_32() {
    close(nice_scale_fit(12.0, 32.0, true, None, None, None, fit(168.8, 9.0)), s(0.0, 35.0, 5.0));
}

#[test]
fn hundred_percent_axis_steps_by_ten_percent() {
    close(nice_scale_fit(0.0, 1.0, true, Some(0.0), Some(1.0), None, fit(168.8, 9.0)), s(0.0, 1.0, 0.1));
}

#[test]
fn radar_axis_uses_the_diameter() {
    close(nice_scale_fit(12.0, 32.0, true, None, None, None, fit(2.0 * 37.4, 10.0)), s(0.0, 40.0, 10.0));
    close(nice_scale_fit(12.0, 32.0, true, None, None, None, fit(2.0 * 81.9, 9.0)), s(0.0, 35.0, 5.0));
}

#[test]
fn the_file_major_unit_still_wins() {
    close(nice_scale_fit(0.0, 4.5, true, None, None, Some(1.0), fit(168.8, 9.0)), s(0.0, 5.0, 1.0));
}

#[test]
fn without_a_size_or_with_a_bad_one_the_old_rule_holds() {
    for f in [None, fit(0.0, 9.0), fit(f64::NAN, 9.0), fit(168.8, -1.0)] {
        close(nice_scale_fit(0.0, 22.3, true, None, None, None, f), nice_scale(0.0, 22.3, true, None, None, None));
    }
}
