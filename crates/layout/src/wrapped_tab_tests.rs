//! A tab whose text doesn't fit goes to the next line with that text and takes the first stop
//! there (#2531).

use super::*;
use wordcraft_doc::Pos;
use wordcraft_doc::props::{TabAlign, TabStop};

/// Measured in Microsoft 365 Word (RTF, stops at 108 and 431.25 pt, right indent 16.7 pt): one
/// long word after the tab moves to line 2 with the tab too, and starts at the first stop there
/// rather than at the margin.
#[test]
fn a_mid_line_tab_before_one_long_word_takes_the_first_stop() {
    let mut d = Document::from_text("PrefixPrefixPrefixPrefixPrefixPrefix\tSyntheticgreetingSyntheticgreeting\nNext");
    d.format_paragraphs(&Pos::body(0, 0), &Pos::body(0, 0), &|p| {
        p.indent_right = Some(16.7);
        p.tabs = Some(vec![
            TabStop { pos: 108.0, align: TabAlign::Left, leader: Default::default() },
            TabStop { pos: 431.25, align: TabAlign::Left, leader: Default::default() },
        ])
    })
    .unwrap();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let (prefix, word, next) = (l.caret(&Pos::body(0, 0)).unwrap(), l.caret(&Pos::body(0, 37)).unwrap(), l.caret(&Pos::body(1, 0)).unwrap());
    assert!(word.top > prefix.top + 1.0, "the word wraps to line 2");
    assert!((word.x - 180.0).abs() < 0.5, "the word starts at the first stop: {}", word.x);
    assert!(next.top > word.top + 1.0 && (next.x - 72.0).abs() < 0.01, "the next paragraph starts at the margin");
}
