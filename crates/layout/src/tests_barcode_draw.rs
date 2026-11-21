//! DISPLAYBARCODE geometry, measured from Microsoft 365 Word's PDF export of the same field codes.

use crate::barcode_draw::{BarcodeSymbol, barcode_symbol};

const TOL: f32 = 0.2;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= TOL
}

fn sym(code: &str) -> BarcodeSymbol {
    barcode_symbol(code).unwrap_or_else(|e| panic!("{code}: {e}"))
}

fn assert_box(s: &BarcodeSymbol, w: f32, h: f32, code: &str) {
    assert!(near(s.width_pt, w) && near(s.height_pt, h), "{code}: box {} x {}, want {w} x {h}", s.width_pt, s.height_pt);
}

/// Distinct bar heights, rounded to 0.1 pt.
fn heights(s: &BarcodeSymbol) -> Vec<f32> {
    let mut v: Vec<f32> = s.bars.iter().map(|b| (b.h * 10.0).round() / 10.0).collect();
    v.sort_by(f32::total_cmp);
    v.dedup();
    v
}

fn ink_left(s: &BarcodeSymbol) -> f32 {
    s.bars.iter().map(|b| b.x).fold(f32::MAX, f32::min)
}

fn ink_right(s: &BarcodeSymbol) -> f32 {
    s.bars.iter().map(|b| b.x + b.w).fold(f32::MIN, f32::max)
}

#[test]
fn jan13_default_box_bars_and_guards() {
    let code = r#""490123456789" JAN13"#;
    let s = sym(code);
    assert_box(&s, 107.42, 85.56, code);
    assert_eq!(s.bars.len(), 30, "one rect per bar");
    assert!(near(ink_left(&s), 8.52), "9-module quiet zone: {}", ink_left(&s));
    assert!(near(s.width_pt - ink_right(&s), 8.66), "right quiet zone");
    assert!(s.bars.iter().all(|b| near(b.y, 2.76)), "every bar starts 2.76 pt down");
    let hs = heights(&s);
    assert_eq!(hs.len(), 2, "{hs:?}");
    assert!(near(hs[0], 70.44) && near(hs[1], 75.12), "{hs:?}");
    assert_eq!(s.bars.iter().filter(|b| near(b.h, 75.12)).count(), 6, "start, centre and end guards: 2 bars each");
    assert!(s.texts.is_empty());
}

#[test]
fn jan13_text_under_the_bars() {
    let code = r#""490123456789" JAN13 \t"#;
    let s = sym(code);
    assert_box(&s, 107.42, 85.56, code);
    let digits: String = s.texts.iter().flat_map(|t| t.text.chars()).filter(|c| !c.is_whitespace()).collect();
    assert_eq!(digits, "4901234567894", "the 12 digits and the check digit");
    assert!(s.texts.iter().all(|t| (t.size_pt - 9.48).abs() <= 0.1), "Arial 9.48 pt");
    let first = s.texts.iter().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    assert!(first.text.trim_start().starts_with('4') && first.x < ink_left(&s), "the first digit sits in the quiet zone");
    assert!(s.texts.iter().all(|t| t.y >= 2.76 + 70.44 - TOL), "text sits below the normal bars");
}

#[test]
fn h_switch_sets_height_in_twips_and_keeps_aspect() {
    let code = r#""490123456789" JAN13 \h 720"#;
    let s = sym(code);
    assert_box(&s, 45.24, 36.0, code);
    assert_eq!(s.bars.len(), 30);
}

#[test]
fn s_switch_does_not_scale_jan13() {
    let code = r#""490123456789" JAN13 \s 50"#;
    assert_box(&sym(code), 107.42, 85.56, code);
}

#[test]
fn r_switch_rotates_quarter_turn() {
    let code = r#""490123456789" JAN13 \r 1"#;
    let s = sym(code);
    assert_box(&s, 85.56, 107.42, code);
    assert!(s.bars.iter().all(|b| b.w > b.h), "bars run across after a quarter turn");
}

#[test]
fn qr_default_and_scaled() {
    let code = r#""hello" QR"#;
    let s = sym(code);
    assert_box(&s, 82.68, 82.68, code);
    assert!(near(ink_left(&s), 11.40), "4-module quiet zone of 2.851 pt: {}", ink_left(&s));
    let code = r#""hello" QR \q 3 \s 200"#;
    let s = sym(code);
    assert_box(&s, 165.38, 165.38, code);
    assert!(near(ink_left(&s), 22.81), "{}", ink_left(&s));
}

#[test]
fn qr_lowercase_type_name() {
    let code = r#""hello" qr"#;
    assert_box(&sym(code), 82.68, 82.68, code);
}

#[test]
fn code39_without_start_stop() {
    let code = r#""ABC-123" CODE39"#;
    let s = sym(code);
    assert_box(&s, 115.58, 84.0, code);
    assert_eq!(s.bars.len(), 35, "7 characters x 5 bars");
    assert!(near(ink_left(&s), 10.44) && near(s.width_pt - ink_right(&s), 10.58));
    assert!(s.bars.iter().all(|b| near(b.y, 4.2) && near(b.h, 58.8)));
    assert!(s.texts.is_empty());
}

#[test]
fn code128_with_text() {
    let code = r#""Hello" CODE128 \t"#;
    let s = sym(code);
    assert_box(&s, 115.58, 84.0, code);
    assert_eq!(s.bars.len(), 25, "start B, 5 data, check, stop");
    assert!(s.bars.iter().all(|b| near(b.y, 4.2) && near(b.h, 58.8)));
    let text: String = s.texts.iter().flat_map(|t| t.text.chars()).filter(|c| !c.is_whitespace()).collect();
    assert_eq!(text, "Hello");
    assert!(s.texts.iter().all(|t| (t.size_pt - 16.8).abs() <= 0.1 && t.y >= 4.2 + 58.8 - TOL));
}

#[test]
fn word_error_texts() {
    assert_eq!(barcode_symbol(r#""abc" JAN13"#), Err("Data length is not supported by current type."));
    assert_eq!(barcode_symbol(r#""hello" NOPE"#), Err("Required parameters are missing or incorrect."));
}
