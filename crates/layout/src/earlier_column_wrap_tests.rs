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
    PAGE_WRAPS.with(|w| w.borrow_mut().clear());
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

/// Two columns: `before` one-line paragraphs, a floating table placed with its text (`tblpY` 0)
/// and `h_rel` 0 across of 20 one-line rows, taller than what is left of column 1, then 80 more
/// lines.
fn floating_table_doc(before: usize, h_rel: Anchor) -> Document {
    use wordcraft_doc::props::TableFloat;
    let mut d = Document::from_text(&("Before the table.\n".repeat(before) + &"After the table.\n".repeat(80)));
    d.last_section.columns.count = 2;
    let mut t = wordcraft_doc::Table::new(20, 2, 180.0);
    for c in t.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
        c.blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Cell", Default::default()))];
    }
    t.props.float = Some(TableFloat { h_rel, v_rel: Anchor::Paragraph, dist: [9.0, 0.0, 9.0, 0.0], overlap: true, ..Default::default() });
    d.insert_block(StoryRef::Body, &Path::top(before), wordcraft_doc::Block::Table(t)).unwrap();
    d
}

/// The page each top-level body block starts on.
fn block_pages(l: &DocLayout) -> Vec<(u32, usize)> {
    let mut out: Vec<(u32, usize)> = Vec::new();
    for (pi, p) in l.pages.iter().enumerate() {
        for it in &p.items {
            let path = match it {
                Placed::Lines { story: StoryRef::Body, path, .. } | Placed::Cell { table: path, story: StoryRef::Body, .. } => path,
                _ => continue,
            };
            if let Some(&b) = path.0.first()
                && !out.iter().any(|(o, _)| *o == b)
            {
                out.push((b, pi));
            }
        }
    }
    out
}

/// A floating table that does not fit in what is left of column 1 is not in a later column than
/// the text it could wrap: no wrap area is left on a page without its table, and the layout is
/// the one without the replay.
#[test]
fn a_floating_table_moving_on_leaves_no_wrap_area_behind() {
    // Column 1 holds about 26 of these lines: the table starts with column 1 about 70% full, and
    // measured from the margin it stays over column 1 when it moves on to column 2.
    for (before, h_rel) in [(18, Anchor::Margin), (14, Anchor::Margin), (18, Anchor::Column)] {
        let case = format!("{before} lines before, {h_rel:?}");
        let d = floating_table_doc(before, h_rel);
        NO_WRAP_REPLAY.with(|c| c.set(true));
        let plain = lay(&d);
        NO_WRAP_REPLAY.with(|c| c.set(false));
        PAGE_WRAPS.with(|w| w.borrow_mut().clear());
        let l = lay(&d);
        assert_no_orphan_wraps(&l, &case);
        assert_eq!(l.pages.len(), plain.pages.len(), "{case}: page count");
        assert_eq!(block_pages(&l), block_pages(&plain), "{case}: the page each block starts on");
    }
}

/// Every wrap area each page of `l` ended with (as recorded in [`PAGE_WRAPS`]) belongs to an
/// object or floating table placed on that page.
fn assert_no_orphan_wraps(l: &DocLayout, case: &str) {
    let wraps = PAGE_WRAPS.with(|w| w.borrow().clone());
    for (pi, p) in l.pages.iter().enumerate() {
        let objects = page_objects(p);
        for area in wraps.get(&pi).into_iter().flatten() {
            assert!(objects.iter().any(|o| o.intersects(area)), "{case}: page {pi}: wrap area {area:?} has no object on its page");
        }
    }
}

/// A tall shape anchored at the top of column 2 but placed over column 1, with text above and
/// below only: column 1's text goes under it and its column break moves the anchor on to the
/// next page. The replay ends, and the first page keeps no wrap area for the shape that left it.
#[test]
fn a_replay_pushing_the_anchor_on_leaves_no_wrap_area_behind() {
    let mut o = shape(Wrap::TopAndBottom, Anchor::Margin, 0.0);
    if let InlineObject::Shape { h, .. } = &mut o {
        *h = 560.0;
    }
    let (plain, l, replays) = with_and_without(&doc(2), 8, o);
    assert!(replays > 0, "the page is laid out again");
    assert_no_orphan_wraps(&l, "anchor pushed on");
    assert!(l.find_object(0, |o| o.text_box.is_none()).is_some(), "the shape is placed");
    assert_eq!(block_pages(&l), block_pages(&plain), "the page keeps the layout without the zone");
}

