//! A list level's start number (`\levelstartatN`, RTF 1.9.1 "List table"): the first item of the
//! level shows it, as in Word (a `\levelstartat3` list opens 3., 4., ...; `\levelstartat0` opens 0.),
//! and a save writes it back.

use super::*;
use wordcraft_doc::numbering::Counters;

/// A document with list `\ls1`: level 0 has `l0` words and level text `\'02\'00.`, level 1 has `l1`
/// words and level text `\'02\'01)`; then `body`.
fn rtf(l0: &str, l1: &str, body: &str) -> String {
    format!(
        "{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0\\froman Times New Roman;}}}}\
{{\\*\\listtable{{\\list\\listtemplateid1\
{{\\listlevel{l0}\\levelfollow0{{\\leveltext\\'02\\'00.;}}{{\\levelnumbers\\'01;}}\\fi-360\\li720}}\
{{\\listlevel{l1}\\levelfollow0{{\\leveltext\\'02\\'01);}}{{\\levelnumbers\\'01;}}\\fi-360\\li1440}}\
\\listid5}}}}\
{{\\*\\listoverridetable{{\\listoverride\\listid5\\listoverridecount0\\ls1}}}}\n{body}}}"
    )
}

fn item(level: u8, text: &str) -> String {
    format!("\\pard\\plain\\ls1\\ilvl{level}\\f0\\fs24 {text}\\par\n")
}

/// The labels of the document's list paragraphs, in order.
fn labels(doc: &Document) -> Vec<String> {
    let mut c = Counters::default();
    doc_paras(doc)
        .into_iter()
        .filter_map(|p| p.props.numbering.filter(|n| n.num != 0))
        .map(|n| c.next_label(&doc.numbering, n.num, n.level).expect("a label").0)
        .collect()
}

fn three(l0: &str) -> String {
    rtf(l0, "\\levelnfc0\\levelstartat1", &[item(0, "a"), item(0, "b"), item(0, "c")].concat())
}

#[test]
fn a_level_starts_at_its_levelstartat() {
    let doc = import(three("\\levelnfc0\\levelstartat3").as_bytes()).unwrap();
    assert_eq!(labels(&doc), ["3.", "4.", "5."]);
}

#[test]
fn levelstartat0_starts_at_zero() {
    let doc = import(rtf("\\levelnfc0\\levelstartat0", "\\levelnfc0\\levelstartat1", &[item(0, "a"), item(0, "b")].concat()).as_bytes()).unwrap();
    assert_eq!(labels(&doc), ["0.", "1."]);
}

#[test]
fn no_levelstartat_starts_at_one() {
    let doc = import(three("\\levelnfc0").as_bytes()).unwrap();
    assert_eq!(labels(&doc), ["1.", "2.", "3."]);
}

#[test]
fn a_lower_level_starts_at_its_own_levelstartat() {
    let body = [item(0, "a"), item(1, "b"), item(1, "c")].concat();
    let doc = import(rtf("\\levelnfc0\\levelstartat1", "\\levelnfc0\\levelstartat5", &body).as_bytes()).unwrap();
    assert_eq!(labels(&doc), ["1.", "5)", "6)"]);
}

#[test]
fn a_lettered_level_starts_at_its_letter() {
    let doc = import(three("\\levelnfc4\\levelstartat3").as_bytes()).unwrap();
    assert_eq!(labels(&doc), ["c.", "d.", "e."]);
}

#[test]
fn a_huge_levelstartat_is_held_in_range() {
    let doc = import(rtf("\\levelnfc0\\levelstartat99999", "\\levelnfc0", &item(0, "a")).as_bytes()).unwrap();
    assert_eq!(labels(&doc), ["32767."]);
}

#[test]
fn the_start_survives_a_save() {
    let doc = import(three("\\levelnfc0\\levelstartat3").as_bytes()).unwrap();
    let out = export(&doc);
    assert!(out.contains("\\levelstartat3"), "the writer keeps the start: {out}");
    let again = import(out.as_bytes()).unwrap();
    assert_eq!(labels(&again), ["3.", "4.", "5."]);
}

// Synthetic r3/r4 paragraphs from the task's measured formatting, without compatibility words.
#[test]
fn numbering_tabs_prefer_custom_stops_by_default() {
    for tabs in [r"\tx1800", ""] {
        let body = format!(r"\pard\plain\ls1\ilvl0{tabs}\fi-360\li1080\f0\fs20 Body\par");
        let doc = import(rtf(r"\levelnfc4\levelstartat1", "", &body).as_bytes()).unwrap();
        assert!(doc.settings.dont_use_indent_as_numbering_tab);
        let p = doc_paras(&doc).into_iter().find(|p| p.props.numbering.is_some()).unwrap();
        assert_eq!(p.props.tabs.as_ref().is_some_and(|ts| ts.iter().any(|t| (t.pos - 90.0).abs() < 0.01)), !tabs.is_empty());
    }
}
