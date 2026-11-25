//! Links to bookmarks inside footnotes and endnotes export as PDF Link annotations, as Word's do
//! (#7287). Bookmarks in the body and in text boxes were already linked.

use crate::{PdfOptions, export};
use wordcraft_doc::para::{InlineObject, NoteKind};
use wordcraft_doc::{CharProps, Document, Paragraph, PartKind, para_block};

/// A paragraph `text` with a bookmark `name` at its start.
fn marked(text: &str, name: &str) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps::default());
    p.insert_object(0, InlineObject::BookmarkStart { name: name.into() }, &CharProps::default()).unwrap();
    let n = p.len();
    p.insert_object(n, InlineObject::BookmarkEnd { name: name.into() }, &CharProps::default()).unwrap();
    p
}

/// A paragraph holding one link per target, each its own run.
fn links(targets: &[&str]) -> Paragraph {
    let mut p = Paragraph::with_text("Links: ", CharProps::default());
    for t in targets {
        let n = p.len();
        p.insert_text(n, &format!("to {t} "), &CharProps { link: Some(format!("#{t}")), ..Default::default() }).unwrap();
    }
    p
}

/// Body: links to FootMark, EndMark, BodyMark and Missing; a footnote and an endnote, each with a
/// bookmark and a link back to the body; a bookmarked body paragraph after a page break.
fn sample() -> Document {
    sample_with("FootMark")
}

/// [`sample`] with the footnote's bookmark named `foot_mark`.
fn sample_with(foot_mark: &str) -> Document {
    let mut d = Document::new();
    let mut foot = marked("Foot text", foot_mark);
    let n = foot.len();
    foot.insert_text(n, " back", &CharProps { link: Some("#BodyMark".into()), ..Default::default() }).unwrap();
    let mut end = marked("End text", "EndMark");
    let n = end.len();
    end.insert_text(n, " back", &CharProps { link: Some("#BodyMark".into()), ..Default::default() }).unwrap();
    let foot_id = d.add_part(PartKind::Footnote, vec![para_block(foot)]);
    let end_id = d.add_part(PartKind::Endnote, vec![para_block(end)]);
    let mut refs = Paragraph::with_text("Notes here", CharProps::default());
    let n = refs.len();
    refs.insert_object(n, InlineObject::NoteRef { kind: NoteKind::Footnote, id: foot_id, custom: String::new() }, &CharProps::default()).unwrap();
    let n = refs.len();
    refs.insert_object(n, InlineObject::NoteRef { kind: NoteKind::Endnote, id: end_id, custom: String::new() }, &CharProps::default()).unwrap();
    d.body = vec![
        para_block(links(&["FootMark", "EndMark", "BodyMark", "Missing"])),
        para_block(refs),
        para_block(Paragraph::with_text("\u{c}Second page", CharProps::default())),
        para_block(marked("Body target", "BodyMark")),
    ];
    d
}

/// How many Link annotations name `#target` (uncompressed PDF: `/Contents(#target)`).
fn link_count(raw: &str, target: &str) -> usize {
    raw.matches(&format!("/Contents(#{target})")).count()
}

fn raw_pdf(d: &Document) -> String {
    let bytes = export(d, &PdfOptions { compress: false, ..Default::default() }).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn body_links_to_footnote_and_endnote_bookmarks_are_clickable() {
    let raw = raw_pdf(&sample());
    assert_eq!(link_count(&raw, "FootMark"), 1, "link to the footnote's bookmark");
    assert_eq!(link_count(&raw, "EndMark"), 1, "link to the endnote's bookmark");
}

#[test]
fn links_that_already_worked_still_do() {
    let raw = raw_pdf(&sample());
    // The body link plus one from each note back to the body.
    assert_eq!(link_count(&raw, "BodyMark"), 3);
    assert_eq!(link_count(&raw, "Missing"), 0, "no bookmark, no link");
}

#[test]
fn a_body_bookmark_wins_over_a_note_bookmark_of_the_same_name() {
    // The footnote's bookmark has the body's name: the link still resolves (to the body), once,
    // and nothing panics.
    let d = sample_with("BodyMark");
    let raw = raw_pdf(&d);
    assert_eq!(link_count(&raw, "FootMark"), 0);
    assert_eq!(link_count(&raw, "BodyMark"), 3);
}
