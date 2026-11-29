//! Neighbouring paragraphs with the same borders join in one box when their leftmost text edges
//! (`min(left indent, left indent + first-line indent)`) and right indents are equal, as Microsoft
//! 365 Word draws them (synthetic RTF probes, Nov 2026: box border 2.25 pt, Times New Roman 11).
//! A hanging-indent paragraph between two plain ones stays in their box; a plain left indent, or
//! a hanging paragraph whose hanging line starts further in, makes a box of its own.

use super::lay;
use crate::{Document, Placed};
use wordcraft_doc::props::{Border, Borders};
use wordcraft_doc::{Path, StoryRef};

/// (left, first, right) indents in points.
type Ind = (f32, f32, f32);

/// Lays out A, B, C (B's text `b`, empty for an empty paragraph), all with the same box border, A
/// and C indented `ac`, B indented `b_ind`; returns the number of horizontal border lines drawn.
fn horizontal_rules(ac: Ind, b_ind: Ind, b: &str) -> usize {
    crate::test_fonts();
    let mut d = Document::from_text(&format!("Alpha line.\n{b}\nGamma line."));
    let tb = Some(Border { space: 1.0, ..Border::single(2.25) });
    let side = Some(Border { space: 4.0, ..Border::single(2.25) });
    for (i, ind) in [ac, b_ind, ac].into_iter().enumerate() {
        let p = d.para_mut(StoryRef::Body, &Path::top(i)).unwrap();
        p.props.borders = Some(Borders { top: tb, bottom: tb, left: side, right: side, ..Borders::default() });
        (p.props.indent_left, p.props.indent_first, p.props.indent_right) = (Some(ind.0), Some(ind.1), Some(ind.2));
        (p.props.space_before, p.props.space_after) = (Some(0.0), Some(0.0));
    }
    let l = lay(&d);
    l.pages[0].items.iter().filter(|i| matches!(i, Placed::Rule { y0, y1, .. } if (y0 - y1).abs() < 0.01)).count()
}

const PLAIN: Ind = (0.0, 0.0, 0.0);
const LONG: &str = "Beta hanging, long enough to wrap onto a second line so the hanging indent shows where the border box sits on the page, and then some more words.";

#[test]
fn a_hanging_paragraph_whose_hanging_line_meets_the_margin_joins_the_box() {
    // probes b2, b10, b1: Word draws one box (top and bottom lines only).
    assert_eq!(horizontal_rules(PLAIN, (22.5, -22.5, 0.0), "Beta hanging."), 2, "b2");
    assert_eq!(horizontal_rules(PLAIN, (22.5, -22.5, 0.0), LONG), 2, "b10");
    assert_eq!(horizontal_rules(PLAIN, (22.5, -22.5, 0.0), ""), 2, "b1: empty paragraph");
}

#[test]
fn a_first_line_indent_keeps_the_box() {
    // probe b5 (already right): left edge 0 on both.
    assert_eq!(horizontal_rules(PLAIN, (0.0, 22.5, 0.0), "Beta first."), 2, "b5");
}

#[test]
fn hanging_paragraphs_with_the_same_leftmost_edge_join() {
    // probe b9: A and C (22.5, -22.5), B (45, -45): every leftmost edge is 0.
    assert_eq!(horizontal_rules((22.5, -22.5, 0.0), (45.0, -45.0, 0.0), "Beta hanging."), 2, "b9");
}

#[test]
fn a_different_leftmost_edge_or_right_indent_makes_its_own_box() {
    // probes b3, b4, b7, b8, b6: Word draws A, B and C as three boxes (6 horizontal lines).
    assert!(horizontal_rules(PLAIN, (22.5, 0.0, 0.0), "Beta indented.") > 2, "b3");
    assert!(horizontal_rules(PLAIN, (22.5, 0.0, 0.0), "") > 2, "b4: empty paragraph");
    assert!(horizontal_rules(PLAIN, (45.0, -22.5, 0.0), "Beta hanging.") > 2, "b7: hanging line at 22.5");
    assert!(horizontal_rules((22.5, 0.0, 0.0), (22.5, -22.5, 0.0), "Beta hanging.") > 2, "b8: same left indent, edges 22.5 vs 0");
    assert!(horizontal_rules(PLAIN, (0.0, 0.0, 22.5), "Beta right.") > 2, "b6: right indent");
}
