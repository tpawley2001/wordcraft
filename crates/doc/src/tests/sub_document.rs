//! Master-document subdocument anchors (`w:subDoc`): a block with no text of its own, shown as
//! its target drawn like a link.

use crate::props::Underline;
use crate::{Block, CharProps, Document, Paragraph, StoryRef, Style, StyleKind, SubDocument, para_block};
use std::sync::Arc;

fn anchor(target: &str) -> Arc<Block> {
    Arc::new(Block::SubDocument(SubDocument { target: target.into(), external: true }))
}

fn master() -> Document {
    let mut d = Document::new();
    d.body = vec![
        para_block(Paragraph::with_text("one two", CharProps::default())),
        anchor("Chapter1.docx"),
        para_block(Paragraph::with_text("three", CharProps::default())),
    ];
    d
}

#[test]
fn anchor_has_no_text() {
    let d = master();
    assert_eq!(d.word_count(), 3);
    assert!(!d.plain_text(StoryRef::Body).contains("Chapter1"));
    // Paragraph walks (caret moves, find) step over it.
    assert_eq!(d.para_paths(StoryRef::Body).len(), 2);
}

#[test]
fn shown_as_link_with_or_without_a_hyperlink_style() {
    let s = SubDocument { target: "Chapter1.docx".into(), external: true };
    let mut d = Document::new();
    Arc::make_mut(&mut d.styles).styles.retain(|st| st.id != "Hyperlink");
    let plain = s.shown(&d.styles);
    assert_eq!(plain.text, "Chapter1.docx");
    let props = plain.props_of_char(0);
    assert!(props.style.is_none() && props.color.is_some() && props.underline == Some(Underline::Single));

    Arc::make_mut(&mut d.styles).styles.push(Style {
        id: "Hyperlink".into(),
        name: "Hyperlink".into(),
        kind: StyleKind::Character,
        ..Default::default()
    });
    assert_eq!(s.shown(&d.styles).props_of_char(0).style.as_deref(), Some("Hyperlink"));
}

#[test]
fn shown_text_is_bounded_and_clean() {
    let s = SubDocument { target: format!("a\u{0}\n{}", "x".repeat(SubDocument::MAX_SHOWN * 2)), external: false };
    let shown = s.shown(&Document::new().styles);
    assert!(shown.text.chars().count() <= SubDocument::MAX_SHOWN);
    assert!(!shown.text.chars().any(char::is_control));
}

#[test]
fn story_ending_in_an_anchor_gets_a_paragraph_after_it() {
    let mut d = Document::new();
    d.body = vec![para_block(Paragraph::new()), anchor("a.docx")];
    d.ensure_nonempty();
    assert!(matches!(d.body.last().map(|b| &**b), Some(Block::Para(_))));
    assert!(matches!(&*d.body[1], Block::SubDocument(_)));
}
