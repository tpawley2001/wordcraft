//! Different odd and even pages (`w:evenAndOddHeaders`) without mirror margins: Word puts the
//! gutter on the right of even pages, so their header, text and footer start at the left margin,
//! while odd pages start at the left margin plus the gutter. Measured in Microsoft 365 Word on
//! Letter with left 72, right 72 and a 36 pt gutter: text at 108 on pages 1 and 3 and at 72 on
//! page 2, in compatibility modes 11 and 15 alike; without Different odd and even pages, 108 on
//! every page.
use crate::*;

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

/// The left edge of each page's first body line, page coordinates.
fn body_left(l: &DocLayout) -> Vec<f32> {
    l.pages
        .iter()
        .map(|p| p.items.iter().find_map(|it| if let Placed::Lines { story: StoryRef::Body, x, .. } = it { Some(*x) } else { None }).unwrap())
        .collect()
}

/// Three or more Letter pages, left and right margins 72, a 36 pt gutter.
fn three_pages() -> Document {
    let mut d = Document::from_text(&"Body line\n".repeat(140));
    d.last_section.page_w = 612.0;
    d.last_section.page_h = 792.0;
    d.last_section.margin_left = 72.0;
    d.last_section.margin_right = 72.0;
    d.last_section.gutter = 36.0;
    d
}

#[test]
fn even_pages_put_the_gutter_on_the_right_when_odd_and_even_pages_differ() {
    crate::test_fonts();
    let mut d = three_pages();
    d.settings.even_odd_headers = true;
    let l = lay(&d);
    assert!(l.pages.len() >= 3, "{} pages", l.pages.len());
    let width = d.last_section.text_width();
    for (x, p) in body_left(&l).iter().zip(&l.pages) {
        let want = if p.number % 2 == 0 { 72.0 } else { 108.0 };
        assert!((x - want).abs() < 0.01, "page {}: text at {x}, want {want}", p.number);
        assert!((p.body.x - want).abs() < 0.01 && (p.body.w - width).abs() < 0.01, "page {}: body {:?}", p.number, p.body);
    }
}

#[test]
fn without_odd_and_even_pages_the_gutter_stays_on_the_left() {
    crate::test_fonts();
    let l = lay(&three_pages());
    let lefts = body_left(&l);
    assert!(lefts.len() >= 3 && lefts.iter().all(|x| (x - 108.0).abs() < 0.01), "{lefts:?}");
}

#[test]
fn mirror_margins_with_odd_and_even_pages_keep_the_mirrored_layout() {
    crate::test_fonts();
    // Inside 108 (plus the 36 pt gutter), outside 36: odd pages at 144, even pages at 36, as
    // mirror margins alone give.
    let mut d = three_pages();
    d.last_section.margin_left = 108.0;
    d.last_section.margin_right = 36.0;
    d.settings.mirror_margins = true;
    let mirrored = body_left(&lay(&d));
    d.settings.even_odd_headers = true;
    let l = lay(&d);
    let both = body_left(&l);
    assert_eq!(mirrored, both, "Different odd and even pages changes nothing under mirror margins");
    for (x, p) in both.iter().zip(&l.pages) {
        let want = if p.number % 2 == 0 { 36.0 } else { 144.0 };
        assert!((x - want).abs() < 0.01, "page {}: text at {x}, want {want}", p.number);
    }
}

#[test]
fn a_gutter_at_the_top_does_not_move_even_pages_across() {
    crate::test_fonts();
    let mut d = three_pages();
    d.settings.even_odd_headers = true;
    d.settings.gutter_at_top = true;
    let lefts = body_left(&lay(&d));
    assert!(lefts.len() >= 3 && lefts.iter().all(|x| (x - lefts[0]).abs() < 0.01), "same left edge on every page: {lefts:?}");
}
