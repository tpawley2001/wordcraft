//! A missing Open Sans keeps Word's single line and advance widths (Microsoft 365 Word's PDF of a
//! document set in Open Sans: font descriptor `/Ascent` 1069, 12 pt single-spaced lines 16.33 pt
//! apart, widths in 1/1000 em from the PDF's width arrays), not the generic sans substitute's.

use wordcraft_fonts::word::{missing_font_line, resolve};
use wordcraft_fonts::word_widths::missing_font_advance;

fn eq(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-9,
        (None, None) => true,
        _ => false,
    }
}

#[test]
fn missing_open_sans_takes_words_line() {
    for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
        let r = resolve("Open Sans", bold, italic);
        let line = missing_font_line("Open Sans", &r);
        if !r.substituted {
            assert_eq!(line, None, "an installed Open Sans keeps its own line");
            continue;
        }
        let (a, d) = line.expect("a missing Open Sans has Word's line");
        assert!((a - 1.069).abs() < 1e-3 && (d - 0.292).abs() < 1e-3, "b{bold} i{italic}: {a} {d}");
        // Word: 12 pt lines at y 246.75, 263.10, 279.42, 295.74, 312.06, 328.38 (mean 16.326 pt).
        assert!(((a + d) * 12.0 - 16.326).abs() < 0.05, "12 pt pitch {}", (a + d) * 12.0);
    }
}

#[test]
fn open_sans_names_match_trimmed_and_case_insensitively() {
    let r = resolve("Open Sans", false, false);
    if !r.substituted {
        return;
    }
    for name in ["open sans", "OPEN SANS", "  Open Sans "] {
        assert_eq!(missing_font_line(name, &r), Some((1.069, 0.292)), "{name:?}");
    }
    // Not another face's line.
    assert_ne!(missing_font_line("Open Sans", &r), missing_font_line("Segoe UI", &r));
}

#[test]
fn open_sans_table_values() {
    let cases: &[(&str, bool, bool, char, Option<f64>)] = &[
        ("Open Sans", false, false, ' ', Some(0.26)),
        ("open sans", false, false, 'm', Some(0.93)),
        ("Open Sans", false, false, 'O', Some(0.779)),
        ("Open Sans", false, false, '0', Some(0.572)),
        ("Open Sans", false, false, '\u{f3}', Some(0.604)),
        // Italic falls back to the regular table, bold italic to the bold one.
        ("Open Sans", false, true, 'e', Some(0.561)),
        ("Open Sans", true, false, 'w', Some(0.856)),
        ("OPEN SANS", true, false, 'A', Some(0.69)),
        ("Open Sans", true, true, 'a', Some(0.604)),
        // Not measured: keep the substitute's advance.
        ("Open Sans", false, false, 'q', None),
        ("Open Sans", true, false, 'b', None),
        ("Open Sans", false, false, '\u{142}', None),
        ("Open Sans Condensed", false, false, 'm', None),
    ];
    for &(family, bold, italic, c, want) in cases {
        let got = missing_font_advance(family, bold, italic, c);
        assert!(eq(got, want), "{family} b={bold} i={italic} {c:?}: {got:?}, want {want:?}");
    }
}

#[test]
fn open_sans_words_sum() {
    // (bold, text, total advance in 1/1000 em from Word's width arrays)
    let cases: &[(bool, &str, f64)] = &[
        (false, "Pielegniarka", 5690.0),
        (false, "podmiot leczniczy", 8303.0),
        (false, "2016", 2288.0),
        (true, "tak.", 1943.0),
        (true, "dziala", 2939.0),
    ];
    for &(bold, text, want) in cases {
        let sum: f64 = text.chars().map(|c| missing_font_advance("Open Sans", bold, false, c).unwrap_or_else(|| panic!("Open Sans has {c:?}"))).sum();
        assert!((sum * 1000.0 - want).abs() < 1e-6, "{text:?}: {}", sum * 1000.0);
    }
}
