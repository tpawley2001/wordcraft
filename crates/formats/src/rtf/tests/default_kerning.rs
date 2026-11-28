//! RTF has no kerning unless the file asks for it (`\kerningN`, RTF 1.9.1: kerning at N half-points
//! and above; `\kerning0` off). The imported document's default character properties carry no
//! kerning; new documents keep their own 1 pt default (measured in Word: an RTF with no `\kerning`
//! sets "THAT AFFECT" with a 0.25 em space and "AVATAR" unkerned).

use super::*;
use wordcraft_doc::Document;
use wordcraft_doc::props::CharProps;
use wordcraft_doc::styles::StyleSheet;

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap()
}

/// The properties of the run holding `needle` in paragraph 0.
fn run(d: &Document, needle: &str) -> CharProps {
    let p = d.body[0].as_para().unwrap();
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

#[test]
fn an_rtf_document_has_no_default_kerning() {
    let d = open(r"\pard\fs40 THAT AFFECT AVATAR\par");
    assert_eq!(d.styles.default_chr.kern, None);
    let r = d.styles.resolve_char(None, &run(&d, "AVATAR"));
    assert!(!r.kerned(), "no \\kerning: not kerned (kern {})", r.kern);
}

#[test]
fn kerning0_turns_kerning_off_and_kerning_n_on() {
    let d = open(r"\pard\fs40{\kerning0 off}{\kerning28 on}{\kerning48 small}\par");
    assert!(!d.styles.resolve_char(None, &run(&d, "off")).kerned());
    assert!(d.styles.resolve_char(None, &run(&d, "on")).kerned(), "20 pt text, kerning from 14 pt");
    assert!(!d.styles.resolve_char(None, &run(&d, "small")).kerned(), "20 pt text, kerning from 24 pt");
}

#[test]
fn new_documents_keep_their_one_point_kerning() {
    assert_eq!(StyleSheet::builtin().default_chr.kern, Some(1.0));
}
