//! Left/Right in vertical text go on to the next or previous page's column at a page break,
//! as in Word (#9151).
use super::*;
use wordcraft_doc::props::TextDirection;

/// A vertical section of short paragraphs that runs over two pages or more, and the last
/// paragraph of its first page.
fn two_pages(dir: TextDirection) -> (Session, usize) {
    let mut d = wordcraft_doc::Document::from_text(&vec!["abc"; 400].join("\n"));
    d.last_section.text_direction = dir;
    let mut s = Session::new(d);
    let l = s.layout();
    assert!(l.pages.len() >= 2, "the fixture must run onto a second page");
    let last = (0..400).take_while(|&i| l.caret_on(&Pos::body(i, 1), 0).is_some_and(|c| c.page == 0)).last().unwrap();
    (s, last)
}

fn page(s: &mut Session) -> Option<usize> {
    let l = s.layout();
    l.caret_on(&s.sel.focus, s.page_hint).map(|c| c.page)
}

#[test]
fn left_from_the_last_column_of_a_page_goes_to_the_next_pages_first() {
    let (mut s, last) = two_pages(TextDirection::Down);
    s.sel = crate::Selection::caret(Pos::body(last, 2));
    run(&mut s, "caret.left", json!({}));
    assert_eq!(s.sel.focus.path, Pos::body(last + 1, 0).path, "the next page's first column");
    assert_eq!(s.sel.focus.off, 2, "the same distance along the line");
    assert_eq!(s.page_hint, 1);
    assert_eq!(page(&mut s), Some(1));
    run(&mut s, "caret.right", json!({}));
    assert_eq!(s.sel.focus, Pos::body(last, 2), "back to the previous page's last column");
    assert_eq!(s.page_hint, 0);
}

#[test]
fn right_in_bottom_to_top_text_goes_on_to_the_next_page() {
    let (mut s, last) = two_pages(TextDirection::Up);
    s.sel = crate::Selection::caret(Pos::body(last, 1));
    run(&mut s, "caret.right", json!({}));
    assert_eq!(s.sel.focus.path, Pos::body(last + 1, 0).path, "the next page's first column");
    assert_eq!(page(&mut s), Some(1));
}
