//! A table row taller than a page with turned cell text (ECMA-376 §17.4.72 `w:textDirection`) splits
//! from the page it starts on, its turned text kept in the part on that page (from
//! storytold/wordcraft#7182).

use std::sync::Arc;

use super::{lay, turned_table};
use crate::Placed;
use wordcraft_doc::Block;
use wordcraft_doc::props::TextDirection;

/// A row taller than a page, of upright lines beside a turned caption, splits from the page it
/// starts on, and the caption stays in the part on that page, its lines as long as that part is
/// tall (Word for Windows: 70 lines beside a short `btLr` caption take 2 pages, the caption at
/// the bottom of the first part, none in the second). WordCraft moved the turned text on whole, like a picture,
/// and being as long as the whole row it never fitted: the row was pushed on page after page.
#[test]
fn a_split_row_keeps_its_turned_text_in_the_part_on_the_page() {
    crate::test_fonts();
    for dir in [TextDirection::Up, TextDirection::Down] {
        let mut d = turned_table(dir, "Side caption", None);
        if let Some(Block::Table(t)) = d.body.get_mut(1).map(Arc::make_mut) {
            t.rows[0].cells[0].blocks =
                (1..=70).map(|i| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(&format!("entry {i}"), Default::default()))).collect();
        }
        let l = lay(&d);
        assert_eq!(l.pages.len(), 2, "{dir:?}: split from the first page");
        let cell = |p: usize| {
            l.pages[p].items.iter().find_map(|i| if let Placed::Cell { rect, cell: 1, clip, .. } = i { Some((*rect, *clip)) } else { None })
        };
        let turned =
            |p: usize| l.pages[p].items.iter().filter(|it| matches!(it, Placed::Lines { path, .. } if path.0 == [1, 0, 1, 0])).collect::<Vec<_>>();
        let (part, clip) = cell(0).expect("the row starts on the first page");
        assert!(clip);
        let lines = turned(0);
        assert_eq!(lines.len(), 1, "{dir:?}: the caption on the first page");
        let b = lines[0].turned_bounds().unwrap();
        // Its lines run the part's height, not the whole row's.
        assert!(b.y >= part.y - 0.5 && b.bottom() <= part.bottom() + 0.5, "{dir:?}: inside the part on the page: {b:?} in {part:?}");
        assert!(b.h > part.h - 4.0, "{dir:?}: as long as the part is tall: {b:?} in {part:?}");
        // Drawn where it was among the row's items (a cell's area comes after its content): after
        // the cell before it, before its own cell's borders and area and the next cell.
        let at = |f: &dyn Fn(&Placed) -> bool| l.pages[0].items.iter().position(f).unwrap();
        let text = at(&|i| matches!(i, Placed::Lines { path, .. } if path.0 == [1, 0, 1, 0]));
        assert!(at(&|i| matches!(i, Placed::Cell { cell: 0, .. })) < text, "{dir:?}: after the cell before it");
        assert!(text < at(&|i| matches!(i, Placed::Cell { cell: 1, .. })), "{dir:?}: before its own cell's area");
        assert!(cell(1).is_some(), "{dir:?}: the row goes on on the second page");
        assert!(turned(1).is_empty(), "{dir:?}: no turned text there");
    }
}
