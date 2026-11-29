//! Mirror indents (`w:mirrorIndents`) swap the left and right indents on alternate pages. Measured
//! in Microsoft 365 Word: in compatibility mode 15 the swap is on even pages; in modes 11, 12 and 14
//! (and RTF/.doc documents) it is on ODD pages. Left indent 2 in, right indent 0.5 in, 1 in margins:
//! Word draws page 1 / 2 / 3 at 108 / 216 / 108 pt before mode 15, 216 / 108 / 216 pt in mode 15.

use super::*;
use wordcraft_doc::Pos;

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

/// Three one-line paragraphs with mirrored indents (left 144 pt, right 36 pt), each on its own
/// page, in compatibility mode `mode`; the caret x of each.
fn xs(mode: u32) -> Vec<(usize, f32)> {
    crate::test_fonts();
    let mut d = Document::from_text("page one\npage two\npage three");
    d.settings.compat_mode = mode;
    for i in 0..3 {
        let at = Pos::body(i, 0);
        d.format_paragraphs(&at, &at, &|p| {
            p.indent_left = Some(144.0);
            p.indent_right = Some(36.0);
            p.mirror_indents = Some(true);
            p.page_break_before = Some(i > 0);
        })
        .unwrap();
    }
    let l = lay(&d);
    assert_eq!(l.pages.len(), 3, "mode {mode}");
    (0..3)
        .map(|i| {
            let c = l.caret(&Pos::body(i, 0)).unwrap();
            (c.page, c.x)
        })
        .collect()
}

fn check(mode: u32, want: [f32; 3]) {
    let got = xs(mode);
    for (i, ((page, x), w)) in got.iter().zip(want).enumerate() {
        assert_eq!(*page, i, "mode {mode}: paragraph {i} page");
        assert!((x - w).abs() < 0.5, "mode {mode}: page {} text at {x}, Word {w} ({got:?})", i + 1);
    }
}

#[test]
fn mode_15_swaps_on_even_pages() {
    check(15, [216.0, 108.0, 216.0]);
}

#[test]
fn mode_14_swaps_on_odd_pages() {
    check(14, [108.0, 216.0, 108.0]);
}

#[test]
fn mode_12_swaps_on_odd_pages() {
    check(12, [108.0, 216.0, 108.0]);
}

#[test]
fn mode_11_swaps_on_odd_pages() {
    check(11, [108.0, 216.0, 108.0]);
}
