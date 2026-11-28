//! A page or column break that opens a paragraph: the text after it starts at the paragraph's
//! first-line position (a hanging indent's outdent applies), not at the left indent. A break in the
//! middle of a paragraph still leaves a continuation line. Measured in Microsoft 365 Word, compatibility
//! modes 11 and 15: left indent 72 pt, hanging 72 pt, the text after an opening page break at the
//! page's left margin (72.0), after a mid-paragraph break at 144.0; in two columns the text after an
//! opening column break at the second column's left edge. Invented text only.

use super::*;
use wordcraft_doc::para::{COLUMN_BREAK, PAGE_BREAK};
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::section::Columns;

fn para(text: &str, hanging: bool) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps::default());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Exactly(14.0));
    if hanging {
        p.props.indent_left = Some(72.0);
        p.props.indent_first = Some(-72.0);
    }
    p
}

/// "Intro", then the hanging paragraph `text`.
fn doc(mode: u32, columns: u32, text: &str) -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = mode;
    d.last_section.columns = Columns { count: columns, space: 36.0, ..Columns::default() };
    d.body = vec![para("Intro", false), para(text, true)].into_iter().map(wordcraft_doc::para_block).collect();
    d
}

/// Caret x of character `at` of body paragraph 1.
fn x(d: &Document, at: usize) -> f32 {
    let mut c = LayoutCache::new();
    let l = layout(d, &mut c, &LayoutOptions::default());
    l.caret(&Pos::body(1, at)).expect("caret").x
}

/// x of the first character of the first column (page) or of the second column.
fn column_left(d: &Document, second: bool) -> f32 {
    let s = &d.last_section;
    let col_w = (s.page_w - s.margin_left - s.margin_right - 36.0) / 2.0;
    if second { s.margin_left + col_w + 36.0 } else { s.margin_left }
}

#[test]
fn text_after_an_opening_page_break_starts_at_the_first_line_position() {
    for mode in [11, 15] {
        let d = doc(mode, 1, &format!("{PAGE_BREAK}Table 2.\tSelected ship reports"));
        // Character 2 ('a' of "Table") against character 1 of the same text with no break.
        let plain = x(&doc(mode, 1, "Table 2.\tSelected ship reports"), 1);
        let got = x(&d, 2);
        assert!((got - plain).abs() < 0.05, "mode {mode}: 'a' at {got}, as a first line {plain} (Word: the page margin + 'T')");
        assert!(got < d.last_section.margin_left + 36.0, "mode {mode}: 'a' at {got} is near the margin, not one inch in");
    }
}

#[test]
fn text_after_a_page_break_in_the_middle_stays_a_continuation_line() {
    for mode in [11, 15] {
        let text = format!("Before words here.{PAGE_BREAK}Table 2.\tSelected ship reports");
        let at = text.find("Table").unwrap() + 1; // 'a'
        let d = doc(mode, 1, &text);
        let got = x(&d, at);
        let want_min = d.last_section.margin_left + 72.0;
        assert!(got > want_min && got < want_min + 20.0, "mode {mode}: 'a' at {got}, at the left indent (144 + 'T') as in Word");
    }
}

#[test]
fn text_after_an_opening_column_break_starts_at_the_columns_first_line_position() {
    for mode in [11, 15] {
        let d = doc(mode, 2, &format!("{COLUMN_BREAK}Table 2.\tSelected ship reports"));
        let plain = x(&doc(mode, 2, "Table 2.\tSelected ship reports"), 1) - column_left(&d, false);
        let got = x(&d, 2) - column_left(&d, true);
        assert!(
            (got - plain).abs() < 0.05,
            "mode {mode}: 'a' {got} into column 2, as a first line {plain} into column 1 (Word: column 2's left edge + 'T')"
        );
    }
}

#[test]
fn the_tab_after_an_opening_break_goes_to_the_hanging_indent() {
    // As a first line, "Table 2.<TAB>" tabs to the hanging indent at 72 pt from the margin.
    for mode in [11, 15] {
        let text = format!("{PAGE_BREAK}Table 2.\tSelected ship reports");
        let at = text.find("Selected").unwrap();
        let d = doc(mode, 1, &text);
        let got = x(&d, at) - d.last_section.margin_left;
        assert!((got - 72.0).abs() < 0.05, "mode {mode}: 'Selected' at {got} pt from the margin, 72 as in Word (144 - 72)");
    }
}
