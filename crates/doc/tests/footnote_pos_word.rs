//! Where footnotes go (`w:footnotePr/w:pos`, ECMA-376 17.11.21): Word reads only the section's own
//! position; `sectEnd` on a section means beneath the text; the document-wide position alone does
//! not move them. Measured 2026-11-30 in Microsoft 365 Word 16.0.20625 (PDF export, modes 12 and 15).

use wordcraft_doc::Document;
use wordcraft_doc::section::{NotePos, SectionProps};

fn footnote_pos(doc_pos: Option<NotePos>, sect_pos: Option<NotePos>) -> NotePos {
    let mut d = Document::new();
    d.settings.footnote_pr.pos = doc_pos;
    let mut s = SectionProps::default();
    s.footnote_pr.pos = sect_pos;
    d.note_options(&s, false).pos
}

#[test]
fn footnote_position_comes_from_the_section_only() {
    use NotePos::*;
    let rows = [
        (None, None, PageBottom),
        (Some(PageBottom), None, PageBottom),
        (Some(BeneathText), None, PageBottom),
        (Some(SectEnd), None, PageBottom),
        (None, Some(PageBottom), PageBottom),
        (None, Some(BeneathText), BeneathText),
        (None, Some(SectEnd), BeneathText),
        (Some(BeneathText), Some(PageBottom), PageBottom),
        (Some(PageBottom), Some(BeneathText), BeneathText),
        (Some(SectEnd), Some(PageBottom), PageBottom),
        (None, Some(DocEnd), PageBottom),
    ];
    for (doc, sect, want) in rows {
        assert_eq!(footnote_pos(doc, sect), want, "document {doc:?}, section {sect:?}");
    }
}

#[test]
fn endnote_position_is_unchanged() {
    let mut d = Document::new();
    d.settings.endnote_pr.pos = Some(NotePos::SectEnd);
    assert_eq!(d.note_options(&SectionProps::default(), true).pos, NotePos::SectEnd, "document-wide endnote position still applies");
    let mut s = SectionProps::default();
    s.endnote_pr.pos = Some(NotePos::DocEnd);
    assert_eq!(d.note_options(&s, true).pos, NotePos::DocEnd);
    assert_eq!(Document::new().note_options(&SectionProps::default(), true).pos, NotePos::DocEnd);
}
