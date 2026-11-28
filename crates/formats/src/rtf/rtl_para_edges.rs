//! Right-to-left paragraph direction (`\rtlpar`, `\ltrpar`; RTF 1.9.1 "Paragraph Formatting
//! Properties"): read into the paragraph's and the style's `bidi` flag, reset by `\pard`, and
//! written back.

use super::*;
use wordcraft_doc::Document;

fn open(stylesheet: &str, body: &str) -> Document {
    let rtf = format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Arial;}}}}{{\stylesheet{{\s0 Normal;}}{stylesheet}}}{body}}}");
    import(rtf.as_bytes()).unwrap()
}

fn directions(d: &Document) -> Vec<bool> {
    d.body.iter().filter_map(|b| if let wordcraft_doc::Block::Para(p) = &**b { Some(p.props.bidi.unwrap_or(false)) } else { None }).collect()
}

const BODY: &str = r"\pard\rtlpar\qr\f0 abc\par\pard def\par\pard\rtlpar ghi\ltrpar\par\pard\ltrpar\rtlpar jkl\par";

#[test]
fn rtlpar_makes_the_paragraph_right_to_left_and_pard_resets_it() {
    let d = open("", BODY);
    // The later of \rtlpar / \ltrpar wins; \pard goes back to left-to-right.
    assert_eq!(directions(&d), vec![true, false, false, true]);
}

#[test]
fn a_right_to_left_paragraph_keeps_its_alignment() {
    let d = open("", BODY);
    let first = d.body.iter().find_map(|b| if let wordcraft_doc::Block::Para(p) = &**b { Some(p) } else { None }).unwrap();
    assert_eq!(first.props.align, Some(wordcraft_doc::props::Align::Right));
}

#[test]
fn a_style_takes_its_direction_from_the_stylesheet() {
    let d = open(r"{\s15 \rtlpar Arabic;}{\s16 \ltrpar Latin;}", r"\pard\s15 x\par");
    assert_eq!(d.styles.get("Arabic").and_then(|s| s.para.bidi), Some(true));
    assert_ne!(d.styles.get("Latin").and_then(|s| s.para.bidi), Some(true));
}

#[test]
fn right_to_left_paragraphs_survive_export_and_import() {
    let d = open(r"{\s15 \rtlpar Arabic;}", BODY);
    let rtf = export(&d);
    assert!(rtf.contains(r"\rtlpar"), "{rtf}");
    let back = import(rtf.as_bytes()).unwrap();
    assert_eq!(directions(&back), vec![true, false, false, true]);
    assert_eq!(back.styles.get("Arabic").and_then(|s| s.para.bidi), Some(true));
}

#[test]
fn left_to_right_documents_write_no_rtlpar() {
    let d = open("", r"\pard a\par\pard\ltrpar b\par");
    assert!(!export(&d).contains(r"\rtlpar"));
}
