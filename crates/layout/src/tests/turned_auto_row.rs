//! A table row with no height whose only cell holds turned (top-to-bottom) text. Turned text
//! never makes a row taller, but Word doesn't collapse such a row either: it is as tall as one
//! line, the line of the cell's last paragraph mark, plus that paragraph's space after; its space
//! before, the other paragraphs and the length of the text don't count. Measured in Microsoft 365
//! Word for Windows on its PDFs: a one-cell fixed table 288 pt wide with 0.5 pt single borders
//! (1.03 pt of each row is the borders), Times New Roman 12 pt single, after 0: 15.99 pt for one,
//! two or three paragraphs, an empty cell or 40 words; 11.07 pt at 8 pt; 26.07 pt with 10 pt
//! after; 31.11 pt double; 21.03 pt for an exact or at-least 20 pt line. The expected heights
//! here come from the row an upright cell holding one empty paragraph like the last one gives,
//! as the line height is this layout's own (with the test fonts).

use super::*;
use wordcraft_doc::props::{HeightRule, LineSpacing};

const WIDTH: f32 = 288.0;
const TOL: f32 = 0.75;

#[derive(Clone, Copy)]
struct P<'a> {
    text: &'a str,
    /// Size of the text's run and of the mark (`None`: no run properties).
    size: Option<f32>,
    mark: Option<f32>,
    before: f32,
    after: f32,
    line: LineSpacing,
}

/// A 12 pt paragraph, single, no space before or after.
fn std(text: &str) -> P<'_> {
    P { text, size: Some(12.0), mark: Some(12.0), before: 0.0, after: 0.0, line: LineSpacing::Multiple(1.0) }
}

fn chr(size: Option<f32>) -> wordcraft_doc::CharProps {
    match size {
        Some(s) => wordcraft_doc::CharProps { font: Some("Times New Roman".into()), size: Some(s), ..Default::default() },
        None => wordcraft_doc::CharProps::default(),
    }
}

fn para(p: P<'_>) -> wordcraft_doc::Paragraph {
    let mut q = wordcraft_doc::Paragraph::with_text(p.text, chr(p.size));
    q.mark = chr(p.mark);
    q.props.space_before = Some(p.before);
    q.props.space_after = Some(p.after);
    q.props.line_spacing = Some(p.line);
    q
}

