//! Before Word 2013 layout (`compatibilityMode` below 15) Word places an object positioned down
//! from its paragraph at the paragraph's top rounded to the nearest twip, while the text keeps its
//! exact positions. Rounded down, a top-and-bottom object reaches a hair into the line before
//! its paragraph, and Word moves that line below the object, the paragraph after it (Microsoft 365
//! Word's PDFs, mode 11: an empty 9.5 pt paragraph before a picture at +0 moves under it, a 9 or
//! 10 pt one stays; mode 15 keeps it above).

use super::lay;
use crate::{DocLayout, Placed, Rect, StoryRef};
use wordcraft_doc::para::{Anchor, Float, InlineObject, ShapeKind, Wrap};
use wordcraft_doc::{CharProps, Document, Paragraph, para_block};

const BOX_W: f32 = 320.0;
const BOX_H: f32 = 252.0;
const TEXT: f32 = 13.5;
/// Far enough below the anchor's top for its first 13.5 pt line to fit above the box.
const OFFSET: f32 = 40.0;

fn chr(size: f32) -> CharProps {
    CharProps { font: Some(super::WRAP_TEST_FONT.into()), size: Some(size), ..Default::default() }
}

fn tight(mut p: Paragraph, size: f32) -> Paragraph {
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.widow_control = Some(false);
    p.mark = chr(size);
    p
}

fn shape(y: f32, h: f32) -> InlineObject {
    let float = Float { wrap: Wrap::TopAndBottom, h_rel: Anchor::Column, v_rel: Anchor::Paragraph, x: 0.0, y, ..Default::default() };
    InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w: BOX_W,
        h,
        fill: None,
        stroke: None,
        stroke_width: 0.0,
        float,
        story: None,
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    }
}

/// How the paragraph before the anchor looks.
#[derive(Clone, Copy)]
enum Before {
    /// An empty paragraph whose mark is this size.
    Empty(f32),
    /// A line of text this size.
    Text(f32),
}

/// Lines "One" and "Two" at 13.5 pt, the paragraph `before` (block 2), then the anchor paragraph
/// (block 3, 13.5 pt text) holding a top-and-bottom box `h` tall at `offset` below its top when
/// `boxed`, then "After" (block 4).
fn doc(mode: u32, before: Before, (boxed, offset, h): (bool, f32, f32)) -> Document {
    let line = |t: &str| tight(Paragraph::with_text(t, chr(TEXT)), TEXT);
    let prev = match before {
        Before::Empty(s) => tight(Paragraph::new(), s),
        Before::Text(s) => tight(Paragraph::with_text("Xyz", chr(s)), s),
    };
    let mut anchor = line("Luke anchors the box");
    if boxed {
        anchor.insert_object(0, shape(offset, h), &chr(TEXT)).expect("insert the box");
    }
    let mut d = Document::new();
    d.settings.compat_mode = mode;
    d.body = [line("One"), line("Two"), prev, anchor, line("After")].into_iter().map(para_block).collect();
    d
}

/// The page and top of body block `block`'s first line.
fn line_at(l: &DocLayout, block: u32) -> (usize, f32) {
    l.pages
        .iter()
        .enumerate()
        .find_map(|(pi, pg)| {
            pg.items.iter().find_map(|it| match it {
                Placed::Lines { story: StoryRef::Body, path, y, l0: 0, .. } if path.0 == [block] => Some((pi, *y)),
                _ => None,
            })
        })
        .unwrap_or_else(|| panic!("body block {block} is laid out"))
}

fn the_box(l: &DocLayout) -> (usize, Rect) {
    l.pages
        .iter()
        .enumerate()
        .find_map(|(pi, pg)| pg.items.iter().find_map(|it| if let Placed::Shape { rect, .. } = it { Some((pi, *rect)) } else { None }))
        .expect("the box is drawn")
}

/// The exact top of the anchor paragraph (block 3) with no box, and where the empty paragraph's
/// line (block 2) ends.
fn exact_top(before: Before) -> f32 {
    line_at(&lay(&doc(11, before, (false, 0.0, BOX_H))), 3).1
}

/// How far the anchor paragraph's top is above the next twip: rounding to twips moves it by
/// `-frac` (down to the twip above, `frac < 0.5` twips) or up to the one below.
fn twip_frac(top: f32) -> f32 {
    let t = top * 20.0;
    t - t.floor()
}

/// The first `Before` of `make` (mark sizes 9 to 16 pt in half points) whose anchor top's twip
/// fraction is `pick`ed.
fn find(make: fn(f32) -> Before, pick: impl Fn(f32) -> bool) -> (Before, f32) {
    (18..=32).map(|half| make(half as f32 / 2.0)).map(|b| (b, exact_top(b))).find(|(_, top)| pick(twip_frac(*top))).expect("a size rounds that way")
}

