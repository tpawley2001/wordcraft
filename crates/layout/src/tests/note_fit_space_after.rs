//! Word lets the space after the last paragraph of the last footnote on a page hang into the
//! bottom margin when it decides how many note lines fit (Microsoft 365 Word, RTF probes,
//! compatibility mode 11: a 10-line note with 0 pt or 6 pt after its last paragraph splits at the same body
//! height). The space after earlier notes still counts.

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
fn doc(x: f32, notes: &[(usize, f32)]) -> (Document, Vec<u32>) {
    let mut d = Document::from_text("");
    d.settings.compat_mode = 11;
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

#[test]
fn last_note_space_after_does_not_change_the_fit() {
    crate::test_fonts();
    let (mut full, mut split) = (false, false);
    for step in 0..=120 {
        let x = step as f32 * 0.5;
        let (d0, ids0) = doc(x, &[(10, 0.0)]);
        let (d6, ids6) = doc(x, &[(10, 6.0)]);
        let (l0, l6) = (lay(&d0), lay(&d6));
        if body_on_first_page(&l0) < 42 {
            break;
        }
        let (n0, n6) = (note_lines_on_first_page(&l0, ids0[0]), note_lines_on_first_page(&l6, ids6[0]));
        assert_eq!(n6, n0, "x = {x}: note with 6 pt after keeps {n6} lines on page 1, with 0 pt {n0} (Word: the same)");
        full |= n0 == 10;
        split |= n0 < 10 && n0 > 0;
    }
    assert!(full && split, "the sweep must cross the fit threshold (all lines fit: {full}, split: {split})");
}

#[test]
fn earlier_note_space_after_still_counts() {
    crate::test_fonts();
    // A 2-line note with 24 pt after, then a 6-line note. Find the largest x where both fit with
    // 0 pt after the first note; with 24 pt after it, the second note must lose lines there.
    let mut checked = false;
    for step in (0..=120).rev() {
        let x = step as f32 * 0.5;
        let (d, ids) = doc(x, &[(2, 0.0), (6, 0.0)]);
        let l = lay(&d);
        if body_on_first_page(&l) < 42 || note_lines_on_first_page(&l, ids[1]) < 6 {
            continue;
        }
        let (d24, ids24) = doc(x, &[(2, 24.0), (6, 0.0)]);
        let l24 = lay(&d24);
        let n = note_lines_on_first_page(&l24, ids24[1]);
        assert!(n < 6, "x = {x}: 24 pt after the first note must still take room ({n} of 6 lines of the second note stayed)");
        checked = true;
        break;
    }
    assert!(checked, "no x where both notes fit");
}
