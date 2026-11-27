//! A paragraph whose mark is hidden (`w:pPr/w:rPr/w:vanish`, with or without `w:specVanish`, Word's
//! style separator) is laid out on one line with the next paragraph when hidden text isn't shown.
//! Measured in Microsoft 365 Word 16.0.20527 (Letter, 1 in margins): `HEADA` (right-aligned, mark
//! hidden), ` bodyb text` (left), `LAST` -> one right-aligned line `HEADA bodyb text` ending at the
//! right margin, then `LAST` on the second line.
use crate::*;
use wordcraft_doc::para_block;
use wordcraft_doc::props::{Align, LineSpacing};

fn chr() -> CharProps {
    CharProps { font: Some("Arial".into()), size: Some(12.0), ..Default::default() }
}

fn para(text: &str, align: Align) -> Paragraph {
    let mut p = Paragraph::with_text(text, chr());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    p.props.align = Some(align);
    p.mark = chr();
    p
}

fn doc(hide_first_mark: bool) -> Document {
    let mut d = Document::new();
    let mut first = para("HEADA", Align::Right);
    if hide_first_mark {
        first.mark.hidden = Some(true);
    }
    d.body = vec![para_block(first), para_block(para(" bodyb text", Align::Left)), para_block(para("LAST", Align::Left))];
    d
}

fn lay_with(d: &Document, show_hidden: bool) -> DocLayout {
    crate::test_fonts();
    layout(d, &mut LayoutCache::new(), &LayoutOptions { show_hidden, ..Default::default() })
}

/// Top of the first line placed for body block `block`.
fn top(l: &DocLayout, block: usize) -> f32 {
    l.pages[0]
        .items
        .iter()
        .find_map(|item| match item {
            Placed::Lines { path, y, .. } if *path == Path::top(block) => Some(*y),
            _ => None,
        })
        .expect("block placed on page 1")
}

#[test]
fn paragraph_with_hidden_mark_joins_the_next_one_on_one_line() {
    let plain = lay_with(&doc(false), false);
    // Not hidden: three lines, LAST on the third.
    let pitch = top(&plain, 1) - top(&plain, 0);
    assert!(pitch > 10.0, "{pitch}");
    assert!((top(&plain, 2) - top(&plain, 0) - 2.0 * pitch).abs() < 0.5);
    // Hidden mark: HEADA and ' bodyb text' share line 1, LAST is on line 2 (Word: y 88.95 vs 105.99).
    let joined = lay_with(&doc(true), false);
    assert!(
        (top(&joined, 2) - top(&joined, 0) - pitch).abs() < 0.5,
        "LAST must be one line below the joined line: {} vs {}",
        top(&joined, 2),
        top(&joined, 0)
    );
}

#[test]
fn hidden_mark_shown_keeps_separate_lines() {
    // With hidden text shown the mark is visible: the paragraphs keep their own lines.
    let plain = lay_with(&doc(false), true);
    let shown = lay_with(&doc(true), true);
    assert!((top(&shown, 2) - top(&plain, 2)).abs() < 0.5);
}

#[test]
fn a_hidden_mark_in_a_table_cell_joins_the_next_paragraph_and_keeps_counting() {
    // In a cell as in the body: `1. Alpha` (mark hidden) and `2. Omega` share one line numbered
    // `1.`, and `Gamma` is one line below it, numbered `3.`.
    let cell_lines = |hide: bool| {
        let mut d = Document::from_text("Alpha\nOmega\nGamma");
        let id = Arc::make_mut(&mut d.numbering).add_list(wordcraft_doc::ListKind::Numbered);
        let list = Some(wordcraft_doc::props::NumRef { num: id, level: 0 });
        d.format_paragraphs(&wordcraft_doc::Pos::body(0, 0), &wordcraft_doc::Pos::body(2, 5), &|p| p.numbering = list).unwrap();
        d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().mark.hidden = Some(hide);
        let mut table = wordcraft_doc::Table::new(1, 1, 400.0);
        table.rows[0].cells[0].blocks = std::mem::take(&mut d.body);
        d.body = vec![Arc::new(Block::Table(table))];
        let l = lay_with(&d, false);
        let lines: Vec<(f32, Option<String>)> = l.pages[0]
            .items
            .iter()
            .filter_map(|it| match it {
                Placed::Lines { path, y, para, .. } if path.0.len() == 4 => Some((*y, para.label.as_ref().map(|l| l.text.trim().to_string()))),
                _ => None,
            })
            .collect();
        lines
    };
    let (plain, joined) = (cell_lines(false), cell_lines(true));
    let labels: Vec<&str> = joined.iter().filter_map(|l| l.1.as_deref()).collect();
    assert_eq!(labels, ["1.", "3."]);
    let top = |ls: &[(f32, Option<String>)], k: usize| ls.get(k).map(|l| l.0).unwrap();
    let pitch = top(&plain, 1) - top(&plain, 0);
    assert!(pitch > 10.0, "{pitch}");
    // Alpha, Omega and Gamma: the first two on one line, Gamma on the next.
    assert_eq!(joined.len(), 3);
    assert!((top(&joined, 1) - top(&joined, 0)).abs() < 0.1);
    assert!((top(&joined, 2) - top(&joined, 0) - pitch).abs() < 0.5, "Gamma at {}, the shared line at {}", top(&joined, 2), top(&joined, 0));
}
