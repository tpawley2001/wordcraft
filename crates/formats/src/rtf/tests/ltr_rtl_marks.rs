//! `\ltrmark` / `\rtlmark` (U+200E / U+200F) and `\ulhair` (hairline underline, opened as a single underline),
//! as Microsoft 365 Word opens them (measured 2026-11-29); `\strikedl` and `\ulwavy` are not RTF words Word
//! reads and change nothing.

use super::*;
use wordcraft_doc::Document;
use wordcraft_doc::props::{CharProps, Underline};

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap()
}

/// The properties of the run holding `needle` in paragraph `para`.
fn run(d: &Document, para: usize, needle: &str) -> CharProps {
    let p = d.body[para].as_para().unwrap();
    let chars: Vec<char> = p.text.chars().collect();
    let mut at = 0;
    for r in &p.runs {
        let s: String = chars[at..(at + r.len).min(chars.len())].iter().collect();
        at += r.len;
        if s.contains(needle) {
            return r.props.clone();
        }
    }
    panic!("no run with {needle:?} in {:?}", p.text);
}

fn text(d: &Document, para: usize) -> String {
    d.body[para].as_para().unwrap().text.clone()
}

#[test]
fn ltr_and_rtl_marks_are_text() {
    let d = open(r"\pard A\ltrmark B\rtlmark C\par");
    assert_eq!(text(&d, 0), "A\u{200E}B\u{200F}C");
}

#[test]
fn marks_take_the_run_formatting() {
    let d = open(r"\pard x{\b y\rtlmark z}\par");
    assert_eq!(text(&d, 0), "xy\u{200F}z");
    assert_eq!(run(&d, 0, "\u{200F}").bold, Some(true));
}

#[test]
fn marks_survive_rtf_round_trip() {
    let d = open(r"\pard A\ltrmark B\rtlmark C\par");
    let back = import(export(&d).as_bytes()).unwrap();
    assert_eq!(back.body[0].as_para().unwrap().text, "A\u{200E}B\u{200F}C");
}

#[test]
fn hairline_underline_is_single() {
    let d = open(r"\pard V{\ulhair H}\par");
    assert_eq!(run(&d, 0, "H").underline, Some(Underline::Single));
    let v = run(&d, 0, "V");
    assert!(matches!(v.underline, None | Some(Underline::None)));
    let out = export(&d);
    assert!(!out.contains("\\ulhair"), "single underline is written as \\ul: {out}");
    let back = import(out.as_bytes()).unwrap();
    assert_eq!(run(&back, 0, "H").underline, Some(Underline::Single));
}

#[test]
fn strikedl_and_ulwavy_are_ignored_as_in_word() {
    let d = open(r"\pard {\strikedl S}{\ulwavy W}\par");
    let s = run(&d, 0, "S");
    assert!(!matches!(s.strike, Some(true)) && !matches!(s.double_strike, Some(true)), "{s:?}");
    let w = run(&d, 0, "W");
    assert!(matches!(w.underline, None | Some(Underline::None)), "{w:?}");
}
