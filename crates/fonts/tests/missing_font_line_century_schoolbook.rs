//! A missing Century Schoolbook spaces lines like Word's Century Schoolbook, which Word measures
//! like Century: `/Ascent` 986, single-spaced 10, 12 and 20 pt lines 1.2023 em apart (regular
//! and bold), so the descent is the rest of the line. With a Symbol run on the line (Word: 14.70 pt
//! apart at 12 pt) the line is the larger ascent plus the larger descent.

use wordcraft_fonts::word::{missing_font_line, resolve};

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
}

#[test]
fn a_missing_century_schoolbook_takes_words_line() {
    for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
        let r = resolve("Century Schoolbook", bold, italic);
        if !r.substituted {
            return;
        }
        for name in ["Century Schoolbook", "century schoolbook", " CENTURY SCHOOLBOOK "] {
            let line = missing_font_line(name, &r).expect("a missing Century Schoolbook has Word's line");
            assert!(close(line, (0.986, 0.216)), "{name} b{bold} i{italic}: {line:?}");
        }
    }
}

#[test]
fn a_symbol_bullet_on_a_century_schoolbook_line_keeps_words_line() {
    let r = resolve("Century Schoolbook", false, false);
    if !r.substituted {
        return;
    }
    let (a, d) = missing_font_line("Century Schoolbook", &r).unwrap();
    let s = resolve("Symbol", false, false);
    let (sa, sd) = missing_font_line("Symbol", &s).expect("Symbol has Word's line");
    let line = (a.max(sa) + d.max(sd)) * 12.0;
    // Word: 14.70 pt; before the fix the substitute's split made it 15.22 pt.
    assert!((line - 14.70).abs() <= 0.06, "{line}");
}
