//! A framed paragraph (`w:framePr`) in a table cell whose frame is placed against the page or the
//! margin stays in its cell, as in Word (from storytold/wordcraft#6523), and a floating picture
//! anchored in it is drawn at its own place, in a floating table too (business-card and label
//! templates: a floating table whose cell paragraphs carry `framePr vAnchor="margin"
//! yAlign="inline"` and a page-anchored photo behind the text).

use super::*;
use wordcraft_doc::Paragraph;
use wordcraft_doc::para::{Anchor, Float, FloatAlign, Wrap};
use wordcraft_doc::props::{TableFloat, TextFrame};

/// A 72 x 72 pt picture behind the text, anchored to the page at (72, 360), placed on the page
/// rather than in the cell (`layoutInCell="0"`, as the templates have it).
fn page_picture() -> InlineObject {
    InlineObject::Image {
        media: "photo".into(),
        w: 72.0,
        h: 72.0,
        alt: "photo".into(),
        float: Float {
            wrap: Wrap::BehindText,
            h_rel: Anchor::Page,
            v_rel: Anchor::Page,
            x: 72.0,
            y: 360.0,
            outside_cell: true,
            ..Default::default()
        },
        crop: [0.0; 4],
        fx: Default::default(),
        ole: None,
    }
}

fn margin_frame() -> TextFrame {
    TextFrame { y_align: Some("inline".into()), h_anchor: "page".into(), v_anchor: "margin".into(), wrap: "auto".into(), ..Default::default() }
}

fn text_frame() -> TextFrame {
    TextFrame { x_align: Some("right".into()), h_anchor: "text".into(), v_anchor: "text".into(), wrap: "around".into(), ..Default::default() }
}

/// "Before", a 1x1 table (floating at the page's top centre when `floating`) whose cell holds
/// a paragraph with `frame`, the picture and "Frame text", then "Cell text"; then "After".
fn card(frame: Option<TextFrame>, floating: bool) -> Document {
    crate::test_fonts();
    let mut d = Document::from_text("Before\nAfter");
    d.last_section.page_w = 612.0;
    d.last_section.page_h = 792.0;
    let mut t = Table::new(1, 1, 252.0);
    t.rows[0].props.height = Some(144.0);
    if floating {
        t.props.float = Some(TableFloat {
            h_rel: Anchor::Page,
            v_rel: Anchor::Page,
            y: 36.05,
            h_align: Some(FloatAlign::Center),
            dist: [9.35, 0.0, 9.35, 0.0],
            overlap: true,
            ..Default::default()
        });
    }
    let mut framed = Paragraph::with_text("Frame text", Default::default());
    framed.props.frame = frame;
    framed.insert_object(0, page_picture(), &Default::default()).unwrap();
    let text = Paragraph::with_text("Cell text", Default::default());
    t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(framed), wordcraft_doc::para_block(text)];
    d.insert_block(StoryRef::Body, &Path::top(1), Block::Table(t)).unwrap();
    d
}

fn images(l: &DocLayout) -> Vec<Rect> {
    l.pages.iter().flat_map(|p| p.items.iter()).filter_map(|p| if let Placed::Image { rect, .. } = p { Some(*rect) } else { None }).collect()
}

fn cell(l: &DocLayout) -> Rect {
    l.pages[0].items.iter().find_map(|p| if let Placed::Cell { rect, .. } = p { Some(*rect) } else { None }).expect("a cell")
}

fn caret(l: &DocLayout, i: u32) -> crate::hit::Caret {
    l.caret(&Pos { story: StoryRef::Body, path: Path(vec![1, 0, 0, i]), off: 0 }).unwrap()
}

/// The picture anchored in the framed cell paragraph is drawn once, where it is drawn when the
/// paragraph has no frame (the control), whatever the frame and whether the table floats. A
/// floating table dropped it; in a plain table the margin frame dropped it too.
#[test]
fn a_picture_anchored_in_a_framed_cell_paragraph_is_drawn() {
    for floating in [false, true] {
        let control = images(&lay(&card(None, floating)));
        assert_eq!(control.len(), 1, "no frame, floating {floating}: one picture, got {control:?}");
        for (name, frame) in [("margin", margin_frame()), ("text", text_frame())] {
            let found = images(&lay(&card(Some(frame), floating)));
            assert_eq!(found.len(), 1, "{name} frame, floating {floating}: one picture, got {found:?}");
            let (r, c) = (found[0], control[0]);
            assert!((r.x - c.x).abs() < 0.5 && (r.y - c.y).abs() < 0.5, "{name} frame, floating {floating}: at {c:?} as with no frame, got {r:?}");
        }
    }
}

/// A margin-anchored framed paragraph in a cell (the card templates' `yAlign="inline"` frame)
/// flows in its cell and takes its line: its text is inside the cell, above "Cell text".
#[test]
fn a_margin_framed_cell_paragraph_stays_in_the_cell() {
    for floating in [false, true] {
        let l = lay(&card(Some(margin_frame()), floating));
        let c = cell(&l);
        let (framed, text) = (caret(&l, 0), caret(&l, 1));
        assert!(framed.x >= c.x - 0.5 && framed.x < c.x + 20.0, "floating {floating}: the framed text starts in the cell: {framed:?} vs {c:?}");
        assert!(framed.top >= c.y - 0.5 && framed.top < c.y + 20.0, "floating {floating}: on the cell's first line: {framed:?} vs {c:?}");
        assert!(text.top > framed.top + 5.0, "floating {floating}: the framed paragraph takes its line: {} vs {}", framed.top, text.top);
        assert_eq!(l.pages.len(), 1, "floating {floating}: one page");
    }
}
