//! Comment ranges across pages, and broken ranges (from storytold/wordcraft#2316).
use super::*;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::{CharProps, Paragraph, Pos};

const SHADE: wordcraft_doc::props::Rgb = wordcraft_doc::props::Rgb(0xEF, 0xE3, 0xF7);

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// Adds a comment on the body text from `from` to `to` (paragraph, byte offset) and returns its id.
fn comment_over(d: &mut Document, from: (usize, usize), to: (usize, usize)) -> u32 {
    let id = add_comment(d);
    let p = CharProps::default();
    d.insert_object(&Pos::body(to.0, to.1), InlineObject::CommentEnd { id }, &p).unwrap();
    d.insert_object(&Pos::body(from.0, from.1), InlineObject::CommentStart { id }, &p).unwrap();
    id
}

fn comment_shades(d: &Document, l: &DocLayout, pi: usize) -> Vec<Rect> {
    display::page_display(d, &l.pages[pi], &display::DisplayOptions::default())
        .into_iter()
        .filter_map(|x| match x {
            display::Draw::Fill { rect, color, .. } if color == SHADE => Some(rect),
            _ => None,
        })
        .collect()
}

fn shade_at(d: &Document, l: &DocLayout, pos: &Pos) -> Option<Rect> {
    let c = l.caret(pos)?;
    let mid = c.top + c.height / 2.0;
    comment_shades(d, l, c.page).into_iter().find(|r| r.y <= mid && mid <= r.bottom())
}

/// A comment from the first page to the third shades the page between, whose paragraphs the
/// comment didn't touch: the page says so ([`Page::comment_carry`]), so its cached picture is
/// drawn again.
#[test]
fn comment_shade_runs_across_pages() {
    let text = ["Alpha paragraph one."; 150].join("\n");
    let mut d = Document::from_text(&text);
    comment_over(&mut d, (0, 0), (149, 5));
    let l = lay(&d);
    assert!(l.pages.len() >= 3, "{} pages", l.pages.len());
    for pi in 0..l.pages.len() {
        assert!(!comment_shades(&d, &l, pi).is_empty(), "page {pi} is shaded");
    }
    let between = &l.pages[1].comment_carry;
    assert!(!between.is_empty() && between.iter().all(|(s, _, c)| *s == StoryRef::Body && c.through && c.ending.is_empty()), "{between:?}");
    assert!(l.pages[0].comment_carry.iter().all(|(_, path, _)| *path != Path::top(0)), "the first paragraph starts outside it");
    let last = l.pages.last().unwrap();
    assert!(last.comment_carry.iter().any(|(_, path, c)| *path == Path::top(149) && !c.through && c.ending.len() == 1));
    // A document without comments carries nothing.
    let plain = lay(&Document::from_text(&text));
    assert!(plain.pages.iter().all(|p| p.comment_carry.is_empty()));
}

/// Broken ranges stay where they are: a start whose end is gone shades the rest of its own
/// paragraph only (not the rest of the document), and an end with no start, or markers of a
/// comment the document doesn't have, shade nothing.
#[test]
fn broken_comment_ranges_shade_no_further() {
    let mut d = Document::from_text("Alpha paragraph one.\nBeta paragraph two.\nGamma paragraph three.");
    // A start whose end is gone, and an end whose start is: the comments are there, but each
    // has only one marker (Delete keeps both, so make them so).
    let p = CharProps::default();
    let (lost_end, lost_start) = (add_comment(&mut d), add_comment(&mut d));
    d.insert_object(&Pos::body(2, 5), InlineObject::CommentEnd { id: lost_start }, &p).unwrap();
    d.insert_object(&Pos::body(0, 6), InlineObject::CommentStart { id: lost_end }, &p).unwrap();
    let l = lay(&d);
    let first = shade_at(&d, &l, &Pos::body(0, 0)).expect("the rest of the first paragraph");
    let start = l.caret(&Pos::body(0, 9)).unwrap();
    assert!((first.x - start.x).abs() < 0.5, "{first:?} vs {start:?}");
    assert!(shade_at(&d, &l, &Pos::body(1, 0)).is_none(), "a lost end doesn't shade the next paragraph");
    assert!(shade_at(&d, &l, &Pos::body(2, 0)).is_none(), "an end with no start shades nothing");
    // Markers of a comment the document doesn't have.
    let mut d = Document::from_text("Alpha paragraph one.\nBeta paragraph two.");
    let id = comment_over(&mut d, (0, 0), (1, 4));
    d.comments.remove(&id);
    let l = lay(&d);
    assert!(comment_shades(&d, &l, 0).is_empty());
}

/// A comment with no markers yet; returns its id.
fn add_comment(d: &mut Document) -> u32 {
    let part = d.add_part(wordcraft_doc::PartKind::Comment, vec![wordcraft_doc::para_block(Paragraph::with_text("A note.", CharProps::default()))]);
    let id = d.comments.keys().next_back().map_or(0, |k| k + 1);
    d.comments.insert(id, wordcraft_doc::Comment { author: "Reviewer".into(), part, ..Default::default() });
    id
}
