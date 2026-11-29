//! A table cell paragraph whose ONLY custom tab stop is a decimal tab lines its text up on that
//! stop without a typed tab, as Word does ([MS-OI29500] note on ECMA-376 Part 1 Section 17.18.84
//! ST_TabJc; measured in Word for Windows 16.0 on Courier New 12 RTF tables, decimal stop 1 in
//! from the cell's text edge): '12.5' and '1234.75' put the '.' on the stop, '7' ends on it,
//! 'Total 34.5' puts 34.5's '.' on it, 'abc' (no number) ends on it. A second stop, a single right
//! stop, or a paragraph outside a table: no implicit tab, text at the left edge.

use super::lay;
use crate::Document;
use crate::display::{self, Draw};
use wordcraft_doc::props::{LineSpacing, TabAlign, TabLeader, TabStop};
use wordcraft_doc::{Block, CharProps, Paragraph, Path, StoryRef, Table, para_block};

const CW: f32 = 7.2; // Courier New 12 advance

fn stop(pos: f32, align: TabAlign) -> TabStop {
    TabStop { pos, align, leader: TabLeader::None }
}

fn para(text: &str, tabs: Vec<TabStop>) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps { font: Some("Courier New".into()), size: Some(12.0), ..Default::default() });
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    p.props.tabs = Some(tabs);
    p
}

/// A two-column table (144 pt each); column 2 of row i holds `rows[i]`; then `after` in the body.
fn draws(rows: Vec<Paragraph>, after: Paragraph) -> Vec<Draw> {
    crate::test_fonts();
    let mut d = Document::new();
    d.body = vec![para_block(after)];
    let mut t = Table::new(rows.len(), 2, 288.0);
    t.grid = vec![144.0, 144.0];
    for (row, p) in t.rows.iter_mut().zip(rows) {
        row.cells[0].blocks = vec![para_block(para("A", Vec::new()))];
        row.cells[1].blocks = vec![para_block(p)];
    }
    d.insert_block(StoryRef::Body, &Path::top(0), Block::Table(t)).unwrap();
    let l = lay(&d);
    display::page_display(&d, &l.pages[0], &display::DisplayOptions::default())
}

/// The x of the first glyph showing the first character of `needle`.
fn x_of(items: &[Draw], needle: &str) -> f32 {
    for it in items {
        if let Draw::Glyphs { glyphs, text, ranges, .. } = it
            && let Some(at) = text.find(needle)
        {
            if let Some(i) = ranges.iter().position(|r| r.start <= at && at < r.end.max(r.start + 1)) {
                return glyphs[i].1;
            }
            if text.starts_with(needle) {
                return glyphs[0].1;
            }
        }
    }
    panic!("{needle:?} is not drawn: {items:?}")
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.1
}

fn dec() -> Vec<TabStop> {
    vec![stop(72.0, TabAlign::Decimal)]
}

#[test]
fn a_lone_decimal_stop_in_a_cell_aligns_numbers_without_a_tab() {
    let rows = vec![para("Z", Vec::new()), para("12.5", dec()), para("1234.75", dec()), para("9", dec())];
    let items = draws(rows, para("end", Vec::new()));
    let z = x_of(&items, "Z");
    // Word: cell text edge 221.45; 12.5 at 279.05, 1234.75 at 264.65, 7 at 286.25 (decimal at 293.45).
    assert!(near(x_of(&items, "12.5") - z, 72.0 - 2.0 * CW), "'.' of 12.5 on the stop");
    assert!(near(x_of(&items, "1234.75") - z, 72.0 - 4.0 * CW), "'.' of 1234.75 on the stop");
    assert!(near(x_of(&items, "9") - z, 72.0 - CW), "9 ends on the stop (Word measured with 7)");
}

#[test]
fn text_before_the_number_and_text_without_one() {
    let rows = vec![para("Z", Vec::new()), para("Total 34.5", dec()), para("abc", dec())];
    let items = draws(rows, para("end", Vec::new()));
    let z = x_of(&items, "Z");
    // Word: Total at 235.85, 34.5 at 279.05; abc 271.85..293.45.
    assert!(near(x_of(&items, "Total") - z, 72.0 - 8.0 * CW), "Total 34.5 with 34.5's '.' on the stop");
    assert!(near(x_of(&items, "34.5") - z, 72.0 - 2.0 * CW));
    assert!(near(x_of(&items, "abc") - z, 72.0 - 3.0 * CW), "abc ends on the stop");
}

#[test]
fn only_a_single_decimal_stop_in_a_cell_does_it() {
    let rows = vec![
        para("Z", Vec::new()),
        para("56.5", vec![stop(72.0, TabAlign::Decimal), stop(108.0, TabAlign::Left)]),
        para("78.5", vec![stop(72.0, TabAlign::Right)]),
    ];
    let mut body = para("90.5", dec());
    body.props.indent_left = Some(0.0);
    let items = draws(rows, body);
    let z = x_of(&items, "Z");
    // Word: both at the cell's text edge 221.45; the body paragraph at the margin 72.02.
    assert!(near(x_of(&items, "56.5"), z), "a decimal stop with another stop: no implicit tab");
    assert!(near(x_of(&items, "78.5"), z), "a lone right stop: no implicit tab");
    let body_x = x_of(&items, "90.5");
    let a = x_of(&items, "A");
    assert!(body_x < a + 1.0, "outside a table: no implicit tab (at the margin, left of the first cell's text {a}): {body_x}");
}
