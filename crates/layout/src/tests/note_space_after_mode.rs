//! Before compatibility mode 15, the last body line on a page with footnotes only has to fit
//! above the separator itself: its paragraph's space after is not counted. In mode 15 the space
//! after must fit too (#1116). Measured in Microsoft 365 Word's PDFs of synthetic RTF and DOCX
//! files (Letter page, 1" margins, Times New Roman 10 pt lines exactly 12 pt, a one-line
//! footnote referenced from paragraph 3, default separator).

use super::*;
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::{Pos, para_block};

fn exact(text: &str, after: f32) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps { font: Some("Times New Roman".into()), size: Some(10.0), ..Default::default() });
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(after);
    p.props.line_spacing = Some(LineSpacing::Exactly(12.0));
    p.props.widow_control = Some(false);
    p
}

/// 60 one-line body paragraphs with `after` pt after each, a one-line footnote on the third.
fn doc(mode: u32, after: f32) -> Document {
    let mut d = Document::from_text("");
    d.settings.compat_mode = mode;
    let s = &mut d.last_section;
    (s.page_w, s.page_h, s.margin_top, s.margin_bottom, s.margin_left, s.margin_right) = (612.0, 792.0, 72.0, 72.0, 72.0, 72.0);
    d.body = (1..=60).map(|i| para_block(exact(&format!("Body line {i}."), after))).collect();
    let id = d.add_part(wordcraft_doc::PartKind::Footnote, vec![para_block(exact("One note line.", 0.0))]);
    let len = "Body line 3.".len();
    d.insert_object(
        &Pos::body(2, len),
        InlineObject::NoteRef { kind: wordcraft_doc::para::NoteKind::Footnote, id, custom: String::new() },
        &Default::default(),
    )
    .unwrap();
    d
}

fn body_lines_on_first_page(l: &DocLayout) -> usize {
    l.pages[0]
        .items
        .iter()
        .map(|it| match it {
            Placed::Lines { story: StoryRef::Body, l0, l1, .. } => l1 - l0,
            _ => 0,
        })
        .sum()
}

fn note_on_first_page(l: &DocLayout) -> bool {
    l.pages[0].items.iter().any(|it| matches!(it, Placed::Lines { story: StoryRef::Part(_), .. }))
}

/// (compat mode, space after in pt, body lines Word puts on page 1).
const WORD: &[(u32, f32, usize)] = &[
    (11, 0.0, 51),
    (11, 6.0, 34),
    (11, 12.0, 26),
    (11, 14.0, 24),
    (11, 18.0, 21),
    (11, 24.0, 17),
    (11, 30.0, 15),
    (14, 18.0, 21),
    (14, 30.0, 15),
    (15, 18.0, 20),
    (15, 30.0, 14),
];

#[test]
fn last_line_space_after_above_notes_counts_only_in_mode_15() {
    crate::test_fonts();
    let mut bad = Vec::new();
    for &(mode, after, word) in WORD {
        let l = lay(&doc(mode, after));
        assert!(note_on_first_page(&l), "mode {mode}, {after} pt after: the note is on page 1");
        let got = body_lines_on_first_page(&l);
        if got != word {
            bad.push(format!("mode {mode}, {after} pt after: {got} body lines on page 1, Word {word}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
