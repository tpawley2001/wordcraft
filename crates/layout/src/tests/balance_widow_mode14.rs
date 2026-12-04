//! Balanced columns in documents in Word 2010's layout (compatibility mode 14) and widow/orphan
//! control (#6830). Measured in Word for Windows: one paragraph of `n` equal lines in a section of
//! `c` columns ended by a continuous break, on the first page. At mode 14 Word does not move a line
//! back into a middle column to fix a widow, leaving it a single line: it makes the columns taller
//! instead (five lines in three columns are 3+2, not 2+1+2), and a three-line paragraph, which
//! can't keep both rules, splits 2+1 rather than 1+1+1. Mode 15 and widow control off are as before.
use crate::*;
use wordcraft_doc::props::{LineSpacing, ParaProps};
use wordcraft_doc::section::{SectionProps, SectionStart};
use wordcraft_doc::{Pos, para_block};

const LINE: f32 = 14.0;

fn para(text: &str, widow_control: bool) -> Arc<Block> {
    let chr = wordcraft_doc::CharProps { font: Some("Source Sans 3".into()), size: Some(12.0), ..Default::default() };
    let mut p = Paragraph::with_text(text, chr);
    p.props = ParaProps {
        space_before: Some(0.0),
        space_after: Some(0.0),
        line_spacing: Some(LineSpacing::Exactly(LINE)),
        widow_control: Some(widow_control),
        ..Default::default()
    };
    para_block(p)
}

/// `k` lines, each ended by a line break: "P1", "P2"…, and the offsets where they start.
fn lines_text(k: usize) -> (String, Vec<usize>) {
    let text = (1..=k).map(|i| format!("P{i}")).collect::<Vec<_>>().join(&wordcraft_doc::para::LINE_BREAK.to_string());
    let breaks = text.char_indices().filter(|(_, ch)| *ch == wordcraft_doc::para::LINE_BREAK);
    let starts = std::iter::once(0).chain(breaks.map(|(i, ch)| i + ch.len_utf8())).collect();
    (text, starts)
}

/// Lines per column, left to right, of `before` one-line paragraphs and then one of `n` lines in
/// `cols` balanced columns, and the page count.
fn per_column(cols: u32, before: usize, n: usize, widow: bool, compat: u32) -> (Vec<usize>, usize) {
    crate::test_fonts();
    let mut d = Document::new();
    d.settings.compat_mode = compat;
    let mut s = SectionProps { start: SectionStart::Continuous, ..Default::default() };
    s.columns.count = cols;
    let mut body: Vec<Arc<Block>> = (0..before).map(|i| para(&format!("A{i}"), widow)).collect();
    let first = body.len();
    let (text, starts) = lines_text(n);
    body.push(para(&text, widow));
    let mark = body.len();
    body.push(para("", widow));
    body.push(para("After", widow));
    d.body = body;
    if let Some(Block::Para(p)) = d.body.get_mut(mark).map(Arc::make_mut) {
        p.section = Some(Box::new(s));
    }
    d.last_section.start = SectionStart::Continuous;
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let sp = SectionProps::default();
    let w = (sp.page_w - sp.margin_left - sp.margin_right - sp.gutter - sp.columns.space * (cols - 1) as f32) / cols as f32;
    let xs: Vec<f32> = (0..cols).map(|i| sp.margin_left + i as f32 * (w + sp.columns.space)).collect();
    let mut counts = vec![0; cols as usize];
    let mut ys = Vec::new();
    let positions = (0..before).map(|b| Pos::body(b, 0)).chain(starts.iter().map(|&o| Pos::body(first, o)));
    for pos in positions {
        let c = l.caret(&pos).unwrap();
        ys.push((c.x, c.top));
        let col = xs.iter().rposition(|e| *e <= c.x + 1.0).unwrap();
        counts[col] += 1;
    }
    // Every line is a line of its own.
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
    ys.dedup();
    assert_eq!(ys.len(), before + n, "{n} lines in {cols} columns");
    (counts, l.pages.len())
}

