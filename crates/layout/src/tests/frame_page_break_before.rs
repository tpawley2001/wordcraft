//! A paragraph with a page break before (`w:pageBreakBefore`, ECMA-376 §17.3.1.23) after a body
//! paragraph in a text frame anchored down to the text (`w:framePr` with `w:vAnchor="text"`,
//! §17.3.1.11) starts a new page, as in Word (Microsoft 365, Letter, 1-inch margins, compat 12).

use super::*;
use wordcraft_doc::props::TextFrame;

fn framed(text: &str) -> wordcraft_doc::Paragraph {
    let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
    p.props.frame = Some(TextFrame {
        x: 131.4,
        y: 0.0,
        h_space: 9.0,
        h_anchor: "page".into(),
        v_anchor: "text".into(),
        wrap: "around".into(),
        ..Default::default()
    });
    p
}

fn breaking(text: &str) -> wordcraft_doc::Paragraph {
    let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
    p.props.page_break_before = Some(true);
    p
}

fn doc(first: wordcraft_doc::Paragraph, second: wordcraft_doc::Paragraph) -> Document {
    let mut d = Document::new();
    d.body = vec![wordcraft_doc::para_block(first), wordcraft_doc::para_block(second)];
    d
}

/// The plain case: a page break before after a body paragraph starts page 2.
#[test]
fn a_page_break_before_after_a_paragraph_starts_a_new_page() {
    crate::test_fonts();
    let l = lay(&doc(wordcraft_doc::Paragraph::with_text("one", Default::default()), breaking("")));
    assert_eq!(l.pages.len(), 2);
}

/// Word: two pages, for an empty paragraph after the frame and for one with text.
#[test]
fn a_page_break_before_after_a_text_anchored_frame_starts_a_new_page() {
    crate::test_fonts();
    let l = lay(&doc(framed("framed"), breaking("")));
    assert_eq!(l.pages.len(), 2, "an empty page-break-before paragraph after the frame starts page 2");
    let l = lay(&doc(framed("framed"), breaking("two")));
    assert_eq!(l.pages.len(), 2, "a page-break-before paragraph after the frame starts page 2");
    let two = l.caret(&Pos { story: StoryRef::Body, path: Path::top(1), off: 0 }).unwrap();
    assert_eq!(two.page, 1, "the paragraph after the frame is on page 2");
    assert!((two.top - 72.0).abs() < 0.5, "at the top of the body: {}", two.top);
}
