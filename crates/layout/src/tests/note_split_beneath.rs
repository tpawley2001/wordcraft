//! Footnotes placed beneath the text stay under it when one continues on the next page; and the
//! split-note rules of `note_split_bottom` over the body lengths that split a note with this
//! layout's line heights (from storytold/wordcraft#6114, measured in Word for Mac 16.114.4).

use super::*;
use crate::page::item_bottom;

/// A document of `body` one-line paragraphs, the last of them referencing a footnote of `note`
/// sentences, with widow control `widow` in the note; the note's id.
fn long_note_after(body: usize, note: usize, widow: bool) -> (Document, u32) {
    let mut d = Document::from_text(&"Body text line.\n".repeat(body));
    let mut p = wordcraft_doc::Paragraph::with_text(&"A long footnote that runs on. ".repeat(note), Default::default());
    p.props.widow_control = Some(widow);
    p.props.space_after = Some(0.0);
    let id = d.add_part(wordcraft_doc::PartKind::Footnote, vec![wordcraft_doc::para_block(p)]);
    d.insert_object(
        &Pos::body(body.saturating_sub(1), 4),
        InlineObject::NoteRef { kind: wordcraft_doc::para::NoteKind::Footnote, id, custom: String::new() },
        &Default::default(),
    )
    .unwrap();
    (d, id)
}

/// The bottom of the body text on the first page.
fn body_bottom(l: &DocLayout) -> f32 {
    l.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Placed::Lines { story: StoryRef::Body, y, para, l0, l1, .. } = it { item_bottom(*y, para, *l0, *l1) } else { None })
        .fold(0.0f32, f32::max)
}

#[test]
fn a_footnote_beneath_the_text_stays_under_it_when_it_continues() {
    crate::test_fonts();
    // Footnotes placed beneath the text (the section's `w:pos w:val="beneathText"`) start right under the page's
    // last line even when one continues on the next page: the room left stays below them, not
    // above the separator as for notes at the page bottom.
    use wordcraft_doc::section::{NotePos, NoteProps};
    let beneath = |body: usize, note: usize| {
        let (mut d, id) = long_note_after(body, note, false);
        d.last_section.footnote_pr = NoteProps { pos: Some(NotePos::BeneathText), ..Default::default() };
        let l = lay(&d);
        let pieces = note_pieces(&l, id);
        let gap = pieces.first().map(|p| p.3 - body_bottom(&l));
        (pieces, gap)
    };
    // A note that fits sits the default separator's height under the text.
    let (whole, sep) = beneath(3, 2);
    assert_eq!(whole.len(), 1, "{whole:?}");
    let sep = sep.unwrap();
    let mut gaps = Vec::new();
    for body in 13..25 {
        let (pieces, gap) = beneath(body, 60);
        assert!(pieces.len() >= 2 && pieces[0].0 == 0, "{body}: {pieces:?}");
        gaps.extend(gap);
    }
    // Under the last line by the separator's height, whatever the body's length.
    assert!(gaps.iter().all(|g| (g - sep).abs() < 0.05), "the note starts the separator's height ({sep}) under the text: {gaps:?}");
}

#[test]
fn a_split_footnote_ends_on_the_bottom_margin_whatever_the_body_length() {
    crate::test_fonts();
    // `note_split_bottom::a_footnote_continuing_on_the_next_page_ends_on_the_bottom_margin` over
    // every body length that splits the note with these line heights (with fewer body lines the
    // whole note fits, with more its first line no longer does).
    let bottom = Document::default().last_section.page_h - Document::default().last_section.margin_bottom;
    for (body, widow) in (13..25).flat_map(|b| [(b, false), (b, true)]) {
        let (d, id) = long_note_after(body, 60, widow);
        let l = lay(&d);
        let pieces = note_pieces(&l, id);
        assert!(pieces.len() >= 2 && pieces[0].0 == 0 && pieces[1].0 == 1, "{body} {widow}: {pieces:?}");
        let end = l.pages[0]
            .items
            .iter()
            .find_map(|it| match it {
                Placed::Lines { story: StoryRef::Part(s), para, l0, l1, y, .. } if *s == id => item_bottom(*y, para, *l0, *l1),
                _ => None,
            })
            .unwrap();
        assert!((bottom - end).abs() < 0.05, "{body} {widow}: the note ends at {end}, not on the bottom margin {bottom}");
        // The free room is above the separator: the note starts below the text's foot.
        assert!(pieces[0].3 > body_bottom(&l), "{body} {widow}: {pieces:?}");
    }
}

#[test]
fn widow_control_in_a_split_footnote_takes_a_second_line_along() {
    crate::test_fonts();
    // A note one line shorter than `note_split_bottom`'s, so that with these line heights a
    // split leaves its last line alone on the next page; widow control takes one more along.
    let lines_after = |body: usize, widow: bool| {
        let (d, id) = long_note_after(body, 57, widow);
        let pieces = note_pieces(&lay(&d), id);
        pieces.get(1).filter(|p| p.0 == 1).map(|p| p.2 - p.1)
    };
    let widows: Vec<usize> = (9..26).filter(|&b| lines_after(b, false) == Some(1)).collect();
    assert!(!widows.is_empty(), "no body length leaves one line of the note on page 2");
    for b in widows {
        assert_eq!(lines_after(b, true), Some(2), "body of {b} lines");
    }
}
