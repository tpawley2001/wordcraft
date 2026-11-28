//! The information group's text properties (`\title`, `\author`, `\subject`, `\company`…) with
//! nested groups inside them: a nested group only changes formatting, so its text belongs to the
//! property, which is kept whole when the property's own group closes.

use super::*;
use wordcraft_doc::{Document, StoryRef};

fn doc(info: &str) -> Document {
    let rtf = format!(r"{{\rtf1\ansi\ansicpg1252\uc1\deff0{{\fonttbl{{\f0 Arial;}}}}{{\info{info}}}\pard x\par}}");
    import(rtf.as_bytes()).unwrap()
}

#[test]
fn a_nested_group_keeps_the_whole_title() {
    let d = doc(r"{\title Alpha {\b Beta} Gamma}");
    assert_eq!(d.core.title, "Alpha Beta Gamma");
}

#[test]
fn text_in_a_nested_group_at_the_end_is_kept() {
    let d = doc(r"{\author Ann {\i Lee}}");
    assert_eq!(d.core.creator, "Ann Lee");
}

#[test]
fn escapes_after_a_nested_group_decode() {
    // 荤? is the euro sign with a one-character fallback; \'e9 is é in code page 1252.
    let euro = format!(r"\u{}?", 8364);
    let d = doc(&format!(r"{{\title Price {{\b ten}} {euro} end}}{{\subject Caf{{\i \'e9}} au lait}}"));
    assert_eq!(d.core.title, "Price ten € end");
    assert_eq!(d.core.subject, "Café au lait");
}

#[test]
fn every_text_property_keeps_nested_text() {
    let d = doc(concat!(
        r"{\keywords one {\b two}}{\doccomm a {\i b} c}{\operator Op {\b Er}}",
        r"{\category Cat {\b X}}{\manager Man {\b Y}}{\company Co {\b Z} Ltd}",
    ));
    assert_eq!(d.core.keywords, "one two");
    assert_eq!(d.core.description, "a b c");
    assert_eq!(d.core.last_modified_by, "Op Er");
    assert_eq!(d.core.category, "Cat X");
    let rtf = export(&d);
    assert!(rtf.contains("Man Y"), "{rtf}");
    assert!(rtf.contains("Co Z Ltd"), "{rtf}");
}

#[test]
fn nested_property_text_stays_out_of_the_body_and_survives_a_round_trip() {
    let d = doc(r"{\title Alpha {\b Beta} Gamma}{\author Ann {\i Lee}}");
    assert_eq!(d.plain_text(StoryRef::Body).trim(), "x");
    let back = import(export(&d).as_bytes()).unwrap();
    assert_eq!(back.core.title, "Alpha Beta Gamma");
    assert_eq!(back.core.creator, "Ann Lee");
}
