//! "Suppress extra line spacing at top of page" (`Settings::suppress_top_spacing`; .docx
//! `w:suppressTopSpacing`, RTF `\sprstsp`, .doc `Copts60.fSuppressTopSpacing`) moves the first line
//! of every page up. Measured in Microsoft 365 Word (12 and 18 pt Times New Roman, one line per
//! paragraph): an At least H line moves up by H - 9.6 pt, an Exactly H line by 0.8 H - 9.6 pt, and
//! the next line follows it at the usual distance; multiple spacing is unchanged.

use crate::{Document, LayoutCache, LayoutOptions, Placed, layout};
use wordcraft_doc::props::LineSpacing;

/// The baselines of `count` one-line 12 pt paragraphs spaced `spacing`, page by page.
fn baselines(flag: bool, spacing: LineSpacing, count: usize) -> Vec<Vec<f32>> {
    let chr = wordcraft_doc::CharProps { font: Some("Times New Roman".into()), size: Some(12.0), ..Default::default() };
    let mut d = Document::new();
    d.settings.suppress_top_spacing = flag;
    d.body = (0..count)
        .map(|i| {
            let mut p = wordcraft_doc::Paragraph::with_text(&format!("Line {i}"), chr.clone());
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(spacing);
            wordcraft_doc::para_block(p)
        })
        .collect();
    let mut c = LayoutCache::new();
    let l = layout(&d, &mut c, &LayoutOptions::default());
    l.pages
        .iter()
        .map(|pg| {
            pg.items
                .iter()
                .filter_map(|it| match it {
                    Placed::Lines { para, l0, l1, y, .. } => {
                        let first = para.lines.get(*l0)?;
                        let line = para.lines.get(*l1 - 1)?;
                        Some(y + (line.baseline - first.top))
                    }
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// The first line's baseline moves up by `shift` with the flag, and the second line stays `pitch`
/// below it.
fn assert_shift(spacing: LineSpacing, shift: f32, pitch: f32) {
    let (off, on) = (baselines(false, spacing, 3), baselines(true, spacing, 3));
    let (off, on) = (&off[0], &on[0]);
    assert!((off[0] - on[0] - shift).abs() <= 0.05, "{spacing:?}: {off:?} vs {on:?}");
    assert!((on[1] - on[0] - pitch).abs() <= 0.05, "{spacing:?}: {on:?}");
    assert!((off[1] - off[0] - pitch).abs() <= 0.05, "{spacing:?}: {off:?}");
}

#[test]
fn at_least_24_moves_up_14_4() {
    assert_shift(LineSpacing::AtLeast(24.0), 14.4, 24.0);
}

#[test]
fn at_least_36_moves_up_26_4() {
    assert_shift(LineSpacing::AtLeast(36.0), 26.4, 36.0);
}

#[test]
fn exactly_24_moves_up_9_6() {
    assert_shift(LineSpacing::Exactly(24.0), 9.6, 24.0);
}

#[test]
fn exactly_18_moves_up_4_8() {
    assert_shift(LineSpacing::Exactly(18.0), 4.8, 18.0);
}

#[test]
fn double_spacing_does_not_move() {
    let (off, on) = (baselines(false, LineSpacing::Multiple(2.0), 3), baselines(true, LineSpacing::Multiple(2.0), 3));
    for (a, b) in off[0].iter().zip(&on[0]) {
        assert!((a - b).abs() <= 0.05, "{off:?} vs {on:?}");
    }
}

#[test]
fn every_page_first_line_moves_up() {
    let spacing = LineSpacing::AtLeast(24.0);
    let (off, on) = (baselines(false, spacing, 60), baselines(true, spacing, 60));
    assert!(off.len() >= 2 && on.len() >= 2, "{off:?} {on:?}");
    for page in 0..2 {
        let (a, b) = (&off[page], &on[page]);
        assert!((a[0] - b[0] - 14.4).abs() <= 0.05, "page {page}: {a:?} vs {b:?}");
        assert!((b[1] - b[0] - 24.0).abs() <= 0.05, "page {page}: {b:?}");
    }
}

#[test]
fn a_page_holds_more_lines() {
    // 648 pt of body: 25 lines 25 pt apart, and a 26th once the first moves up by 15.4 pt.
    let spacing = LineSpacing::AtLeast(25.0);
    let (off, on) = (baselines(false, spacing, 60), baselines(true, spacing, 60));
    assert!(on[0].len() > off[0].len(), "{} vs {} lines on page 1", on[0].len(), off[0].len());
}
