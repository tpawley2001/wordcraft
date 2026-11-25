//! A paragraph holding only the mark of a continuous section break takes no room after content,
//! even when it also holds floating pictures or shapes (anchored, not in line). Measured in
//! Microsoft 365 Word on synthetic documents (Times New Roman 12 pt): text "A" or a one-row
//! table, then the mark paragraph M (line spacing at least 0 pt), then "B" with an exact 14.5 pt
//! line. The distance from A's top to B's top was 26.40 pt with M empty, and the same with a
//! wrap-none picture behind or in front of the text anchored in M; with the same picture in a
//! plain (non-section) paragraph, B was 22.56 pt lower (M keeps its line). The picture's top was
//! at the same place in all picture cases.

use super::*;
use std::sync::Arc;
use wordcraft_doc::para::{Anchor, Float, InlineObject, ShapeKind, Wrap};
use wordcraft_doc::props::{LineSpacing, ParaProps};
use wordcraft_doc::section::{SectionProps, SectionStart};
use wordcraft_doc::{Block, Paragraph, Pos, Table};

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    /// M closes a continuous section and holds nothing else.
    EmptySection,
    /// M closes a continuous section and holds one floating shape with this wrap.
    SectionWithFloat(Wrap),
    /// M is a plain paragraph (no section break) holding one floating shape behind the text.
    PlainWithFloat,
}

fn chr() -> wordcraft_doc::CharProps {
    wordcraft_doc::CharProps { font: Some("Times New Roman".into()), size: Some(12.0), ..Default::default() }
}

fn shape(wrap: Wrap) -> InlineObject {
    InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w: 157.5,
        h: 39.4,
        fill: None,
        stroke: None,
        stroke_width: 1.0,
        float: Float { wrap, h_rel: Anchor::Column, v_rel: Anchor::Paragraph, x: 0.75, y: 12.0, ..Default::default() },
        story: None,
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    }
}

/// (B.top - A.top, the shape's top - A.top) for a document whose first block is a paragraph
/// "A" or (with `table`) a one-row table holding "A".
fn measure(mark: Mark, table: bool) -> (f32, Option<f32>) {
    let mut d = Document::new();
    let first: Arc<Block> = if table {
        let mut t = Table::new(1, 1, 150.0);
        t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(Paragraph::with_text("A", chr()))];
        Arc::new(Block::Table(t))
    } else {
        wordcraft_doc::para_block(Paragraph::with_text("A", chr()))
    };
    let mut m = Paragraph::with_text("", chr());
    m.mark = chr();
    m.props = ParaProps { line_spacing: Some(LineSpacing::AtLeast(0.0)), space_before: Some(0.0), space_after: Some(0.0), ..Default::default() };
    match mark {
        Mark::EmptySection => {}
        Mark::SectionWithFloat(w) => {
            m.text.push(wordcraft_doc::para::OBJ);
            m.objects = vec![shape(w)];
            m.runs = vec![wordcraft_doc::Run { len: m.text.len(), props: chr() }];
        }
        Mark::PlainWithFloat => {
            m.text.push(wordcraft_doc::para::OBJ);
            m.objects = vec![shape(Wrap::BehindText)];
            m.runs = vec![wordcraft_doc::Run { len: m.text.len(), props: chr() }];
        }
    }
    if mark != Mark::PlainWithFloat {
        m.section = Some(Box::new(SectionProps { start: SectionStart::Continuous, ..Default::default() }));
    }
    let mut b = Paragraph::with_text("B", chr());
    b.props = ParaProps { line_spacing: Some(LineSpacing::Exactly(14.5)), space_before: Some(0.0), space_after: Some(0.0), ..Default::default() };
    let c = Paragraph::with_text("C", chr());
    d.body = vec![first, wordcraft_doc::para_block(m), wordcraft_doc::para_block(b), wordcraft_doc::para_block(c)];
    d.last_section.start = SectionStart::Continuous;
    let mut cache = LayoutCache::new();
    let l = layout(&d, &mut cache, &LayoutOptions::default());
    let b_top = l.caret(&Pos::body(2, 0)).expect("caret in B");
    let a_top = if table {
        // The table's first cell paragraph: the top of the table's first line of text.
        l.pages[0]
            .items
            .iter()
            .find_map(|i| match i {
                Placed::Lines { para, l0, y, story: StoryRef::Body, .. } if para.lines.get(*l0).is_some() && *y < b_top.top => Some(*y),
                _ => None,
            })
            .expect("table text line")
    } else {
        l.caret(&Pos::body(0, 0)).expect("caret in A").top
    };
    assert_eq!(b_top.page, 0, "B stays on page 1");
    let shape_top = l.pages[0].items.iter().find_map(|i| if let Placed::Shape { rect, .. } = i { Some(rect.y) } else { None });
    (b_top.top - a_top, shape_top.map(|y| y - a_top))
}

#[test]
fn a_section_mark_holding_only_a_floating_picture_takes_no_room() {
    for table in [false, true] {
        let (empty, _) = measure(Mark::EmptySection, table);
        for wrap in [Wrap::BehindText, Wrap::InFrontOfText] {
            let (with_float, _) = measure(Mark::SectionWithFloat(wrap), table);
            assert!(
                (with_float - empty).abs() < 0.5,
                "table={table} {wrap:?}: B after a section mark with a floating shape ({with_float}) starts where it does after an empty one ({empty}); Word: equal (26.40 pt both)"
            );
        }
    }
}

#[test]
fn a_plain_paragraph_holding_a_floating_picture_keeps_its_line() {
    for table in [false, true] {
        let (empty, _) = measure(Mark::EmptySection, table);
        let (plain, _) = measure(Mark::PlainWithFloat, table);
        assert!(plain - empty > 10.0, "table={table}: a plain paragraph with only a float keeps its line: {plain} vs {empty} (Word: 22.56 pt more)");
    }
}

#[test]
fn the_floating_picture_stays_where_it_was_anchored() {
    for table in [false, true] {
        let (_, plain) = measure(Mark::PlainWithFloat, table);
        for wrap in [Wrap::BehindText, Wrap::InFrontOfText] {
            let (_, sect) = measure(Mark::SectionWithFloat(wrap), table);
            let (plain, sect) = (plain.expect("shape drawn (plain)"), sect.expect("shape drawn on page 1 (section mark)"));
            assert!((plain - sect).abs() < 0.5, "table={table} {wrap:?}: the shape's top is the same in both ({sect} vs {plain}); Word: the same");
        }
    }
}
