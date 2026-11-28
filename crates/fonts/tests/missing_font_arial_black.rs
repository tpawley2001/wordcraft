//! A missing Arial Black keeps Word's line height, measured in Microsoft 365 Word's PDF of a
//! single-spaced document: 12 pt lines 16.92 pt apart and 24 pt lines 33.84 pt apart (1.410 em),
//! the first baseline 1.101 em below the top of the line (its descriptor's `/Ascent` 1101).
//! A substitute's own line is about 3 pt shorter at 12 pt.

use wordcraft_fonts::word::{missing_font_line, missing_font_line_leading, resolve};

const ARIAL_BLACK: (f64, f64) = (1.101, 0.309);

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
}

#[test]
fn missing_arial_black_takes_words_line_in_every_style() {
    for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
        let r = resolve("Arial Black", bold, italic);
        let line = missing_font_line("Arial Black", &r);
        if r.substituted {
            let line = line.unwrap_or_else(|| panic!("a missing Arial Black has Word's line (b{bold} i{italic})"));
            assert!(close(line, ARIAL_BLACK), "b{bold} i{italic}: {line:?}");
            assert!((line.0 + line.1 - 1.410).abs() < 1e-3, "line height 1.410 em: {line:?}");
        } else {
            assert_eq!(line, None, "an installed Arial Black keeps its own line");
        }
    }
}

#[test]
fn the_name_matches_trimmed_and_case_insensitively() {
    let r = resolve("Arial Black", false, false);
    if !r.substituted {
        return;
    }
    for name in ["arial black", "ARIAL BLACK", "  Arial Black "] {
        let line = missing_font_line(name, &r).unwrap_or_else(|| panic!("{name}"));
        assert!(close(line, ARIAL_BLACK), "{name}: {line:?}");
    }
}

#[test]
fn dont_add_leading_leaves_arial_blacks_line_alone() {
    let r = resolve("Arial Black", false, false);
    if !r.substituted {
        return;
    }
    assert_eq!(missing_font_line_leading("Arial Black", &r, false), missing_font_line("Arial Black", &r));
}

#[test]
fn guard_plain_arial_is_not_given_arial_blacks_line() {
    for name in ["Arial", "Arial Narrow", "Arial Rounded MT Bold"] {
        let r = resolve(name, false, false);
        if let Some(line) = missing_font_line(name, &r) {
            assert!(!close(line, ARIAL_BLACK), "{name} took Arial Black's line: {line:?}");
        }
    }
}
