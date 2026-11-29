//! In compatibility mode 15 (Word 2013 and later layout) Word counts the space after the last
//! paragraph of the last footnote on a page when it decides how many note lines fit; before mode 15
//! it lets that space hang into the bottom margin (see `note_fit_space_after.rs`). Evidence: Word's
//! PDF of a mode-15 DOCX (A4, 10 pt after on every paragraph, one footnote) carries the page's last
//! heading and line to the next page.

use super::*;
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::{Pos, para_block};

fn exact(text: &str, before: f32, after: f32) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps { font: Some("Times New Roman".into()), size: Some(10.0), ..Default::default() });
    p.props.space_before = Some(before);
    p.props.space_after = Some(after);
    p.props.line_spacing = Some(LineSpacing::Exactly(12.0));
    p.props.widow_control = Some(false);
    p
}

/// 42 one-line body paragraphs (exactly 12 pt), the last with `x` pt before, referring to one
/// footnote per entry of `notes`: (lines, space after) — each note that many one-line paragraphs
/// (exactly 12 pt), the space after on its last paragraph.
fn doc(mode: u32, x: f32, notes: &[(usize, f32)]) -> (Document, Vec<u32>) {
    let mut d = Document::from_text("");
    d.settings.compat_mode = mode as _;
    let mut body: Vec<Paragraph> = (1..42).map(|i| exact(&format!("Line {i} of the body text."), 0.0, 0.0)).collect();
    body.push(exact("Line 42 with the note.", x, 0.0));
    d.body = body.into_iter().map(para_block).collect();
    let mut ids = Vec::new();
    // Inserted last note first, each at the paragraph's end, so the marks end up in note order.
    for (k, &(lines, after)) in notes.iter().enumerate().rev() {
        // One paragraph per line; only the note's last paragraph has the space after.
        let blocks = (1..=lines).map(|i| para_block(exact(&format!("Note {k} line {i}."), 0.0, if i == lines { after } else { 0.0 }))).collect();
        let id = d.add_part(wordcraft_doc::PartKind::Footnote, blocks);
        d.insert_object(
            &Pos::body(41, 22),
            InlineObject::NoteRef { kind: wordcraft_doc::para::NoteKind::Footnote, id, custom: String::new() },
            &Default::default(),
        )
        .unwrap();
        ids.push(id);
    }
    ids.reverse();
    (d, ids)
}

/// Lines of note `id` drawn on page 0.
fn note_lines_on_first_page(l: &DocLayout, id: u32) -> usize {
    l.pages[0]
        .items
        .iter()
        .map(|it| match it {
            Placed::Lines { story: StoryRef::Part(s), l0, l1, .. } if *s == id => l1 - l0,
            _ => 0,
        })
        .sum()
}

/// The body's last paragraph must stay on page 0 for the sweep to mean anything.
fn body_on_first_page(l: &DocLayout) -> usize {
    l.pages[0].items.iter().filter(|it| matches!(it, Placed::Lines { story: StoryRef::Body, .. })).count()
}

/// Sweeps the last body line's space before and returns (some x where the 0 pt note keeps all its
/// lines on page 1 and the 6 pt note fewer, every x where the two counts differ).
fn sweep(mode: u32) -> (bool, usize) {
    let mut found = false;
    let mut differ = 0;
    for step in 0..=120 {
        let x = step as f32 * 0.5;
        let (d0, ids0) = doc(mode, x, &[(10, 0.0)]);
        let (d6, ids6) = doc(mode, x, &[(10, 6.0)]);
        let (l0, l6) = (lay(&d0), lay(&d6));
        if body_on_first_page(&l0) < 42 || body_on_first_page(&l6) < 42 {
            break;
        }
        let (n0, n6) = (note_lines_on_first_page(&l0, ids0[0]), note_lines_on_first_page(&l6, ids6[0]));
        if n0 != n6 {
            differ += 1;
        }
        found |= n0 == 10 && n6 < 10;
    }
    (found, differ)
}

#[test]
fn mode15_last_note_space_after_counts() {
    crate::test_fonts();
    let (found, _) = sweep(15);
    assert!(
        found,
        "mode 15: 6 pt after the last note must take room, so some body height fits all 10 lines with 0 pt after but not with 6 pt (Word)"
    );
}

#[test]
fn mode11_rule_unchanged() {
    crate::test_fonts();
    let (found, differ) = sweep(11);
    assert!(
        !found && differ == 0,
        "mode 11: the last note's space after hangs into the margin, counts must not differ ({differ} sweep steps differ)"
    );
}
