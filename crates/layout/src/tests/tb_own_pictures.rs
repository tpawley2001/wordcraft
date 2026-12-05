//! A paragraph's own Top-and-Bottom pictures, one hung above it and two below its first line:
//! the paragraph is placed below the previous paragraph's picture and its pictures are placed
//! once from there, so nothing moves to the next page. Expected values measured in Microsoft
//! 365 Word (its PDF of the same document): Letter page, 72 pt margins, spacing 0.

use super::*;

const A: (f32, f32, f32, f32) = (213.3, 2.0, 261.45, 317.95);
const B1: (f32, f32, f32, f32) = (256.05, 11.5, 204.4, 218.95);
const B2: (f32, f32, f32, f32) = (22.05, 16.95, 203.75, 159.8);
const B3: (f32, f32, f32, f32) = (21.3, -332.0, 143.15, 201.3);

fn tb((x, y, _, _): (f32, f32, f32, f32)) -> wordcraft_doc::para::Float {
    use wordcraft_doc::para::{Anchor, Float, Wrap};
    Float { wrap: Wrap::TopAndBottom, h_rel: Anchor::Column, v_rel: Anchor::Paragraph, x, y, ..Default::default() }
}

/// Lays out: intro / A (page break before, one picture) / B (pictures) / empty / caption / after.
/// Returns the layout and B's pictures' rectangles on the page they land on, by picture.
fn figure(b: &[(f32, f32, f32, f32)]) -> DocLayout {
    crate::test_fonts();
    let mut d =
        Document::from_text("Intro line before the figure.\n\n\n\nFIGCAPTION Figure 1-4 caption line\nAFTERCAPTION next paragraph after the figure");
    // As a docx with no styles or settings part reads: Word's built-in defaults, Word 2007's
    // layout, and every paragraph's spacing before and after 0.
    let sheet = Arc::make_mut(&mut d.styles);
    sheet.default_chr = Default::default();
    sheet.default_para = Default::default();
    sheet.default_para_present = false;
    sheet.builtin_word_defaults = true;
    d.settings.compat_mode = wordcraft_doc::LEGACY_COMPAT_MODE;
    for block in &mut d.body {
        if let Block::Para(para) = Arc::make_mut(block) {
            para.props.space_before = Some(0.0);
            para.props.space_after = Some(0.0);
        }
    }
    d.para_mut(StoryRef::Body, &Path::top(1)).unwrap().props.page_break_before = Some(true);
    d.insert_object(&Pos::body(1, 0), rect_shape(A.2, A.3, tb(A)), &Default::default()).unwrap();
    for &p in b.iter().rev() {
        d.insert_object(&Pos::body(2, 0), rect_shape(p.2, p.3, tb(p)), &Default::default()).unwrap();
    }
    lay(&d)
}

/// The picture of size (w, h) drawn on page `pi`, if any.
fn pic(l: &DocLayout, pi: usize, p: (f32, f32, f32, f32)) -> Option<Rect> {
    shapes(&l.pages.get(pi)?.items).into_iter().find(|r| (r.w - p.2).abs() < 0.05 && (r.h - p.3).abs() < 0.05)
}

fn caption_top(l: &DocLayout, pi: usize) -> Option<f32> {
    l.pages.get(pi)?.items.iter().find_map(|i| match i {
        Placed::Lines { y, path, story: StoryRef::Body, .. } if path.0 == [4u32] => Some(*y),
        _ => None,
    })
}

fn at(l: &DocLayout, p: (f32, f32, f32, f32), x: f32, y: f32) {
    let r = pic(l, 1, p).unwrap_or_else(|| panic!("picture {p:?} is on page 2; pages: {}", l.pages.len()));
    assert!((r.x - x).abs() < 1.0 && (r.y - y).abs() < 1.0, "picture {p:?} at ({}, {}), Word ({x}, {y})", r.x, r.y);
}

#[test]
fn own_pictures_above_and_below_keep_the_paragraph_on_its_page() {
    let l = figure(&[B1, B2, B3]);
    assert_eq!(l.pages.len(), 2, "Word keeps the whole figure on page 2");
    at(&l, A, 285.3, 74.0);
    at(&l, B1, 328.05, 420.0);
    at(&l, B2, 94.05, 425.45);
    at(&l, B3, 93.3, 76.5);
    let c = caption_top(&l, 1).expect("caption on page 2");
    assert!((c - 673.45).abs() < 4.0, "caption top {c}, Word 673.45");
}

#[test]
fn two_pictures_below_the_first_line() {
    let l = figure(&[B1, B2]);
    assert_eq!(l.pages.len(), 2);
    at(&l, A, 285.3, 74.0);
    at(&l, B1, 328.05, 420.0);
    at(&l, B2, 94.05, 425.45);
    let c = caption_top(&l, 1).expect("caption on page 2");
    assert!((c - 673.45).abs() < 4.0, "caption top {c}, Word 673.45");
}

#[test]
fn one_picture_below_the_first_line() {
    let l = figure(&[B1]);
    assert_eq!(l.pages.len(), 2);
    at(&l, B1, 328.05, 420.0);
    let c = caption_top(&l, 1).expect("caption on page 2");
    assert!((c - 673.45).abs() < 4.0, "caption top {c}, Word 673.45");
}

/// Font metrics, not a layout rule: Word's line here is about 17.2 pt (from the caption's place in
/// every variant), taller than the 16.95 pt above the picture, so it goes below it. The test
/// fonts' line is 16.97 pt, which fits there within the twip a line may reach past the top of a
/// Top-and-Bottom object (`TWIP_ROUNDING`, Word-measured), so the caption is a line higher.
#[test]
#[ignore = "the test fonts' line is 0.25 pt shorter than Word's and fits above the picture"]
fn an_empty_paragraph_goes_below_its_own_picture_even_with_room_above_it() {
    let l = figure(&[B2]);
    assert_eq!(l.pages.len(), 2);
    at(&l, B2, 94.05, 425.45);
    let c = caption_top(&l, 1).expect("caption on page 2");
    assert!((c - 619.67).abs() < 4.0, "caption top {c}, Word 619.67");
}
