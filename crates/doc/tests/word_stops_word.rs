//! Ctrl+Right / Ctrl+Left word stops, measured in Microsoft 365 Word (Range.Words and
//! MoveRight/MoveLeft by word units on a one-paragraph document holding each string).
//! A punctuation run is one stop with its trailing spaces, Ctrl+Left stops at punctuation
//! as well as at words, `_` is punctuation, and an apostrophe joins the letters beside it.

use wordcraft_doc::{CharProps, Paragraph};

/// (text, Ctrl+Right stops from offset 0, Ctrl+Left stops from the end of the text).
const CASES: &[(&str, &[usize], &[usize])] = &[
    ("don't stop", &[6, 10], &[6, 0]),
    ("e-mail me", &[1, 2, 7, 9], &[7, 2, 1, 0]),
    ("pi is 3.14 ok", &[3, 6, 7, 8, 11, 13], &[11, 8, 7, 6, 3, 0]),
    ("U.S.A. today", &[1, 2, 3, 4, 5, 7, 12], &[7, 5, 4, 3, 2, 1, 0]),
    ("1,000,000 people", &[1, 2, 5, 6, 10, 16], &[10, 6, 5, 2, 1, 0]),
    ("a  b", &[3, 4], &[3, 0]),
    ("end. Next", &[3, 5, 9], &[5, 3, 0]),
    ("foo(bar) baz", &[3, 4, 7, 9, 12], &[9, 7, 4, 3, 0]),
    ("a/b c", &[1, 2, 4, 5], &[4, 2, 1, 0]),
    ("x_y z", &[1, 2, 4, 5], &[4, 2, 1, 0]),
    ("him!! Yes", &[3, 6, 9], &[6, 3, 0]),
    ("AT&T co", &[2, 3, 5, 7], &[5, 3, 2, 0]),
    ("rock 'n' roll", &[5, 9, 13], &[9, 5, 0]),
    ("ok... then", &[2, 6, 10], &[6, 2, 0]),
    ("50% off", &[2, 4, 7], &[4, 2, 0]),
    ("$5.00 now", &[1, 2, 3, 6, 9], &[6, 3, 2, 1, 0]),
    ("#tag here", &[1, 5, 9], &[5, 1, 0]),
    ("user@example.com x", &[4, 5, 12, 13, 17, 18], &[17, 13, 12, 5, 4, 0]),
    ("C:\\dir\\file.txt y", &[1, 3, 6, 7, 11, 12, 16, 17], &[16, 12, 11, 7, 6, 3, 1, 0]),
];

fn right_stops(p: &Paragraph) -> Vec<usize> {
    let mut stops = Vec::new();
    let mut off = 0;
    while off < p.len() {
        let next = p.word_end(off);
        assert!(next > off, "Ctrl+Right must move forward from {off} in {:?}", p.text);
        stops.push(next);
        off = next;
    }
    stops
}

fn left_stops(p: &Paragraph) -> Vec<usize> {
    let mut stops = Vec::new();
    let mut off = p.len();
    while off > 0 {
        let next = p.word_start(off);
        assert!(next < off, "Ctrl+Left must move back from {off} in {:?}", p.text);
        stops.push(next);
        off = next;
    }
    stops
}

#[test]
fn ctrl_right_stops_match_word() {
    for (text, right, _) in CASES {
        let p = Paragraph::with_text(text, CharProps::default());
        assert_eq!(right_stops(&p), right.to_vec(), "Ctrl+Right stops in {text:?}");
    }
}

#[test]
fn ctrl_left_stops_match_word() {
    for (text, _, left) in CASES {
        let p = Paragraph::with_text(text, CharProps::default());
        assert_eq!(left_stops(&p), left.to_vec(), "Ctrl+Left stops in {text:?}");
    }
}

#[test]
fn ctrl_left_from_inside_a_word_goes_to_its_start() {
    let p = Paragraph::with_text("him!! Yes", CharProps::default());
    assert_eq!(p.word_start(8), 6);
    assert_eq!(p.word_start(5), 3);
    assert_eq!(p.word_start(4), 3);
    assert_eq!(p.word_start(2), 0);
}
