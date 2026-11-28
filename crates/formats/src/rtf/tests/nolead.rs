//! `\nolead` is the RTF word for "don't add extra space between rows of text" (`Settings::no_leading`,
//! ECMA-376 Part 4 §14.8.3.29 `w:noLeading`). Measured in Word: `\nolead` makes Times New Roman 12 pt
//! lines ascent + descent apart (about 13.28 pt instead of 13.8 pt); `\truncex` leaves them 13.8 pt apart.

use super::*;

fn doc_with(words: &str) -> String {
    format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0\froman Times New Roman;}}}}{words}\pard\plain\f0\fs24 Some text.\par}}")
}

fn has_word(out: &str, word: &str) -> bool {
    let pat = format!("\\{word}");
    out.match_indices(&pat).any(|(i, _)| !out[i + pat.len()..].starts_with(|c: char| c.is_ascii_alphabetic()))
}

#[test]
fn truncex_does_not_drop_the_leading() {
    for words in [r"\truncex", r"\truncex1", r"\truncex0"] {
        let d = import(doc_with(words).as_bytes()).unwrap();
        assert!(!d.settings.no_leading, "{words} must not turn on no_leading");
    }
}

#[test]
fn nolead_drops_the_leading_and_nolead0_does_not() {
    assert!(import(doc_with(r"\nolead").as_bytes()).unwrap().settings.no_leading, r"\nolead");
    assert!(!import(doc_with(r"\nolead0").as_bytes()).unwrap().settings.no_leading, r"\nolead0");
    assert!(import(doc_with(r"\truncex\nolead").as_bytes()).unwrap().settings.no_leading, r"\truncex\nolead");
}

#[test]
fn no_leading_is_written_as_nolead_never_truncex() {
    let mut d = import(doc_with("").as_bytes()).unwrap();
    d.settings.no_leading = true;
    let out = export(&d);
    assert!(has_word(&out, "nolead"), "\\nolead missing: {out}");
    assert!(!has_word(&out, "truncex"), "\\truncex written: {out}");
    assert!(import(out.as_bytes()).unwrap().settings.no_leading, "round trip keeps no_leading");
    let plain = export(&import(doc_with("").as_bytes()).unwrap());
    assert!(!has_word(&plain, "nolead") && !has_word(&plain, "truncex"), "nothing written when off: {plain}");
}
