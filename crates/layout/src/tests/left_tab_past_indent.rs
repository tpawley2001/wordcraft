//! A custom left tab stop past the paragraph's right indent. Word uses the stop (the text after
//! the tab goes there, on the same line) in every compatibility mode when the stop is inside the
//! right margin, and before mode 15 even when it is at or past the margin. Only in mode 15 does a
//! stop at or past the margin wrap the tab (#1840). Old tables of contents rely on this: their
//! TOC styles have a right indent and a dot-leader left stop between it and the margin.
//!
//! Measured in Microsoft 365 Word (DOCX probes, Letter, 90 pt margins, 36 pt right indent,
//! Times New Roman 12 pt, `Overview<tab>1`; positions from the left margin):
//!
//! | stop | mode 11 | mode 14 | mode 15 |
//! |---|---|---|---|
//! | 414 (past the indent, inside the margin) | `1` at 414, same line | same | same |
//! | 432 (at the margin) | `1` at 432, same line | same | wraps |
//! | 450 (past the margin) | `1` at 450, same line | same | wraps |
//! | 350 then 414, `Overview<tab>A<tab>1` | `1` at 414, same line | same | same |
//!
//! Here the page is Letter with 72 pt margins (column 468 pt wide) and a 36 pt right indent
//! (right edge 432), so the same cases are stops at 450, 468 and 486.

use crate::*;
use wordcraft_doc::Pos;
use wordcraft_doc::props::{TabAlign, TabLeader, TabStop};

fn left(pos: f32, leader: TabLeader) -> TabStop {
    TabStop { pos, align: TabAlign::Left, leader }
}

fn doc(text: &str, mode: u32, tabs: Vec<TabStop>) -> Document {
    let mut d = Document::from_text(text);
    d.settings.compat_mode = mode;
    d.format_paragraphs(&Pos::body(0, 0), &Pos::body(0, 0), &|p| {
        p.indent_right = Some(36.0);
        p.tabs = Some(tabs.clone());
    })
    .unwrap();
    d
}

/// Page x of the caret before `text[at]` and whether it is on the paragraph's first line.
fn place(text: &str, mode: u32, tabs: Vec<TabStop>, at: usize) -> (f32, bool) {
    let d = doc(text, mode, tabs);
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let first = l.caret(&Pos::body(0, 0)).unwrap();
    let c = l.caret(&Pos::body(0, at)).unwrap();
    (c.x, (c.top - first.top).abs() < 0.5)
}

const TEXT: &str = "Overview\t1";
const NUM: usize = 9;

#[test]
fn a_left_stop_between_the_right_indent_and_the_margin_is_used_in_every_mode() {
    for mode in [11, 12, 14, 15] {
        let (x, same) = place(TEXT, mode, vec![left(450.0, TabLeader::Dot)], NUM);
        assert!(same, "mode {mode}: the page number stays on the entry's line");
        assert!((x - 522.0).abs() < 0.5, "mode {mode}: the number starts at the stop (page x 522): {x}");
    }
}

#[test]
fn a_left_stop_at_the_margin_is_used_before_mode_15() {
    for mode in [11, 12, 14] {
        let (x, same) = place(TEXT, mode, vec![left(468.0, TabLeader::Dot)], NUM);
        assert!(same, "mode {mode}: the page number stays on the entry's line");
        assert!((x - 540.0).abs() < 0.5, "mode {mode}: the number starts at the stop (page x 540): {x}");
    }
}

#[test]
fn a_left_stop_past_the_margin_is_used_before_mode_15() {
    for mode in [11, 14] {
        let (x, same) = place(TEXT, mode, vec![left(486.0, TabLeader::None)], NUM);
        assert!(same, "mode {mode}: the number stays on the line, running into the margin");
        assert!((x - 558.0).abs() < 0.5, "mode {mode}: the number starts at the stop (page x 558): {x}");
    }
}

#[test]
fn in_mode_15_a_left_stop_at_or_past_the_margin_still_wraps() {
    for stop in [468.0, 486.0] {
        let (_, same) = place(TEXT, 15, vec![left(stop, TabLeader::Dot)], NUM);
        assert!(!same, "stop {stop}: the tab wraps (#1840), so the number is not on the first line");
    }
}

#[test]
fn a_second_stop_past_the_right_indent_after_a_stop_inside_it_is_used() {
    let text = "Overview\tA\t1";
    for mode in [11, 15] {
        let tabs = vec![left(350.0, TabLeader::None), left(450.0, TabLeader::Dot)];
        let (a, a_same) = place(text, mode, tabs.clone(), 9);
        let (x, same) = place(text, mode, tabs, 11);
        assert!(a_same && (a - 422.0).abs() < 0.5, "mode {mode}: A at the first stop (page x 422): {a}");
        assert!(same && (x - 522.0).abs() < 0.5, "mode {mode}: 1 at the second stop on the same line (page x 522): {x}");
    }
}
