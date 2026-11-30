//! Tabs beside a floating object, as in Word (from storytold/wordcraft#6576 and #6628).

use super::*;

/// A right tab at the right margin keeps its text there when a left stop before it lies behind a
/// centred floating object: the tab starts the span that reaches the stop rather than the one the
/// object leaves, so the text ends on the margin instead of beginning beside the object (#3409).
/// Measured in Word for Windows (compatibility mode 15) with a footer of `[Date]`, three tabs and
/// `Page 1 of 1` on a 595.3 x 841.9 pt page with 56.7 pt margins, stops at 143.5 and 318.95 and a
/// right stop at 481.9 (the right margin), and a 157.5 x 43.1 pt tightly wrapped object centred
/// in the column: the text ends on the right margin whether the object is there or not.
#[test]
fn a_right_tab_at_the_margin_keeps_its_text_there_beside_a_float() {
    use wordcraft_doc::para::{Anchor, Float, Wrap};
    use wordcraft_doc::props::{TabAlign, TabLeader, TabStop};
    let stop = |pos: f32, align: TabAlign| TabStop { pos, align, leader: TabLeader::None };
    // Where the paragraph's text ends, with the object and without it.
    let text_end = |float: bool| {
        let mut d = Document::from_text("[Date]\t\t\tPage 1 of 1");
        d.last_section.page_w = 595.3;
        d.last_section.margin_left = 56.7;
        d.last_section.margin_right = 56.7;
        d.format_paragraphs(&Pos::body(0, 0), &Pos::body(0, 0), &|p| {
            p.tabs = Some(vec![stop(143.5, TabAlign::Left), stop(318.95, TabAlign::Left), stop(481.9, TabAlign::Right)]);
        })
        .unwrap();
        if float {
            // Centred in the column, leaving the spans 0..153.21 and 328.69..481.9: the second
            // stop lies behind it, the right one past it.
            let f = Float { wrap: Wrap::Tight, h_rel: Anchor::Column, v_rel: Anchor::Paragraph, x: 162.21, dist: 9.0, ..Default::default() };
            d.insert_object(&Pos::body(0, 0), rect_shape(157.48, 43.09, f), &Default::default()).unwrap();
        }
        let l = lay(&d);
        let Some(para) = l.pages[0].items.iter().find_map(|i| if let Placed::Lines { para, .. } = i { Some(para.clone()) } else { None }) else {
            panic!("no lines")
        };
        para.lines.last().and_then(|ln| ln.xs.last().copied()).unwrap_or(-1.0)
    };
    for float in [false, true] {
        let end = text_end(float);
        assert!((end - 481.9).abs() < 0.5, "object {float}: the text ends at {end}, not on the right stop at 481.9");
    }
}

/// Beside a floating object the wrapped tab doesn't start its text in the span on the object's
/// far side: like Word, it goes to the first line clear of the object, and its text starts at the
/// indent there (#6577).
#[test]
fn left_tab_past_the_right_indent_beside_a_float_moves_clear_of_it() {
    use wordcraft_doc::props::{TabAlign, TabLeader, TabStop};
    crate::test_fonts();
    let mut d = Document::from_text("Name\tPage");
    d.format_paragraphs(&Pos::body(0, 0), &Pos::body(0, 0), &|p| {
        p.tabs = Some(vec![TabStop { pos: 500.0, align: TabAlign::Left, leader: TabLeader::None }])
    })
    .unwrap();
    // A box in the middle of the column, anchored after the text so the offsets stay those of
    // "Name\tPage": the rows beside it have a span on each side.
    let float = wordcraft_doc::para::Float {
        wrap: wordcraft_doc::para::Wrap::Square,
        h_rel: wordcraft_doc::para::Anchor::Column,
        v_rel: wordcraft_doc::para::Anchor::Paragraph,
        x: 184.0,
        y: 0.0,
        dist: 9.0,
        ..Default::default()
    };
    let id = text_box(&mut d, 9, "", 100.0, 43.0, float);
    let l = lay(&d);
    let r = box_rect(&l, id);
    let name = l.caret(&Pos::body(0, 0)).unwrap();
    assert!((name.x - 72.0).abs() < 0.5 && name.top < r.bottom(), "the text before the tab starts beside the box: {name:?}, box {r:?}");
    let page = l.caret(&Pos::body(0, 5)).unwrap();
    assert!((page.x - 72.0).abs() < 0.5, "the text after the tab starts at the indent, not beside the box: {page:?}, box {r:?}");
    assert!(page.top >= r.bottom() - 0.5, "the text after the tab starts below the box: {page:?}, box {r:?}");
}

/// A left tab whose stop is inside the right indent is not a tab "past the right indent": beside
/// a floating object it keeps the zero-width path, its text starting where the span does, and is
/// not moved clear of the object (#6577).
#[test]
fn a_left_tab_inside_the_right_indent_beside_a_float_keeps_its_line() {
    use wordcraft_doc::props::{TabAlign, TabLeader, TabStop};
    crate::test_fonts();
    let mut d = Document::from_text("Name\tPage");
    d.format_paragraphs(&Pos::body(0, 0), &Pos::body(0, 0), &|p| {
        p.tabs = Some(vec![TabStop { pos: 400.0, align: TabAlign::Left, leader: TabLeader::None }])
    })
    .unwrap();
    // A box against the right indent, anchored after the text: every row beside it has only the
    // span on its left, which ends before the 400 pt stop (inside the 468 pt text width).
    let float = wordcraft_doc::para::Float {
        wrap: wordcraft_doc::para::Wrap::Square,
        h_rel: wordcraft_doc::para::Anchor::Column,
        v_rel: wordcraft_doc::para::Anchor::Paragraph,
        x: 360.0,
        y: 0.0,
        dist: 9.0,
        ..Default::default()
    };
    let id = text_box(&mut d, 9, "", 100.0, 100.0, float);
    let l = lay(&d);
    let r = box_rect(&l, id);
    let page = l.caret(&Pos::body(0, 5)).unwrap();
    assert!((page.x - 72.0).abs() < 0.5, "the text after the tab starts where the span does, not at the stop: {page:?}, box {r:?}");
    assert!(page.top < r.bottom() - 0.5, "the text after the tab stays beside the box: {page:?}, box {r:?}");
}
