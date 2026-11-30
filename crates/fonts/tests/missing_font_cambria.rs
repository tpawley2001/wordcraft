//! Cambria drawn with its substitute keeps Word's advance widths (Microsoft 365 Word's PDFs of
//! documents set in Cambria at 10-72 pt, widths in 1/1000 em from the PDFs' width arrays; the
//! line widths equal the sums of these advances). Caladea's own advances differ: its digits are
//! proportional, Cambria's are all 0.554 em, and several lowercase letters are narrower.

use wordcraft_fonts::word_widths::missing_font_advance;

fn em(v: u16) -> Option<f64> {
    Some(f64::from(v) / 1000.0)
}

fn check(bold: bool, italic: bool, want: &[(char, u16)]) {
    for &(c, w) in want {
        let got = missing_font_advance("Cambria", bold, italic, c);
        assert!(matches!((got, em(w)), (Some(a), Some(b)) if (a - b).abs() < 1e-9), "Cambria b{bold} i{italic} {c:?}: got {got:?}, Word {w}");
    }
}

#[test]
fn cambria_regular_takes_words_advances() {
    check(false, false, &[(' ', 220), ('0', 554), ('1', 554), ('9', 554), ('o', 531), ('w', 774), ('e', 488), ('q', 547), ('&', 688)]);
}

#[test]
fn cambria_bold_takes_words_advances() {
    check(true, false, &[('0', 592), ('1', 592), ('-', 337), ('.', 232)]);
}

#[test]
fn cambria_italic_takes_words_advances() {
    check(false, true, &[('0', 528), ('1', 528), ('$', 488), ('.', 199)]);
}

#[test]
fn cambria_bold_italic_takes_words_advances() {
    check(true, true, &[('0', 573), ('!', 328), ('"', 400), ('+', 573)]);
}

#[test]
fn family_name_is_matched_case_insensitively_and_cambria_math_is_not_cambria() {
    assert_eq!(missing_font_advance("CAMBRIA", false, false, '0'), em(554));
    assert_eq!(missing_font_advance(" cambria ", false, false, '0'), em(554));
    assert_eq!(missing_font_advance("Cambria Math", false, false, '0'), None);
}
