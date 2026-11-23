//! Comments whose range spans several paragraphs (#2314; from storytold/wordcraft#2316).
use super::*;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::{CharProps, Paragraph, Pos};

const SHADE: wordcraft_doc::props::Rgb = wordcraft_doc::props::Rgb(0xEF, 0xE3, 0xF7);

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// Adds a comment on the body text from `from` to `to` (paragraph, byte offset), which may be in
/// different paragraphs, and returns its id.
fn comment_over(d: &mut Document, from: (usize, usize), to: (usize, usize)) -> u32 {
    let part = d.add_part(wordcraft_doc::PartKind::Comment, vec![wordcraft_doc::para_block(Paragraph::with_text("A note.", CharProps::default()))]);
    let id = d.comments.keys().next_back().map_or(0, |k| k + 1);
    d.comments.insert(id, wordcraft_doc::Comment { author: "Reviewer".into(), part, ..Default::default() });
    let p = CharProps::default();
    d.insert_object(&Pos::body(to.0, to.1), InlineObject::CommentEnd { id }, &p).unwrap();
    d.insert_object(&Pos::body(from.0, from.1), InlineObject::CommentStart { id }, &p).unwrap();
    id
}

/// The comment shades page `pi` draws (markup on, the default).
fn comment_shades(d: &Document, l: &DocLayout, pi: usize) -> Vec<Rect> {
    display::page_display(d, &l.pages[pi], &display::DisplayOptions::default())
        .into_iter()
        .filter_map(|x| match x {
            display::Draw::Fill { rect, color, .. } if color == SHADE => Some(rect),
            _ => None,
        })
        .collect()
}

/// The shade on the line that holds `pos`, if there is one.
fn shade_at(d: &Document, l: &DocLayout, pos: &Pos) -> Option<Rect> {
    let c = l.caret(pos)?;
    let mid = c.top + c.height / 2.0;
    comment_shades(d, l, c.page).into_iter().find(|r| r.y <= mid && mid <= r.bottom())
}

/// A comment over several paragraphs shades all of its text, including the paragraphs between
/// its first and last that hold neither marker.
#[test]
fn comment_shade_covers_every_paragraph_of_its_range() {
    crate::test_fonts();
    let mut d = Document::from_text("Alpha paragraph one.\n\nBeta paragraph two.\n\nGamma paragraph three.\nAfter the comment.");
    comment_over(&mut d, (0, 6), (4, 5));
    let l = lay(&d);
    let first = shade_at(&d, &l, &Pos::body(0, 0)).expect("the first paragraph is shaded");
    // The start marker is one object (3 bytes) at offset 6: the text after it starts at 9.
    let start = l.caret(&Pos::body(0, 9)).unwrap();
    assert!((first.x - start.x).abs() < 0.5, "from the comment's start: {first:?} vs {start:?}");
    let middle = shade_at(&d, &l, &Pos::body(2, 0)).expect("the middle paragraph is shaded");
    let (from, to) = (l.caret(&Pos::body(2, 0)).unwrap(), l.caret(&Pos::body(2, "Beta paragraph two.".len())).unwrap());
    assert!((middle.x - from.x).abs() < 0.5 && (middle.right() - to.x).abs() < 0.5, "all of it: {middle:?}");
    let last = shade_at(&d, &l, &Pos::body(4, 0)).expect("the last paragraph is shaded");
    let end = l.caret(&Pos::body(4, 5)).unwrap();
    assert!((last.right() - end.x).abs() < 0.5, "up to the comment's end: {last:?} vs {end:?}");
    assert!(shade_at(&d, &l, &Pos::body(5, 0)).is_none(), "nothing after the comment");
}

/// With markup off nothing is shaded.
#[test]
fn no_comment_shade_without_markup() {
    crate::test_fonts();
    let mut d = Document::from_text("Alpha paragraph one.\nBeta paragraph two.\nGamma paragraph three.");
    comment_over(&mut d, (0, 0), (2, 5));
    let l = lay(&d);
    let plain = display::DisplayOptions { markup: false, ..Default::default() };
    let draws = display::page_display(&d, &l.pages[0], &plain);
    assert!(!draws.iter().any(|x| matches!(x, display::Draw::Fill { color, .. } if *color == SHADE)));
}
