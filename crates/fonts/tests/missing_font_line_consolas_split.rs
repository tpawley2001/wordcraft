//! A missing Consolas takes Word's line split: the first baseline 0.921 em below the top of the
//! line and 0.251 em below it (1.172 em in all). Measured in Microsoft 365 Word: a Calibri 11 pt
//! line holding a Consolas 30 pt run has its baseline 27.63 pt below the top margin and the next
//! (Calibri-only) baseline 18.00 pt lower; a Consolas 10 pt run in Calibri 11 pt text leaves the
//! line at Calibri's 13.44 pt.

use wordcraft_fonts::word::{missing_font_line, resolve};

#[test]
fn a_missing_consolas_splits_its_line_as_in_word() {
    let r = resolve("Consolas", false, false);
    if !r.substituted {
        return;
    }
    let (a, d) = missing_font_line("Consolas", &r).expect("a missing Consolas has Word's line");
    assert!((a - 0.921).abs() < 1e-3 && (d - 0.251).abs() < 1e-3, "{a} {d}");
}

#[test]
fn a_consolas_10pt_run_does_not_make_a_calibri_11pt_line_taller() {
    let r = resolve("Consolas", false, false);
    if !r.substituted {
        return;
    }
    let (_, d) = missing_font_line("Consolas", &r).unwrap();
    // Calibri's Windows descent is 0.2690 em (551 of 2048 units): 2.96 pt at 11 pt.
    assert!(d * 10.0 <= 0.2690 * 11.0, "Consolas 10 pt descent {} pt", d * 10.0);
}
