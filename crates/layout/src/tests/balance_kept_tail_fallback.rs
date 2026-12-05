//! Keep with next for the end of a paragraph begun in an earlier column, in columns being
//! balanced (#6829): the tail stays where it is when it and the next paragraph's start could
//! never fit one column, and the balancing's full-height fallback keeps the original layout, so
//! every paragraph is placed.

use super::*;

/// Lines of body paragraph `block` placed in `l`, over all its pieces.
fn placed_lines(l: &DocLayout, block: usize) -> usize {
    pieces_of(l, block).iter().map(|p| p.3).sum()
}

/// #6829: when the tail of a continued paragraph and the next paragraph could never fit one
/// column (a 60-line Q kept together), the tail stays where it is: nothing is pushed over to a
/// third page and the columns are balanced on page 2 as without the rule.
#[test]
fn a_continued_tail_that_cannot_fit_with_the_next_paragraph_stays_in_place() {
    crate::test_fonts();
    let lb = wordcraft_doc::para::LINE_BREAK;
    let (mut d, filler) = continued_tail_doc(0.0);
    let q = d.para_mut(StoryRef::Body, &Path::top(filler + 1)).unwrap();
    let more: String = (2..=60).map(|i| format!("{lb}Q{i}")).collect();
    q.insert_text(1, &more, &Default::default()).unwrap();
    q.props.keep_lines = Some(true);
    let l = lay(&d);
    assert_eq!(l.pages.len(), 2, "everything on two pages");
    assert_eq!(placed_lines(&l, filler), 5, "P is placed whole");
    assert_eq!(placed_lines(&l, filler + 1), 60, "Q is placed whole");
    assert!(pieces_of(&l, filler + 1).iter().all(|p| p.0 == 1), "Q on page 2");
    assert!(pieces_of(&l, filler)[1..].iter().all(|p| p.0 == 1), "P's tail on page 2");
}

/// #6829: when the rule cannot be satisfied at any height, the balancing's fallback (the original
/// full-height columns) keeps the original layout and every paragraph is placed: a 49-line
/// paragraph kept with the next fills column 1 of page 2, then Q and 91 one-line paragraphs
/// fill the page.
#[test]
fn balancing_fallback_places_every_paragraph() {
    crate::test_fonts();
    use wordcraft_doc::props::LineSpacing;
    use wordcraft_doc::section::{SectionProps, SectionStart};
    let lb = wordcraft_doc::para::LINE_BREAK;
    let (filler, after) = (135, 91);
    let mut text: Vec<String> = (0..filler).map(|i| format!("F{i}")).collect();
    text.push("P1".into());
    text.push("Q".into());
    text.extend((0..after).map(|i| format!("A{i}")));
    text.push("Next".into());
    let mut d = Document::from_text(&text.join("\n"));
    for block in &mut d.body {
        if let Block::Para(para) = Arc::make_mut(block) {
            para.props.line_spacing = Some(LineSpacing::Exactly(14.0));
            para.props.space_before = Some(0.0);
            para.props.space_after = Some(0.0);
        }
    }
    let p = d.para_mut(StoryRef::Body, &Path::top(filler)).unwrap();
    let more: String = (2..=49).map(|i| format!("{lb}P{i}")).collect();
    p.insert_text(2, &more, &Default::default()).unwrap();
    p.props.keep_next = Some(true);
    let last = filler + 1 + after;
    let mut s = SectionProps::default();
    s.columns.count = 3;
    d.para_mut(StoryRef::Body, &Path::top(last)).unwrap().section = Some(Box::new(s));
    d.last_section.start = SectionStart::Continuous;
    let l = lay(&d);
    for block in 0..=last + 1 {
        let want = if block == filler { 49 } else { 1 };
        assert_eq!(placed_lines(&l, block), want, "block {block} is placed");
    }
}
