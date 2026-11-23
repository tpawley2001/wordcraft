//! A paragraph holding only a page break at the bottom of a full page. #3198 measured in
//! compatibility mode 15 that such a paragraph moves to the next page when its mark doesn't fit,
//! leaving a blank page. Measured in Microsoft 365 Word: it does the same in mode 12 (a .docx with
//! mode 12 or with no mode at all), and only Word 2003 layout (mode 11: Word 97-2003 files, RTF)
//! keeps it on the full page. Exact line heights, so no font metrics are assumed. Invented text only.

use crate::*;
use wordcraft_doc::ParaProps;
use wordcraft_doc::props::LineSpacing;

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

/// Twenty exact 24 pt lines, then `tail`, with 10 pt of body left under the twentieth line.
fn doc(compat_mode: u32, tail: &[&str]) -> Document {
    let chr = wordcraft_doc::CharProps { font: Some("Source Sans 3".into()), size: Some(12.0), ..Default::default() };
    let para = |text: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(text, chr.clone());
        p.mark = chr.clone();
        p.props = ParaProps { line_spacing: Some(LineSpacing::Exactly(24.0)), space_before: Some(0.0), space_after: Some(0.0), ..Default::default() };
        wordcraft_doc::para_block(p)
    };
    let mut d = Document::new();
    d.settings.compat_mode = compat_mode;
    d.body = (0..20).map(|i| para(&format!("Line {i}"))).chain(tail.iter().map(|t| para(t))).collect();
    d.last_section.margin_bottom = d.last_section.page_h - d.last_section.margin_top - 20.0 * 24.0 - 10.0;
    d
}

const ONLY: [&str; 2] = ["\u{000C}", "After"];

#[test]
fn in_word_2003_layout_a_break_only_paragraph_stays_on_the_full_page() {
    for mode in [9, 10, 11] {
        assert_eq!(lay(&doc(mode, &ONLY)).pages.len(), 2, "compatibility mode {mode}: no blank page");
    }
}

#[test]
fn from_word_2007_layout_on_a_break_only_paragraph_moves() {
    for mode in [12, 14, 15] {
        assert_eq!(lay(&doc(mode, &ONLY)).pages.len(), 3, "compatibility mode {mode}: blank page, as in Word");
    }
}

#[test]
fn a_break_with_text_after_it_stays_in_every_mode() {
    for mode in [11, 14, 15] {
        assert_eq!(lay(&doc(mode, &["\u{000C}After"])).pages.len(), 2, "compatibility mode {mode}");
    }
}
