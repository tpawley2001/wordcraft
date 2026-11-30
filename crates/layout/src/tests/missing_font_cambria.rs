//! Cambria drawn with a substitute (its metric twin Caladea where installed, a bundled face here)
//! keeps the advances Word gives Cambria (`wordcraft_fonts::word_widths::missing_font_advance`),
//! not the drawn face's: Caladea's lowercase letters are narrower than Cambria's, so its lines
//! held more characters than Word's (Microsoft 365 Word, 2026-11-29).

use std::sync::Arc;

use wordcraft_doc::{CharProps, Document, Paragraph, para_block};

use crate::para::ParaLayout;
use crate::{LayoutCache, LayoutOptions, Placed, layout};

/// `text` in Cambria at `size` points, kerning off, in a column `column` points wide.
fn lay_out(text: &str, size: f32, column: f32) -> Arc<ParaLayout> {
    crate::test_fonts();
    let chr = CharProps { font: Some("Cambria".into()), size: Some(size), ..Default::default() };
    let mut p = Paragraph::with_text(text, chr);
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    d.last_section.page_w = d.last_section.margin_left + d.last_section.margin_right + column;
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    l.pages.iter().flat_map(|p| &p.items).find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap()
}

#[test]
fn a_long_cambria_word_breaks_where_word_breaks_it() {
    crate::test_fonts();
    if !wordcraft_fonts::word::resolve("Cambria", false, false).substituted {
        eprintln!("skipped: Cambria is installed here");
        return;
    }
    // A4 with 1800 tw side margins: 415.3 pt of text. Word's first lines hold 71 and 69 characters.
    let text = "qwertyuiopasdfghjklzxcvbnm".repeat(8);
    let pl = lay_out(&text, 12.0, 415.3);
    let counts: Vec<usize> = pl.lines.iter().map(|l| l.c1 - l.c0).collect();
    assert_eq!(counts.get(..2), Some(&[71, 69][..]), "lines hold {counts:?}");
}
