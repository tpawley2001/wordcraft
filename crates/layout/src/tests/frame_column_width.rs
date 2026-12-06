//! A text frame with no width (`w:framePr` without `w:w`) that holds two or more paragraphs is as
//! wide as the text column, so the body text after it starts under it instead of beside it; a
//! frame holding one paragraph stays as wide as its text and the next paragraph wraps beside it.
//! Measured in Word (Letter, 1-inch margins, wrap around, anchored to the text, hSpace 9 pt).

use super::*;
use wordcraft_doc::props::{Align, TextFrame};

fn frame() -> TextFrame {
    TextFrame { h_anchor: "text".into(), v_anchor: "text".into(), wrap: "around".into(), y: 0.05, h_space: 9.0, ..Default::default() }
}

fn plain(s: &str) -> std::sync::Arc<wordcraft_doc::Block> {
    wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(s, Default::default()))
}

fn framed(s: &str, align: Option<Align>) -> std::sync::Arc<wordcraft_doc::Block> {
    let mut p = wordcraft_doc::Paragraph::with_text(s, Default::default());
    p.props.frame = Some(frame());
    p.props.align = align;
    wordcraft_doc::para_block(p)
}

/// Lays out `Before the frame.`, the framed paragraphs, then `After one.` and `After two.`;
/// returns the carets of the first paragraph, of each framed paragraph and of `After one.`.
fn carets(frame_texts: &[&str], align: Option<Align>) -> (crate::hit::Caret, Vec<crate::hit::Caret>, crate::hit::Caret) {
    let mut d = Document::new();
    let mut body = vec![plain("Before the frame.")];
    body.extend(frame_texts.iter().map(|t| framed(t, align)));
    body.push(plain("After one."));
    body.push(plain("After two."));
    d.body = body;
    let l = lay(&d);
    let at = |b: usize| l.caret(&Pos::body(b, 0)).unwrap();
    let n = frame_texts.len();
    (at(0), (1..=n).map(at).collect(), at(n + 1))
}

const TEXT: &str = "Text in the frame: a short line";

/// Case A: one paragraph: the frame is as wide as its text and "After one." wraps beside it
/// (Word: frame text at x 72.0, "After one." at x 231.3 on the frame's line).
#[test]
fn a_one_paragraph_frame_without_width_keeps_its_text_width() {
    let (before, fr, after) = carets(&[TEXT], None);
    assert!(after.x > before.x + 100.0, "wraps beside the frame: after.x {} vs column left {}", after.x, before.x);
    assert!((after.top - fr[0].top).abs() < 5.0, "on the frame's line: {} vs {}", after.top, fr[0].top);
}

/// Cases B, C, D: two paragraphs (empty ones count) -> the frame fills the column and
/// "After one." starts at the column's left edge, under the frame's last line.
#[test]
fn a_two_paragraph_frame_without_width_spans_the_column() {
    for texts in [&[TEXT, "Second short"][..], &[TEXT, ""][..], &["", TEXT][..]] {
        let (before, fr, after) = carets(texts, None);
        assert!((after.x - before.x).abs() < 0.5, "{texts:?}: starts at the column left: {} vs {}", after.x, before.x);
        let last = fr.last().unwrap();
        assert!(after.top > last.top + 5.0, "{texts:?}: under the frame: {} vs last frame line {}", after.top, last.top);
    }
}

/// Case E: empty + text + empty, all centred: the text is centred in the whole column
/// (Word: "Text" at x 232.6 in a 72..540 pt column), and "After one." is under the frame.
#[test]
fn centred_text_in_a_multi_paragraph_frame_is_centred_in_the_column() {
    let (before, fr, after) = carets(&["", TEXT, ""], Some(Align::Center));
    assert!(fr[1].x > before.x + 100.0, "centred in the column, not in a frame as wide as the text: {} vs {}", fr[1].x, before.x);
    assert!((after.x - before.x).abs() < 0.5, "after starts at the column left: {} vs {}", after.x, before.x);
    assert!(after.top > fr[2].top + 5.0, "under the frame: {} vs {}", after.top, fr[2].top);
}

/// A frame with an explicit width keeps it even with two paragraphs: text wraps beside it.
#[test]
fn a_two_paragraph_frame_with_a_width_keeps_it() {
    let mut d = Document::new();
    let fr = TextFrame { w: Some(100.0), ..frame() };
    let framed_w = |s: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(s, Default::default());
        p.props.frame = Some(fr.clone());
        wordcraft_doc::para_block(p)
    };
    d.body = vec![plain("Before the frame."), framed_w("One"), framed_w("Two"), plain("After one."), plain("After two.")];
    let l = lay(&d);
    let at = |b: usize| l.caret(&Pos::body(b, 0)).unwrap();
    let (before, after) = (at(0), at(3));
    assert!(after.x > before.x + 100.0, "wraps beside the 100 pt frame: {} vs {}", after.x, before.x);
}
