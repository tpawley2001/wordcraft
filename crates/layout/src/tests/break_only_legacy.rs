//! A paragraph holding only a page break at the bottom of a full page. #3198 measured in
//! compatibility mode 15 that such a paragraph moves to the next page when its mark doesn't fit,
//! leaving a blank page. Measured in Microsoft 365 Word: below mode 15 it stays on the full page
//! exactly when "Split apart page break and paragraph mark" (`w:splitPgBreakAndParaMark`) is on,
//! in every mode from 11 to 14; with the option off it moves in mode 11 too, and from mode 15
//! Word ignores the option. Exact line heights, so no font metrics are assumed. Invented text only.

use crate::*;
use wordcraft_doc::ParaProps;
use wordcraft_doc::props::LineSpacing;

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

/// Twenty exact 24 pt lines, then `tail`, with 10 pt of body left under the twentieth line.
fn doc(compat_mode: u32, tail: &[&str]) -> Document {
    doc_split(compat_mode, false, tail)
}

/// [`doc`] with `w:splitPgBreakAndParaMark` set to `split`.
fn doc_split(compat_mode: u32, split: bool, tail: &[&str]) -> Document {
    let chr = wordcraft_doc::CharProps { font: Some("Source Sans 3".into()), size: Some(12.0), ..Default::default() };
    let para = |text: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(text, chr.clone());
        p.mark = chr.clone();
        p.props = ParaProps { line_spacing: Some(LineSpacing::Exactly(24.0)), space_before: Some(0.0), space_after: Some(0.0), ..Default::default() };
        wordcraft_doc::para_block(p)
    };
    let mut d = Document::new();
    d.settings.compat_mode = compat_mode;
    d.settings.split_pg_break_and_para_mark = split;
    d.body = (0..20).map(|i| para(&format!("Line {i}"))).chain(tail.iter().map(|t| para(t))).collect();
    d.last_section.margin_bottom = d.last_section.page_h - d.last_section.margin_top - 20.0 * 24.0 - 10.0;
    d
}

const ONLY: [&str; 2] = ["\u{000C}", "After"];

#[test]
fn with_split_page_break_and_mark_a_break_only_paragraph_stays_below_mode_15() {
    for mode in [11, 12, 14] {
        assert_eq!(lay(&doc_split(mode, true, &ONLY)).pages.len(), 2, "mode {mode}, option on: no blank page, as in Word");
    }
}

#[test]
fn without_the_option_a_break_only_paragraph_moves_in_every_mode() {
    for mode in [11, 12, 14, 15] {
        assert_eq!(lay(&doc_split(mode, false, &ONLY)).pages.len(), 3, "mode {mode}, option off: blank page, as in Word");
    }
}

#[test]
fn from_mode_15_the_option_is_ignored() {
    assert_eq!(lay(&doc_split(15, true, &ONLY)).pages.len(), 3, "mode 15, option on: blank page, as in Word (#3198)");
}

#[test]
fn a_break_with_text_after_it_stays_in_every_mode() {
    for mode in [11, 14, 15] {
        assert_eq!(lay(&doc(mode, &["\u{000C}After"])).pages.len(), 2, "compatibility mode {mode}");
    }
}