/// "BEFORE", a one-cell table (turned `turn`, holding `paras`, row height `height`), "AFTER".
fn doc(paras: &[P<'_>], turn: TextDirection, height: Option<(f32, HeightRule)>) -> Document {
    let mut d = Document::new();
    let mut t = Table::new(1, 1, WIDTH);
    t.props.style = None;
    t.props.width = Some(WIDTH);
    t.grid = vec![WIDTH];
    if let Some(row) = t.rows.first_mut() {
        if let Some((h, rule)) = height {
            row.props.height = Some(h);
            row.props.height_rule = rule;
        }
        if let Some(cell) = row.cells.first_mut() {
            cell.props.width = Some(WIDTH);
            cell.props.text_direction = turn;
            let b = Some(Border::single(0.5));
            cell.props.borders = Some(Borders { top: b, bottom: b, left: b, right: b, ..Default::default() });
            cell.blocks = paras.iter().map(|p| wordcraft_doc::para_block(para(*p))).collect();
        }
    }
    d.body = vec![wordcraft_doc::para_block(para(std("BEFORE"))), Arc::new(Block::Table(t)), wordcraft_doc::para_block(para(std("AFTER")))];
    d
}

fn row_height(d: &Document) -> f32 {
    crate::test_fonts();
    let l = lay(d);
    l.pages[0]
        .items
        .iter()
        .find_map(|i| match i {
            Placed::Cell { rect, row: 0, cell: 0, .. } => Some(rect.h),
            _ => None,
        })
        .expect("the table's cell")
}

fn turned(paras: &[P<'_>]) -> f32 {
    row_height(&doc(paras, TextDirection::Down, None))
}

/// The row an upright cell holding one empty paragraph like `last` (no space before) gives.
fn mark_row(last: P<'_>) -> f32 {
    row_height(&doc(&[P { text: "", before: 0.0, ..last }], TextDirection::Horizontal, None))
}

fn near(what: &str, got: f32, want: f32) {
    assert!((got - want).abs() <= TOL, "{what}: row {got} pt, expected {want} pt");
}

#[test]
fn one_turned_paragraph_is_one_line_tall() {
    let h = turned(&[std("ab")]);
    near("y1", h, mark_row(std("ab")));
    assert!(h > 10.0, "y1: the row is a line tall, not collapsed: {h}");
}

#[test]
fn paragraph_count_does_not_matter() {
    let one = turned(&[std("ab")]);
    near("y2", turned(&[std("ab"), std("cd")]), one);
    near("y4", turned(&[std("ab"), std("cd"), std("ef")]), one);
}

#[test]
fn smaller_mark_gives_a_shorter_row() {
    let small = P { size: Some(8.0), mark: Some(8.0), ..std("ab") };
    let h = turned(&[small, P { text: "cd", ..small }]);
    near("y3", h, mark_row(small));
    assert!(h < turned(&[std("ab")]) - 3.0, "y3: an 8 pt mark's row is shorter than a 12 pt one's: {h}");
}

#[test]
fn only_the_last_mark_counts() {
    let big = P { size: Some(24.0), mark: Some(24.0), ..std("ab") };
    near("y9", turned(&[big, std("cd")]), turned(&[std("ab")]));
    // The mark counts, not the text.
    near("text 24 pt, mark 12 pt", turned(&[P { size: Some(24.0), ..std("ab") }]), turned(&[std("ab")]));
    // A last paragraph without run properties is measured like any other.
    near("y7", turned(&[std("ab"), P { size: None, mark: None, ..std("cd") }]), mark_row(P { size: None, mark: None, ..std("cd") }));
}

#[test]
fn space_after_counts() {
    let after = P { after: 10.0, ..std("ab") };
    let h = turned(&[after, P { text: "cd", ..after }]);
    near("y5", h, mark_row(after));
    near("y5 - y1", h - turned(&[std("ab")]), 10.0);
}

#[test]
fn space_before_is_ignored() {
    let one = turned(&[std("ab")]);
    near("y6", turned(&[P { before: 6.0, ..std("ab") }]), one);
    let before = P { before: 10.0, ..std("ab") };
    near("z8", turned(&[before, P { text: "cd", ..before }]), one);
}

#[test]
fn double_spacing_doubles_the_line() {
    let double = P { line: LineSpacing::Multiple(2.0), ..std("ab") };
    let h = turned(&[double]);
    near("z5", h, mark_row(double));
    assert!(h > turned(&[std("ab")]) + 8.0, "z5: a double line is taller than a single one: {h}");
}

#[test]
fn exact_and_at_least_lines_set_the_row() {
    // Word: 21.03 pt, the 20 pt line and the borders.
    let exact = turned(&[P { line: LineSpacing::Exactly(20.0), ..std("ab") }]);
    near("z6", exact, 21.03);
    let at_least = turned(&[P { line: LineSpacing::AtLeast(20.0), ..std("ab") }]);
    near("z7", at_least, 21.03);
}

#[test]
fn empty_turned_cell_is_one_line_tall() {
    near("xi", turned(&[std("")]), turned(&[std("ab")]));
}

#[test]
fn long_turned_text_does_not_grow_the_row() {
    let words: Vec<String> = (0..40).map(|i| format!("turned{i}")).collect();
    let text = words.join(" ");
    near("40 words", turned(&[std(&text)]), turned(&[std("ab")]));
}

#[test]
fn at_least_row_keeps_its_height_with_long_turned_text() {
    // #5634: a row at least 50 pt holding 80 turned words stays 50 pt (plus its borders).
    let words: Vec<String> = (0..80).map(|i| format!("word{i}")).collect();
    let text = words.join(" ");
    let h = row_height(&doc(&[std(&text)], TextDirection::Down, Some((50.0, HeightRule::AtLeast))));
    assert!((50.0..=52.0).contains(&h), "at least 50 pt row with 80 turned words: {h}");
}
