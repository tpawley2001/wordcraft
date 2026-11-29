//! Widow/orphan control for paragraphs in table cells by compatibility mode (measured in
//! Microsoft 365 Word): in modes 11, 12 and 14 a row split across pages divides a cell paragraph
//! at any line (a lone first line stays at the foot of the page, a lone last line goes on); in
//! mode 15 widow/orphan control applies in cells as in body text. Body paragraphs keep widow/orphan
//! control in every mode.
use super::*;
use wordcraft_doc::Table;

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// `fill` filler paragraphs, then the test paragraph, in a one-cell table (`in_cell`) or as a body
/// paragraph, then a tail paragraph.
fn doc(fill: usize, text: &str, in_cell: bool, mode: u32) -> Document {
    let mut d = Document::from_text(&format!("{}Tail.", "filler\n".repeat(fill)));
    d.settings.compat_mode = mode;
    let p = Paragraph::with_text(text, Default::default());
    let block = if in_cell {
        let mut t = Table::new(1, 1, 468.0);
        t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(p)];
        Block::Table(t)
    } else {
        Block::Para(p)
    };
    d.insert_block(StoryRef::Body, &Path::top(fill), block).unwrap();
    d
}

/// Lines of the test paragraph (block `fill`, inside the cell or the body paragraph) on each page
/// that holds some of it.
fn pieces(l: &DocLayout, fill: usize, in_cell: bool) -> Vec<usize> {
    l.pages
        .iter()
        .map(|p| {
            p.items
                .iter()
                .filter_map(|it| match it {
                    Placed::Lines { story: StoryRef::Body, path, l0, l1, .. }
                        if path.0.first().map(|&b| b as usize) == Some(fill) && (path.0.len() > 1) == in_cell =>
                    {
                        Some(l1 - l0)
                    }
                    _ => None,
                })
                .sum::<usize>()
        })
        .filter(|&n| n > 0)
        .collect()
}

/// Text that wraps into exactly `lines` lines in the cell (`in_cell`) or in the body.
fn text_of(lines: usize, in_cell: bool) -> String {
    for reps in 1..400 {
        let t = "cell words go on and on ".repeat(reps);
        let n: usize = pieces(&lay(&doc(0, &t, in_cell, 15)), 0, in_cell).iter().sum();
        if n == lines {
            return t;
        }
    }
    panic!("no text wraps into {lines} lines");
}

/// The pieces of the test paragraph for every filler count that puts it across the page foot.
fn splits(lines: usize, in_cell: bool, mode: u32) -> Vec<Vec<usize>> {
    let text = text_of(lines, in_cell);
    (20..80)
        .map(|fill| pieces(&lay(&doc(fill, &text, in_cell, mode)), fill, in_cell))
        .inspect(|p| assert_eq!(p.iter().sum::<usize>(), lines, "{p:?}"))
        .filter(|p| p.len() > 1)
        .collect()
}

#[test]
fn before_mode_15_a_cell_paragraph_leaves_a_lone_first_line_at_the_page_foot() {
    for mode in [11, 12, 14] {
        let s = splits(2, true, mode);
        assert!(s.contains(&vec![1, 1]), "mode {mode}: a 2-line cell paragraph never split 1 + 1: {s:?}");
        let s = splits(4, true, mode);
        assert!(s.contains(&vec![1, 3]), "mode {mode}: a 4-line cell paragraph never split 1 + 3: {s:?}");
    }
}

#[test]
fn before_mode_15_a_cell_paragraph_sends_a_lone_last_line_on() {
    for mode in [11, 12, 14] {
        let s = splits(4, true, mode);
        assert!(s.contains(&vec![3, 1]), "mode {mode}: a 4-line cell paragraph never split 3 + 1: {s:?}");
    }
}

#[test]
fn in_mode_15_a_cell_paragraph_keeps_widow_and_orphan_control() {
    for lines in [2, 3, 4, 5] {
        for s in splits(lines, true, 15) {
            assert!(s.iter().all(|&n| n >= 2), "{lines}-line cell paragraph split {s:?} in mode 15");
        }
    }
}

#[test]
fn before_mode_15_a_body_paragraph_keeps_widow_and_orphan_control() {
    for mode in [11, 14] {
        for s in splits(4, false, mode) {
            assert!(s.iter().all(|&n| n >= 2), "mode {mode}: 4-line body paragraph split {s:?}");
        }
    }
}

#[test]
fn a_word_97_2003_file_splits_cell_paragraphs_like_mode_11() {
    // Word's own PDFs of real .doc files split two-line cell paragraphs 1 + 1 across a page break,
    // as in a mode-11 .docx: the binary format keeps no widow/orphan control in cells.
    let splits_doc = |lines: usize| -> Vec<Vec<usize>> {
        let text = text_of(lines, true);
        let mut out = Vec::new();
        for fill in 20..80 {
            let mut d = doc(fill, &text, true, 11);
            d.settings.word97_binary = true;
            let p = pieces(&lay(&d), fill, true);
            assert_eq!(p.iter().sum::<usize>(), lines, "{p:?}");
            if p.len() > 1 && !out.contains(&p) {
                out.push(p);
            }
        }
        out
    };
    let s = splits_doc(2);
    assert!(s.contains(&vec![1, 1]), "a 2-line cell paragraph in a .doc never split 1 + 1: {s:?}");
    let s = splits_doc(4);
    assert!(s.contains(&vec![1, 3]), "a 4-line cell paragraph in a .doc never split 1 + 3: {s:?}");
    assert!(s.contains(&vec![3, 1]), "a 4-line cell paragraph in a .doc never split 3 + 1: {s:?}");
}