/// The frames of the floating tables and objects on `p`.
fn page_objects(p: &Page) -> Vec<Rect> {
    p.items
        .iter()
        .filter_map(|it| match it {
            Placed::Cell { rect, table, .. } if p.float_tables.iter().any(|t| table.0.first() == t.0.first()) => Some(*rect),
            Placed::Object { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect()
}

/// A square-wrapped text box placed from the page at the top-left of the text area, one column
/// wide and `h` tall.
fn page_box(d: &mut Document, h: f32) -> InlineObject {
    let id = d.add_part(
        wordcraft_doc::PartKind::TextBox,
        vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Box\ttext", Default::default()))],
    );
    InlineObject::Shape {
        kind: ShapeKind::TextBox,
        w: 216.0,
        h,
        fill: None,
        stroke: None,
        stroke_width: 0.75,
        float: Float { wrap: Wrap::Square, h_rel: Anchor::Page, v_rel: Anchor::Page, x: 72.0, y: 72.0, dist: 9.0, ..Default::default() },
        story: Some(id),
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    }
}

/// Two columns: one-line paragraphs, one carrying a tall page-placed text box (laid out again
/// from its page's start by the pass for floats above their paragraph, #2048, which moves the
/// text after it on), a paragraph running on from one column to the next, a heading and a few
/// paragraphs, then the anchor paragraph (returned) of a second page-placed text box over
/// column 1, at the top of column 2 in the first pass, then 60 more lines.
fn two_page_boxes() -> (Document, usize) {
    let (f1, f2, n) = (44, 10, 8);
    let text = "Filler line.\n".repeat(f1)
        + "The first anchor.\n"
        + &"Middle line.\n".repeat(f2)
        + &("Words of a long paragraph that runs on. ".repeat(20) + "\n")
        + "Heading\n"
        + &"A paragraph after the heading.\n".repeat(n)
        + "The anchor paragraph.\n"
        + &"Closing line.\n".repeat(60);
    let mut d = Document::from_text(&text);
    d.last_section.columns.count = 2;
    let first = page_box(&mut d, 480.0);
    d.insert_object(&Pos { story: StoryRef::Body, path: Path::top(f1), off: 0 }, first, &Default::default()).unwrap();
    let anchor = f1 + 1 + f2 + 2 + n;
    let second = page_box(&mut d, 300.0);
    d.insert_object(&Pos { story: StoryRef::Body, path: Path::top(anchor), off: 0 }, second, &Default::default()).unwrap();
    (d, anchor)
}

/// A page-placed text box over column 1 anchored in column 2 that the replay wrapped column 1
/// around is not also handed to the pass for floats above their paragraph with the page of a
/// pass the text then moves on from: that would force a page break before its paragraph
/// (column 2 left empty, an extra page). The layout is the one without the replay.
#[test]
fn a_replayed_page_box_forces_no_page_break_in_the_next_pass() {
    let (d, anchor) = two_page_boxes();
    NO_WRAP_REPLAY.with(|c| c.set(true));
    let plain = lay(&d);
    NO_WRAP_REPLAY.with(|c| c.set(false));
    let l = lay(&d);
    assert_eq!(l.pages.len(), plain.pages.len(), "page count");
    assert_eq!(block_pages(&l), block_pages(&plain), "the page each block starts on");
    let on = |l: &DocLayout| {
        l.pages.iter().position(|p| {
            p.items.iter().any(|it| matches!(it, Placed::Object { story: StoryRef::Body, path, .. } if path.0.first() == Some(&(anchor as u32))))
        })
    };
    let page = on(&l).expect("the box is placed");
    assert_eq!(Some(page), on(&plain), "the box is on the same page");
    let mid = l.pages.get(page).map_or(0.0, |p| p.w / 2.0);
    assert!(lines_before(&l, u32::MAX).iter().any(|(_, pi, left, ..)| *pi == page && *left > mid), "the box's page has text in column 2");
}
