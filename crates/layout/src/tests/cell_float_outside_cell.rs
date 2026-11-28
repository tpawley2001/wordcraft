//! Before Word 2013 layout (compatibility mode below 15) a body table cell's float with Layout in
//! table cell off, placed from the page or its margins, is placed from the page (measured in
//! Word). Synthetic fixture: a Letter page with 1 in margins, six one-line paragraphs, then a
//! one-cell table indented 1 in whose paragraph holds a 36 pt square picture.
use super::*;
use wordcraft_doc::Paragraph;
use wordcraft_doc::para::{Anchor, Float, Wrap};

fn doc(mode: u32, outside_cell: bool, (h_rel, v_rel): (Anchor, Anchor), (x, y): (f32, f32)) -> Document {
    let mut d = Document::from_text("One\nTwo\nThree\nFour\nFive\nSix");
    d.settings.compat_mode = mode;
    let s = &mut d.last_section;
    (s.page_w, s.page_h) = (612.0, 792.0);
    (s.margin_left, s.margin_right, s.margin_top, s.margin_bottom) = (72.0, 72.0, 72.0, 72.0);
    let mut t = Table::new(1, 1, 250.0);
    t.props.style = None;
    t.props.width = Some(250.0);
    t.props.indent = Some(72.0);
    let mut p = Paragraph::with_text("Cell", Default::default());
    let float = Float { wrap: Wrap::InFrontOfText, h_rel, v_rel, x, y, outside_cell, ..Default::default() };
    let picture =
        InlineObject::Image { media: "pic".into(), w: 36.0, h: 36.0, alt: "pic".into(), float, crop: [0.0; 4], fx: Default::default(), ole: None };
    p.insert_object(0, picture, &Default::default()).unwrap();
    t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(p)];
    let at = d.body.len();
    d.insert_block(StoryRef::Body, &Path::top(at), Block::Table(t)).unwrap();
    d
}

/// The picture's rect, its cell's rect, on the first page.
fn placed(d: &Document) -> (Rect, Rect) {
    let layout = lay(d);
    let items = &layout.pages[0].items;
    let picture = items.iter().find_map(|p| if let Placed::Image { rect, .. } = p { Some(*rect) } else { None }).unwrap();
    let cell = items.iter().find_map(|p| if let Placed::Cell { rect, .. } = p { Some(*rect) } else { None }).unwrap();
    (picture, cell)
}

const PAGE: (Anchor, Anchor) = (Anchor::Page, Anchor::Page);

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5
}

#[test]
fn legacy_modes_place_it_from_the_page_corner() {
    for mode in [12, 14] {
        let (r, cell) = placed(&doc(mode, true, PAGE, (72.0, 360.0)));
        assert!(near(r.x, 72.0) && near(r.y, 360.0), "mode {mode}: {r:?} (cell {cell:?})");
    }
}

#[test]
fn mode_15_ignores_it_and_places_it_from_the_cell() {
    let (off, _) = placed(&doc(15, true, PAGE, (72.0, 360.0)));
    let (on, _) = placed(&doc(15, false, PAGE, (72.0, 360.0)));
    assert!(near(off.x, on.x) && near(off.y, on.y), "{off:?} vs {on:?}");
}

#[test]
fn layout_in_cell_on_stays_in_the_cell() {
    let (r, cell) = placed(&doc(14, false, PAGE, (72.0, 360.0)));
    assert!(r.x > cell.x + 60.0 && r.y > cell.y + 300.0, "from the cell: {r:?}, cell {cell:?}");
}

#[test]
fn margin_anchors_measure_from_the_margins() {
    let (r, _) = placed(&doc(14, true, (Anchor::Margin, Anchor::Margin), (0.0, 0.0)));
    assert!(near(r.x, 72.0) && near(r.y, 72.0), "{r:?}");
}

#[test]
fn column_anchor_is_not_placed_from_the_page() {
    let at = (Anchor::Column, Anchor::Page);
    let (off, _) = placed(&doc(14, true, at, (72.0, 360.0)));
    let (on, _) = placed(&doc(14, false, at, (72.0, 360.0)));
    assert!(near(off.x, on.x) && near(off.y, on.y), "{off:?} vs {on:?}");
}

#[test]
fn placed_from_the_page_it_takes_no_room_in_the_row() {
    let (_, off) = placed(&doc(14, true, PAGE, (72.0, 360.0)));
    let (_, on) = placed(&doc(14, false, PAGE, (72.0, 360.0)));
    assert!(near(off.h, on.h), "row {off:?} vs {on:?}");
}
