//! `\afs`, `\af`, `\ab` and `\ai` in a run with no direction word yet (`\rtlch` / `\ltrch`,
//! RTF 1.9.1 "Associated Character Properties"): Word reads the run as left-to-right, so these set
//! the run's ordinary size, font, bold and italic, exactly as they do after `\ltrch`, and the later
//! of `\fs` / `\afs` (or `\f` / `\af`) wins. The `\loch`, `\hich` and `\dbch` slot words don't
//! change that for `\afs`.
//!
//! Measured in Microsoft 365 Word (PDF output of small RTF files, base `\fs24`): `{\fs40\afs20 A}`
//! 10 pt, `{\afs20\fs40 B}` 20 pt, `{\afs40 C}` 20 pt, `{\loch\afs40 E}` / `{\hich\afs40 F}` /
//! `{\dbch\afs40 G}` 20 pt, `{\fcs1\afs40 N}` / `{\fcs0\afs40 O}` 20 pt, `{\fs20\afs40 R}` 20 pt,
//! `{\ai B}` italic, `{\af1 C}` in font 1 (Courier New), `{\ab A}` bold. Unchanged and already
//! matching: after `\rtlch` these words are complex-script formatting only (`{\rtlch\fcs1\afs40
//! \ltrch\fcs0 K}` is 12 pt).

use super::*;
use wordcraft_doc::Document;
use wordcraft_doc::props::CharProps;

const FONTS: &str = r"{\fonttbl{\f0 Times New Roman;}{\f1 Courier New;}{\f2 Arial;}}";

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{FONTS}\f0\fs24 {body}}}").as_bytes()).unwrap()
}

/// The properties of the run holding `needle` in paragraph 0.
fn run(d: &Document, needle: &str) -> CharProps {
    let p = d.body[0].as_para().unwrap();
    let mut at = 0;
    for r in &p.runs {
        let s = p.text.get(at..at + r.len).unwrap_or_default();
        at += r.len;
        if s.contains(needle) {
            return r.props.clone();
        }
    }
    panic!("no run with {needle:?} in {:?}", p.text);
}

#[test]
fn afs_with_no_direction_word_sets_the_run_size_and_the_later_size_word_wins() {
    let d = open(r"\pard{\fs40\afs20 Aa}{\afs20\fs40 Bb}{\afs40 Cc}{\fs40 Dd}{\fcs1\afs40 Nn}{\fcs0\afs40 Oo}{\fs20\afs40 Rr}\par");
    let want = [("Aa", 10.0), ("Bb", 20.0), ("Cc", 20.0), ("Dd", 20.0), ("Nn", 20.0), ("Oo", 20.0), ("Rr", 20.0)];
    for (needle, size) in want {
        let c = run(&d, needle);
        assert_eq!(c.size, Some(size), "{needle}");
        assert_ne!(c.rtl, Some(true), "{needle}");
    }
}

#[test]
fn afs_after_a_font_slot_word_sets_the_run_size() {
    let d = open(r"\pard{\loch\afs40 Ee}{\hich\afs40 Ff}{\dbch\afs40 Gg}\par");
    for needle in ["Ee", "Ff", "Gg"] {
        assert_eq!(run(&d, needle).size, Some(20.0), "{needle}");
    }
}

#[test]
fn af_ab_ai_with_no_direction_word_set_the_run_font_bold_and_italic() {
    let d = open(r"\pard{\ab Aa}{\ai Bb}{\af1 Cc}{\af1\f2 Dd}{\f2\af1 Ee}\par");
    assert_eq!(run(&d, "Aa").bold, Some(true));
    assert_eq!(run(&d, "Bb").italic, Some(true));
    assert_eq!(run(&d, "Cc").font.as_deref(), Some("Courier New"));
    assert_eq!(run(&d, "Dd").font.as_deref(), Some("Arial"), "the later font word wins");
    assert_eq!(run(&d, "Ee").font.as_deref(), Some("Courier New"), "the later font word wins");
}

#[test]
fn after_rtlch_the_a_words_stay_complex_script_only() {
    let d = open(r"\pard{\rtlch\fcs1\afs40\ltrch\fcs0 Kk}{\fs20\rtlch\fcs1\afs40\ltrch\fcs0 Ll}{\fs20\ltrch\fcs0\afs40 Mm}\par");
    assert_eq!(run(&d, "Kk").size, Some(12.0));
    assert_eq!(run(&d, "Kk").size_cs, Some(20.0));
    assert_eq!(run(&d, "Ll").size, Some(10.0));
    assert_eq!(run(&d, "Mm").size, Some(20.0));
}
