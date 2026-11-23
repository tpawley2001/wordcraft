//! Word 6.0/95 paragraph numbering (`{\*\pn …}`, RTF 1.9.1): the ordinal and word number formats
//! (`\pnord`, `\pncard`, `\pnordt`) and the label's own formatting and alignment. Expected labels
//! and level properties measured in Microsoft 365 Word (its PDF and its saved numbering part).

use super::*;
use wordcraft_doc::Document;
use wordcraft_doc::numbering::{Counters, Level};
use wordcraft_doc::props::{Align, Rgb, TextColor, Underline};
use wordcraft_doc::section::NumFormat;

const HEAD: &str = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Times New Roman;}}{\colortbl;\red255\green0\blue0;}";

fn list(words: &str, a: &str, b: &str) -> String {
    let item = |t: &str| format!(r"\pard{{\*\pn\pnlvlbody{words}\pnstart1{{\pntxta .}}}}\fi-360\li720 {t}\par");
    format!("{}{}", item(a), item(b))
}

fn open(body: &str) -> Document {
    import(format!("{HEAD}{body}}}").as_bytes()).unwrap()
}

/// (text, label, level) of each numbered paragraph, in order.
fn labelled(d: &Document) -> Vec<(String, String, Level)> {
    let mut counters = Counters::default();
    doc_paras(d)
        .into_iter()
        .filter_map(|p| {
            let n = p.props.numbering.filter(|n| n.num != 0)?;
            let (label, level) = counters.next_label(&d.numbering, n.num, n.level)?;
            Some((p.plain_text(), label, level))
        })
        .collect()
}

fn labels_of(d: &Document) -> Vec<String> {
    labelled(d).into_iter().map(|(_, l, _)| l).collect()
}

#[test]
fn pnord_numbers_1st_2nd() {
    let d = open(&list(r"\pnord", "Ord one", "Ord two"));
    assert_eq!(labels_of(&d), ["1st.", "2nd."]);
    assert_eq!(labelled(&d)[0].2.format, NumFormat::Ordinal);
}

#[test]
fn pncard_numbers_one_two() {
    let d = open(&list(r"\pncard", "Card one", "Card two"));
    assert_eq!(labels_of(&d), ["One.", "Two."]);
    assert_eq!(labelled(&d)[0].2.format, NumFormat::CardinalText);
}

#[test]
fn pnordt_numbers_first_second() {
    let d = open(&list(r"\pnordt", "Ordt one", "Ordt two"));
    assert_eq!(labels_of(&d), ["First.", "Second."]);
    assert_eq!(labelled(&d)[0].2.format, NumFormat::OrdinalText);
}

#[test]
fn three_lists_in_a_row_keep_their_own_formats() {
    let body = format!(
        r"{}\pard Break\par {}\pard Break\par {}",
        list(r"\pnord", "a", "b"),
        list(r"\pncard", "c", "d"),
        list(r"\pnordt", "e", "f")
    );
    let d = open(&body);
    assert_eq!(labels_of(&d), ["1st.", "2nd.", "One.", "Two.", "First.", "Second."]);
}

#[test]
fn the_label_keeps_its_colour_size_underline_and_alignment() {
    let d = open(&list(r"\pndec\pnul\pnfs28\pncf1\pnqr", "Fmt one", "Fmt two"));
    let got = labelled(&d);
    assert_eq!(got.iter().map(|(_, l, _)| l.as_str()).collect::<Vec<_>>(), ["1.", "2."]);
    let level = &got[0].2;
    assert_eq!(level.align, Align::Right);
    assert_eq!(level.chr.size, Some(14.0));
    assert_eq!(level.chr.color, Some(TextColor::Rgb(Rgb(255, 0, 0))));
    assert_eq!(level.chr.underline, Some(Underline::Single));
    // The paragraphs' own text is unchanged.
    assert_eq!(got[0].0, "Fmt one");
}

#[test]
fn centred_capital_and_struck_labels() {
    let d = open(&list(r"\pnucltr\pnqc\pncaps\pnstrike", "x", "y"));
    let got = labelled(&d);
    assert_eq!(got.iter().map(|(_, l, _)| l.as_str()).collect::<Vec<_>>(), ["A.", "B."]);
    let level = &got[0].2;
    assert_eq!(level.align, Align::Center);
    assert_eq!(level.chr.caps, Some(true));
    assert_eq!(level.chr.strike, Some(true));
}

#[test]
fn pnscaps_and_pnul0() {
    let d = open(&list(r"\pndec\pnscaps\pnul\pnul0", "x", "y"));
    let level = &labelled(&d)[0].2;
    assert_eq!(level.chr.small_caps, Some(true));
    assert!(matches!(level.chr.underline, None | Some(Underline::None)), "{:?}", level.chr.underline);
}

#[test]
fn formats_and_label_formatting_survive_export() {
    let d = open(&list(r"\pnordt\pnfs28\pncf1\pnqr", "x", "y"));
    let back = import(export(&d).as_bytes()).unwrap();
    let got = labelled(&back);
    assert_eq!(got.iter().map(|(_, l, _)| l.as_str()).collect::<Vec<_>>(), ["First.", "Second."]);
    let level = &got[0].2;
    assert_eq!(level.align, Align::Right);
    assert_eq!(level.chr.size, Some(14.0));
    assert_eq!(level.chr.color, Some(TextColor::Rgb(Rgb(255, 0, 0))));
}
