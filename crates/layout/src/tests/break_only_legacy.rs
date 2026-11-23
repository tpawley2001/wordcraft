//! A paragraph holding only a page break at the bottom of a full page, before Word 2013 layout.
//! #3198 measured in compatibility mode 15 that such a paragraph moves to the next page when its
//! mark doesn't fit, leaving a blank page. Word 97-2003 documents (compatibility mode below 15)
//! keep it on the full page instead: Microsoft 365 Word's PDFs of such files show no blank page.
//! Exact line heights, so no font metrics are assumed. Invented text only.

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
fn before_word_2013_layout_a_break_only_paragraph_stays_on_the_full_page() {
    for mode in [11, 12, 14] {
        assert_eq!(lay(&doc(mode, &ONLY)).pages.len(), 2, "compatibility mode {mode}: no blank page");
    }
}

#[test]
fn in_word_2013_layout_a_break_only_paragraph_still_moves() {
    assert_eq!(lay(&doc(15, &ONLY)).pages.len(), 3, "compatibility mode 15 (#3198)");
}

#[test]
fn a_break_with_text_after_it_stays_in_every_mode() {
    for mode in [11, 14, 15] {
        assert_eq!(lay(&doc(mode, &["\u{000C}After"])).pages.len(), 2, "compatibility mode {mode}");
    }
}