fn cols_of(cols: u32, n: usize, widow: bool, compat: u32) -> Vec<usize> {
    let (v, pages) = per_column(cols, 0, n, widow, compat);
    assert_eq!(pages, 1, "{n} lines in {cols} columns");
    v
}

#[test]
fn three_columns_with_widow_control_grow_rather_than_leave_a_middle_column_one_line() {
    let want: [&[usize]; 8] = [&[1, 1, 0], &[2, 1, 0], &[2, 2, 0], &[3, 2, 0], &[2, 2, 2], &[3, 2, 2], &[3, 3, 2], &[3, 3, 3]];
    for (i, w) in want.iter().enumerate() {
        let n = i + 2;
        assert_eq!(cols_of(3, n, true, 14), *w, "{n} lines");
    }
}

#[test]
fn two_columns_with_widow_control_balance_as_before() {
    let want: [&[usize]; 8] = [&[1, 0], &[1, 1], &[2, 1], &[2, 2], &[3, 2], &[3, 3], &[4, 3], &[4, 4]];
    for (i, w) in want.iter().enumerate() {
        let n = i + 1;
        assert_eq!(cols_of(2, n, true, 14), *w, "{n} lines");
    }
}

#[test]
fn three_columns_without_widow_control_balance_as_before() {
    assert_eq!(cols_of(3, 3, false, 14), [1, 1, 1]);
    assert_eq!(cols_of(3, 5, false, 14), [2, 2, 1]);
    assert_eq!(cols_of(3, 6, false, 14), [2, 2, 2]);
}

#[test]
fn mode_15_keeps_its_own_balance() {
    assert_eq!(cols_of(3, 3, true, 15), [3, 0, 0]);
    assert_eq!(cols_of(3, 5, true, 15), [3, 2, 0]);
}

// From the issue: a two-line paragraph after a one-line one goes whole to the second column.
#[test]
fn a_two_line_paragraph_after_one_line_goes_whole_to_the_second_column() {
    assert_eq!(per_column(2, 1, 2, true, 14), (vec![1, 2], 1));
}

// From the issue: the last three lines of a paragraph begun on the page before are two and one.
#[test]
fn a_three_line_tail_from_the_page_before_is_two_and_one() {
    crate::test_fonts();
    let mut d = Document::new();
    d.settings.compat_mode = 14;
    let mut s = SectionProps { start: SectionStart::Continuous, ..Default::default() };
    s.columns.count = 3;
    let per_col = ((s.page_h - s.margin_top - s.margin_bottom) / LINE).floor() as usize;
    // Two lines of the paragraph close the first page.
    let fillers = 3 * per_col - 2;
    let mut body: Vec<Arc<Block>> = (0..fillers).map(|i| para(&format!("r{i}"), true)).collect();
    let (text, starts) = lines_text(5);
    body.push(para(&text, true));
    body.push(para("", true));
    body.push(para("After", true));
    d.body = body;
    if let Some(Block::Para(p)) = d.body.get_mut(fillers + 1).map(Arc::make_mut) {
        p.section = Some(Box::new(s));
    }
    d.last_section.start = SectionStart::Continuous;
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let carets: Vec<_> = starts.iter().map(|&o| l.caret(&Pos::body(fillers, o)).unwrap()).collect();
    assert_eq!(carets.iter().map(|c| c.page).collect::<Vec<_>>(), [0, 0, 1, 1, 1]);
    let tail = &carets[2..];
    // Lines 3 and 4 one above the other in the first column, line 5 at the top of the next.
    assert!((tail[0].x - tail[1].x).abs() < 0.5 && tail[1].top > tail[0].top, "{tail:?}");
    assert!(tail[2].x > tail[1].x + 1.0 && (tail[2].top - tail[0].top).abs() < 0.5, "{tail:?}");
}