/// Rounded down by more than a thousandth of a point (and well inside the twip, so f32 noise
/// can't flip it).
fn rounds_down(f: f32) -> bool {
    (0.04..0.45).contains(&f)
}

fn rounds_up(f: f32) -> bool {
    (0.55..0.96).contains(&f)
}

/// The box starts at the paragraph's top rounded down to a twip, so the line before moves
/// below it, and the anchor's text and the rest follow it.
fn assert_moved_under(before: Before, top: f32) {
    assert!(rounds_down(twip_frac(top)), "premise: the anchor top {top} rounds down");
    let l = lay(&doc(11, before, (true, 0.0, BOX_H)));
    let (bp, r) = the_box(&l);
    let rounded = (top * 20.0).round() / 20.0;
    assert!(r.y < top && (r.y - rounded).abs() < 0.002, "box top {} at the rounded top {rounded} (exact {top})", r.y);
    let (pp, prev) = line_at(&l, 2);
    assert_eq!(pp, bp);
    assert!(prev >= r.bottom() - 0.001, "the line before ({prev}) moves below the box ({})", r.bottom());
    let (ap, anchor) = line_at(&l, 3);
    assert!(ap == bp && anchor > prev, "the anchor's text ({anchor}) follows the moved line ({prev})");
}

#[test]
fn an_empty_line_a_rounded_down_box_reaches_into_moves_below_it() {
    let (before, top) = find(Before::Empty, rounds_down);
    assert_moved_under(before, top);
}

#[test]
fn a_text_line_a_rounded_down_box_reaches_into_moves_below_it() {
    let (before, top) = find(Before::Text, rounds_down);
    assert_moved_under(before, top);
}

#[test]
fn a_box_rounded_up_leaves_the_line_before_in_place() {
    let (before, top) = find(Before::Empty, rounds_up);
    let l = lay(&doc(11, before, (true, 0.0, BOX_H)));
    let (_, r) = the_box(&l);
    assert!(r.y > top, "box top {} below the exact top {top}", r.y);
    let (_, prev) = line_at(&l, 2);
    let (_, anchor) = line_at(&l, 3);
    assert!(prev < r.y, "the line before ({prev}) stays above the box ({})", r.y);
    assert!((anchor - r.bottom()).abs() < 0.01, "the anchor's text ({anchor}) starts right under the box ({})", r.bottom());
}

#[test]
fn word_2013_layout_keeps_the_exact_top() {
    let (before, top) = find(Before::Empty, rounds_down);
    let l = lay(&doc(15, before, (true, 0.0, BOX_H)));
    let (_, r) = the_box(&l);
    let (_, prev) = line_at(&l, 2);
    assert!((r.y - top).abs() < 0.001, "box top {} at the exact top {top}", r.y);
    assert!(prev < r.y, "the line before ({prev}) stays above the box");
}

#[test]
fn a_box_offset_below_its_paragraph_leaves_the_line_before_alone() {
    let (before, top) = find(Before::Empty, rounds_down);
    let l = lay(&doc(11, before, (true, OFFSET, BOX_H)));
    let (_, r) = the_box(&l);
    let rounded = (top * 20.0).round() / 20.0;
    assert!((r.y - (rounded + OFFSET)).abs() < 0.002, "box top {} {OFFSET} pt under the rounded top {rounded}", r.y);
    let (_, prev) = line_at(&l, 2);
    let (_, anchor) = line_at(&l, 3);
    assert!(prev < top && (anchor - top).abs() < 0.01, "the lines stay: before at {prev}, anchor at {anchor} (top {top})");
    assert!(anchor < r.y, "the anchor's line ({anchor}) is above the box ({})", r.y);
}

#[test]
fn a_moved_line_that_no_longer_fits_goes_on_to_the_next_page() {
    let (before, top) = find(Before::Empty, rounds_down);
    let one = lay(&doc(11, before, (false, 0.0, BOX_H)));
    let page_bottom = one.pages.first().map_or(0.0, |p| p.h) - 72.0;
    // The box ends a little above the bottom margin: no room for the line below it there.
    let h = page_bottom - top - 2.0;
    let l = lay(&doc(11, before, (true, 0.0, h)));
    // Every paragraph is laid out (`line_at` panics on a lost one), the box drawn.
    let pages: Vec<usize> = (0..5).map(|block| line_at(&l, block).0).collect();
    the_box(&l);
    assert!(pages.windows(2).all(|w| w[0] <= w[1]), "the paragraphs keep their order: {pages:?}");
    assert!(pages.last().is_some_and(|p| *p >= 1), "the text after the box goes on to the next page: {pages:?}");
}
