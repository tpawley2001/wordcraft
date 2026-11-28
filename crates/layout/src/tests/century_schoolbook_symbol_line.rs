//! A Symbol bullet on a line of missing Century Schoolbook 12 pt keeps Word's line: Word's PDF
//! has such lines 14.70 pt apart (Century Schoolbook alone: 14.43 pt). Before the fix the
//! substitute's own ascent/descent split made them 15.22 pt apart.

use crate::{Document, LayoutCache, LayoutOptions, Placed, layout};
use wordcraft_doc::props::LineSpacing;

/// The distances between the tops of three single-spaced paragraphs, each a Symbol bullet run
/// (when `bullet`) followed by a tab and Century Schoolbook text, all 12 pt.
fn pitches(bullet: bool) -> Vec<f32> {
    let text_props = wordcraft_doc::CharProps { font: Some("Century Schoolbook".into()), size: Some(12.0), ..Default::default() };
    let sym_props = wordcraft_doc::CharProps { font: Some("Symbol".into()), size: Some(12.0), ..Default::default() };
    let mut d = Document::new();
    d.body = ["First line of text.", "Second line of text.", "Third line of text."]
        .iter()
        .map(|t| {
            let mut p = wordcraft_doc::Paragraph::with_text(&format!("\t{t}"), text_props.clone());
            if bullet {
                let b = "\u{F0B7}";
                p.text.insert_str(0, b);
                p.runs.insert(0, wordcraft_doc::Run { len: b.len(), props: sym_props.clone() });
            }
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
            wordcraft_doc::para_block(p)
        })
        .collect();
    let mut c = LayoutCache::new();
    let l = layout(&d, &mut c, &LayoutOptions::default());
    let tops: Vec<f32> =
        l.pages.iter().flat_map(|p| &p.items).filter_map(|it| if let Placed::Lines { y, .. } = it { Some(*y) } else { None }).collect();
    assert_eq!(tops.len(), 3, "{tops:?}");
    tops.windows(2).map(|w| w[1] - w[0]).collect()
}

fn missing() -> bool {
    wordcraft_fonts::word::resolve("Century Schoolbook", false, false).substituted
}

#[test]
fn a_symbol_bullet_does_not_make_a_century_schoolbook_line_taller_than_in_word() {
    crate::test_fonts();
    if !missing() {
        return;
    }
    for pitch in pitches(true) {
        assert!((pitch - 14.70).abs() <= 0.06, "{pitch} (Word 14.70)");
    }
}

#[test]
fn century_schoolbook_alone_keeps_words_line() {
    crate::test_fonts();
    if !missing() {
        return;
    }
    for pitch in pitches(false) {
        assert!((pitch - 14.43).abs() <= 0.05, "{pitch} (Word 14.43)");
    }
}
