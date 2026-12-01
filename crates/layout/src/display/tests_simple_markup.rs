//! Display for Review › Simple Markup: a red bar beside each line holding a tracked change, and
//! none beside a line without one.

use super::*;
use crate::{LayoutCache, LayoutOptions};
use wordcraft_doc::Pos;

#[test]
fn simple_markup_bars_only_changed_lines() {
    crate::test_fonts();
    let mut doc = Document::from_text("Changed line\nPlain line");
    doc.revisions.push(wordcraft_doc::Revision {
        kind: wordcraft_doc::RevisionKind::Insert,
        author: "Ana".into(),
        date: String::new(),
        move_name: None,
        date_utc: None,
    });
    doc.format_range(&Pos::body(0, 0), &Pos::body(0, 7), &|c| c.ins = Some(0)).unwrap();
    let layout = crate::layout(&doc, &mut LayoutCache::new(), &LayoutOptions { hide_deleted: true, ..Default::default() });
    let page = &layout.pages[0];
    let bars = |opts: &DisplayOptions| -> Vec<(f32, f32)> {
        page_display(&doc, page, opts)
            .into_iter()
            .filter_map(|d| match d {
                Draw::Line { y0, y1, color, .. } if color == SIMPLE_MARKUP_BAR => Some((y0.min(y1), y0.max(y1))),
                _ => None,
            })
            .collect()
    };
    let simple = bars(&DisplayOptions { markup: false, simple_markup: true, ..Default::default() });
    let top = |para| layout.caret(&Pos::body(para, 0)).expect("the line is laid out").top;
    assert_eq!(simple.len(), 1, "one bar, beside the changed line: {simple:?}");
    let (y0, y1) = simple[0];
    assert!(y0 <= top(0) + 1.0 && y1 <= top(1) + 0.5, "the bar is beside the first line, not the second: {simple:?}");
    assert!(y1 > y0, "the bar has height");
    // No Markup draws no bar.
    assert!(bars(&DisplayOptions { markup: false, ..Default::default() }).is_empty());
}
