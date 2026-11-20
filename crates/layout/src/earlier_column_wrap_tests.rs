//! #1158: a floating object anchored in a later column but placed over an earlier one: the page
//! is laid out again only when its wrap area lands on lines already placed; otherwise nothing
//! changes.

use super::*;
use wordcraft_doc::Pos;
use wordcraft_doc::para::{Anchor, Float, InlineObject, ShapeKind, Wrap};

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

/// Eight lines in column 1, a column break, then column 2 (or one column with `cols` 1).
fn doc(cols: u32) -> Document {
    let mut d = Document::from_text(&("Column one line.\n".repeat(8) + "Column two starts here.\n" + &"More column two.\n".repeat(8)));
    d.last_section.columns.count = cols;
    if let Ok(p) = d.para_mut(StoryRef::Body, &Path::top(7)) {
        let end = p.text.len();
        p.insert_text(end, &wordcraft_doc::para::COLUMN_BREAK.to_string(), &Default::default()).unwrap();
    }
    d
}

fn shape(wrap: Wrap, h_rel: Anchor, x: f32) -> InlineObject {
    InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w: 100.0,
        h: 80.0,
        fill: None,
        stroke: None,
        stroke_width: 1.0,
        float: Float { wrap, h_rel, v_rel: Anchor::Paragraph, x, y: 0.0, dist: 9.0, ..Default::default() },
        story: None,
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    }
}

/// Where the body lines of blocks before `before` are: (block, page, left, right, top) of each.
fn lines_before(l: &DocLayout, before: u32) -> Vec<(u32, usize, f32, f32, f32)> {
    let mut out = Vec::new();
    for (pi, p) in l.pages.iter().enumerate() {
        for it in &p.items {
            if let Placed::Lines { story: StoryRef::Body, path, para, x, y, l0, l1, .. } = it
                && let Some(&b) = path.0.first()
                && b < before
                && let Some(head) = para.lines.get(*l0)
            {
                for ln in para.lines.get(*l0..*l1).unwrap_or_default() {
                    out.push((b, pi, x + ln.left, x + ln.right, y + ln.top - head.top));
                }
            }
        }
    }
    out
}

/// Lays `d` out with `o` inserted at the start of `block`, counting the page replays; returns
/// the layout without it, the one with it and the replays.
fn with_and_without(d: &Document, block: usize, o: InlineObject) -> (DocLayout, DocLayout, usize) {
    let plain = lay(d);
    let mut d = d.clone();
    d.insert_object(&Pos { story: StoryRef::Body, path: Path::top(block), off: 0 }, o, &Default::default()).unwrap();
    WRAP_REPLAYS.with(|c| c.set(0));
    let l = lay(&d);
    (plain, l, WRAP_REPLAYS.with(|c| c.get()))
}

#[test]
fn a_shape_over_the_earlier_column_replays_the_page() {
    let (plain, l, replays) = with_and_without(&doc(2), 8, shape(Wrap::Square, Anchor::Margin, 0.0));
    assert!(replays > 0, "the page is laid out again");
    assert_ne!(lines_before(&plain, 8), lines_before(&l, 8), "column 1 wraps around the shape");
}

#[test]
fn a_shape_anchored_in_its_own_column_does_not_replay() {
    let (_, l, replays) = with_and_without(&doc(2), 2, shape(Wrap::Square, Anchor::Margin, 0.0));
    assert_eq!(replays, 0, "no replay for an anchor in the column it covers");
    // The lines above the anchor stay above the shape.
    let r = l.find_object(0, |o| o.text_box.is_none()).expect("shape").rect;
    assert!(lines_before(&l, 2).iter().all(|(.., top)| *top < r.y), "lines before the anchor are above the shape");
}

#[test]
fn a_shape_staying_in_its_column_leaves_the_earlier_column_alone() {
    let (plain, l, replays) = with_and_without(&doc(2), 8, shape(Wrap::Square, Anchor::Column, 0.0));
    assert_eq!(replays, 0, "no replay");
    assert_eq!(lines_before(&plain, 8), lines_before(&l, 8), "column 1 unchanged");
}

#[test]
fn inline_in_front_and_behind_objects_do_not_replay() {
    for wrap in [Wrap::Inline, Wrap::InFrontOfText, Wrap::BehindText] {
        let (plain, l, replays) = with_and_without(&doc(2), 8, shape(wrap, Anchor::Margin, 0.0));
        assert_eq!(replays, 0, "{wrap:?}: no replay");
        assert_eq!(lines_before(&plain, 8), lines_before(&l, 8), "{wrap:?}: column 1 unchanged");
    }
}

#[test]
fn a_single_column_section_does_not_replay() {
    let (plain, l, replays) = with_and_without(&doc(1), 8, shape(Wrap::Square, Anchor::Margin, 0.0));
    assert_eq!(replays, 0, "no replay in one column");
    assert_eq!(lines_before(&plain, 8), lines_before(&l, 8), "the text before the anchor is unchanged");
}
