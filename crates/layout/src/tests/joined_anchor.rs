//! A paragraph going on from the line of one whose mark is hidden (#3986): drawings anchored to it
//! and a framed paragraph after it (from storytold/wordcraft#6913).

use super::lay;
use crate::{Arc, DocLayout, Placed, StoryRef};
use wordcraft_doc::para::{Anchor, Float, Wrap};
use wordcraft_doc::props::{NumRef, TextFrame};
use wordcraft_doc::{Block, Document, Path, Pos, Table};

/// A table around the document's paragraphs (the cell paths are `[0, 0, 0, i]`).
fn in_cell(d: &mut Document) {
    let mut table = Table::new(1, 1, 400.0);
    table.rows[0].cells[0].blocks = std::mem::take(&mut d.body);
    d.body = vec![Arc::new(Block::Table(table))];
}

/// The top of the lines of the body block or cell paragraph at `path`.
fn top_of(l: &DocLayout, path: &Path) -> f32 {
    l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, path: p, y, .. } if p == path => Some(*y),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no lines at {path:?}"))
}

#[test]
fn a_joined_paragraphs_drawings_are_relative_to_the_shared_line() {
    // A drawing anchored to the paragraph, at its top: the paragraph's top is the shared line's,
    // not the end of the paragraph before.
    let mut d = Document::from_text("Alpha\nOmega\nAfter");
    d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().mark.hidden = Some(true);
    let float =
        Float { wrap: Wrap::InFrontOfText, h_rel: Anchor::Column, v_rel: Anchor::Paragraph, x: 200.0, y: 0.0, dist: 0.0, ..Default::default() };
    super::text_box_at(&mut d, &Pos::body(1, 0), "Box", 100.0, 40.0, float);
    in_cell(&mut d);
    let l = lay(&d);
    let alpha = top_of(&l, &Path(vec![0, 0, 0, 0]));
    let boxed = l.pages[0].items.iter().find_map(|it| match it {
        Placed::Lines { story: StoryRef::Part(_), y, .. } => Some(*y),
        _ => None,
    });
    let boxed = boxed.expect("the box's text is laid out");
    assert!(boxed < alpha + 12.0, "the box's text at {boxed} is below the shared line at {alpha}");
}

#[test]
fn a_text_frame_after_a_hidden_mark_is_not_joined() {
    // A framed paragraph is placed apart, so it shares no line with the one before: its number is
    // drawn (it is counted either way). The frame is its own, or given by the table's style.
    let frame =
        TextFrame { x_align: Some("right".into()), h_anchor: "text".into(), v_anchor: "text".into(), wrap: "around".into(), ..Default::default() };
    for from_style in [false, true] {
        let mut d = Document::from_text("Alpha\n7");
        let id = Arc::make_mut(&mut d.numbering).add_list(wordcraft_doc::ListKind::Numbered);
        d.format_paragraphs(&Pos::body(0, 0), &Pos::body(1, 1), &|p| p.numbering = Some(NumRef { num: id, level: 0 })).unwrap();
        d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().mark.hidden = Some(true);
        // From the table's style, the frame is given to "Alpha" too: zero dimensions cancel it there.
        let (at, own) = if from_style { (0, TextFrame { w: Some(0.0), h: Some(0.0), ..frame.clone() }) } else { (1, frame.clone()) };
        d.para_mut(StoryRef::Body, &Path::top(at)).unwrap().props.frame = Some(own);
        in_cell(&mut d);
        if from_style {
            Arc::make_mut(&mut d.styles).get_mut("TableGrid").expect("Table Grid").para.frame = Some(frame.clone());
            if let Some(Block::Table(t)) = d.body.first_mut().map(Arc::make_mut) {
                t.props.style = Some("TableGrid".into());
            }
        }
        let l = lay(&d);
        let label = l.pages[0].items.iter().find_map(|it| match it {
            Placed::Lines { path, para, .. } if path.0 == [0, 0, 0, 1] => Some(para.label.is_some()),
            _ => None,
        });
        assert_eq!(label, Some(true), "the framed paragraph keeps its number (frame from the table style: {from_style})");
    }
}

/// In a table cell a frame placed on the page or the margin keeps its text in the cell, so the
/// paragraph is not placed apart: a hidden mark before it joins it like any paragraph
/// (from storytold/wordcraft f6f7e9414e, #8450).
#[test]
fn a_margin_anchored_frame_in_a_cell_joins_after_a_hidden_mark() {
    let mut d = Document::from_text("Alpha\nOmega");
    d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().mark.hidden = Some(true);
    d.para_mut(StoryRef::Body, &Path::top(1)).unwrap().props.frame =
        Some(TextFrame { h_anchor: "page".into(), v_anchor: "margin".into(), ..Default::default() });
    in_cell(&mut d);

    let l = lay(&d);
    let alpha = top_of(&l, &Path(vec![0, 0, 0, 0]));
    let omega = top_of(&l, &Path(vec![0, 0, 0, 1]));
    assert!((omega - alpha).abs() < 1.0, "framed paragraph should share hidden-mark line: {alpha} vs {omega}");
}

/// The same for a frame placed relative to the page vertically.
#[test]
fn a_page_anchored_frame_in_a_cell_joins_after_a_hidden_mark() {
    let mut d = Document::from_text("Alpha\nOmega");
    d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().mark.hidden = Some(true);
    d.para_mut(StoryRef::Body, &Path::top(1)).unwrap().props.frame =
        Some(TextFrame { h_anchor: "page".into(), v_anchor: "page".into(), y: 300.0, ..Default::default() });
    in_cell(&mut d);

    let l = lay(&d);
    let alpha = top_of(&l, &Path(vec![0, 0, 0, 0]));
    let omega = top_of(&l, &Path(vec![0, 0, 0, 1]));
    assert!((omega - alpha).abs() < 1.0, "framed paragraph should share hidden-mark line: {alpha} vs {omega}");
}
