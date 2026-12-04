//! Where the text after a balanced column section starts in Word 2010's layout (compatibility
//! mode 14 or lower, #6833). Word counts only part of the last paragraph's space after there:
//! with `N` lines of height `L` on the page, space after `S` and `cu = min(columns, N)` columns
//! used, it takes `H = (N·L + S) / cu`, raised a line at a time until greedily filled columns of
//! that height hold the lines. The next section starts at `max(lowest line, min(H, lowest column
//! bottom with the space after))` below the section's top. Measured in Word for Windows with 11 pt
//! and 16 pt text in two and three columns; mode 15 keeps the whole space after.
use crate::*;
use wordcraft_doc::para::LINE_BREAK;
use wordcraft_doc::para_block;
use wordcraft_doc::props::{LineSpacing, ParaProps};
use wordcraft_doc::section::{Columns, SectionProps, SectionStart};

struct Case {
    lines: usize,
    cols: u32,
    after: f32,
    compat: u32,
    exact: Option<f32>,
}

fn case(lines: usize, cols: u32, after: f32) -> Case {
    Case { lines, cols, after, compat: 14, exact: None }
}

fn chr() -> CharProps {
    CharProps { font: Some("Source Sans 3".into()), size: Some(11.0), ..Default::default() }
}

/// A paragraph of `k` lines, each but the last ended by a line break.
fn text(k: usize) -> String {
    (1..=k).map(|i| format!("Line {i}")).collect::<Vec<_>>().join(&LINE_BREAK.to_string())
}

fn build(c: &Case) -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    d.settings.compat_mode = c.compat;
    let mut p = Paragraph::with_text(&text(c.lines), chr());
    p.props = ParaProps {
        space_before: Some(0.0),
        space_after: Some(c.after),
        widow_control: Some(false),
        line_spacing: c.exact.map(LineSpacing::Exactly),
        ..Default::default()
    };
    p.mark = chr();
    p.section = Some(Box::new(SectionProps {
        start: SectionStart::Continuous,
        columns: Columns { count: c.cols, space: 36.0, ..Columns::default() },
        ..Default::default()
    }));
    let mut marker = Paragraph::with_text("MARKER", chr());
    marker.props = ParaProps { space_before: Some(0.0), space_after: Some(0.0), ..Default::default() };
    marker.mark = chr();
    d.body = vec![para_block(p), para_block(marker)];
    d.last_section.start = SectionStart::Continuous;
    d
}

/// Each line of the columns' paragraph: (left edge, top, height); and the MARKER line's top.
fn measure(c: &Case) -> (Vec<(f32, f32, f32)>, f32) {
    let l = layout(&build(c), &mut LayoutCache::new(), &LayoutOptions::default());
    assert_eq!(l.pages.len(), 1);
    let mut lines = Vec::new();
    let mut marker = None;
    for it in &l.pages[0].items {
        if let Placed::Lines { story: StoryRef::Body, path, para, l0, l1, x, y, .. } = it {
            let f = &para.lines[*l0];
            match path.0.as_slice() {
                [0] => lines.extend(para.lines[*l0..*l1].iter().map(|ln| (*x, y + ln.top - f.top, ln.height))),
                [1] => marker = Some(*y),
                _ => {}
            }
        }
    }
    (lines, marker.expect("MARKER laid out"))
}

/// The lines per column, left to right.
fn arrangement(lines: &[(f32, f32, f32)]) -> Vec<usize> {
    let mut out: Vec<(f32, usize)> = Vec::new();
    for &(x, ..) in lines {
        match out.last_mut() {
            Some((lx, n)) if (*lx - x).abs() < 0.5 => *n += 1,
            _ => out.push((x, 1)),
        }
    }
    out.into_iter().map(|(_, n)| n).collect()
}

/// Word's rule for `per_col` lines of height `l` (equal lines) in `cols` columns.
fn rule(per_col: &[usize], cols: usize, l: f32, after: f32) -> f32 {
    let n: usize = per_col.iter().sum();
    let cu = cols.min(n);
    let mut h = (n as f32 * l + after) / cu as f32;
    // Greedy columns of `h` hold `floor(h / l)` lines each.
    while ((h + 0.01) / l).floor() as usize * cu < n {
        h += l;
    }
    let lines = *per_col.iter().max().unwrap() as f32 * l;
    let bottom = per_col.iter().rev().find(|k| **k > 0).map(|k| *k as f32 * l + after).unwrap().max(lines);
    lines.max(h.min(bottom))
}

/// The next section's start below the first line's top, checked against the rule.
fn check(c: Case, want: &[usize]) {
    let (lines, marker) = measure(&c);
    let per_col = arrangement(&lines);
    assert_eq!(per_col, want, "{} lines in {} columns, {} pt after: arrangement", c.lines, c.cols, c.after);
    let l = lines[0].2;
    assert!(lines.iter().all(|ln| (ln.2 - l).abs() < 0.01), "lines of one height");
    let start = marker - lines[0].1;
    let expect = rule(want, c.cols as usize, l, c.after);
    assert!(
        (start - expect).abs() < 0.3,
        "{} lines in {} columns, {} pt after (L = {l}): next section at {start}, Word's rule {expect}",
        c.lines,
        c.cols,
        c.after
    );
}

#[test]
fn two_columns_one_line_each_count_half_the_space_after() {
    for after in [0.0, 10.0, 24.0] {
        check(case(2, 2, after), &[1, 1]);
    }
    // The values the rule gives here: L, and L plus half the space after.
    let (lines, marker) = measure(&case(2, 2, 10.0));
    assert!((marker - lines[0].1 - (lines[0].2 + 5.0)).abs() < 0.3);
}

#[test]
fn two_and_one_lines_end_at_the_column_height_or_the_lines() {
    for after in [6.0, 20.0, 30.0] {
        check(case(3, 2, after), &[2, 1]);
    }
}

#[test]
fn two_and_two_lines_count_half_the_space_after() {
    check(case(4, 2, 16.0), &[2, 2]);
}

#[test]
fn a_single_line_keeps_all_its_space_after() {
    check(case(1, 2, 30.0), &[1]);
}

#[test]
fn three_columns() {
    check(case(2, 3, 16.0), &[1, 1]);
    for after in [8.0, 16.0, 30.0] {
        check(case(4, 3, after), &[2, 2]);
    }
}

#[test]
fn exact_line_spacing_counts_half_the_space_after() {
    let c = Case { exact: Some(14.0), ..case(2, 2, 10.0) };
    let (lines, marker) = measure(&c);
    assert_eq!(arrangement(&lines), [1, 1]);
    assert!((lines[0].2 - 14.0).abs() < 0.01);
    assert!((marker - lines[0].1 - 19.0).abs() < 0.3, "next section at {}", marker - lines[0].1);
}

#[test]
fn compatibility_mode_15_keeps_the_whole_space_after() {
    let (lines, marker) = measure(&Case { compat: 15, ..case(2, 2, 10.0) });
    let lowest = lines.iter().map(|ln| ln.1 + ln.2).fold(f32::MIN, f32::max);
    assert!((marker - (lowest + 10.0)).abs() < 0.3, "next section {} below the lowest line", marker - lowest);
}
