//! A floating table that may not overlap a square-wrapped picture it starts over (the picture's
//! `allowOverlap` off, the table's `w:tblOverlap` "never", or both) moves right to start at the
//! picture's right edge, at the same height; one that may overlap stays over it. Measured in
//! Microsoft 365 Word (compatibility mode 15; Letter, 1-inch margins, no cell margins): a 200 pt
//! table at the margin over a 100 pt picture at the margin starts at 172 pt, at the top it has
//! without the picture, whatever the picture's distance from text on the right.
use crate::*;
use wordcraft_doc::para::{Anchor, Float, InlineObject, Wrap};
use wordcraft_doc::props::TableFloat;
use wordcraft_doc::{Pos, Table};

struct Setup {
    /// The picture: offset from the column's left, width, height, right distance from text;
    /// `None`: no picture.
    pic: Option<(f32, f32, f32, f32)>,
    /// The picture's `allowOverlap` is off.
    pic_no_overlap: bool,
    /// The table's offset below its anchor and width.
    table_y: f32,
    table_w: f32,
    /// The table may overlap other floats (no `w:tblOverlap`).
    table_overlap: bool,
}

const ALLOWED: Setup = Setup { pic: Some((0.0, 100.0, 100.0, 9.0)), pic_no_overlap: false, table_y: 0.0, table_w: 200.0, table_overlap: true };

/// "Alpha." with the picture anchored in it, the floating table (cell "TABLEROW"), then "Omega."
/// (the table's anchor).
fn doc(s: &Setup) -> Document {
    let mut d = Document::from_text("Alpha.\nOmega.");
    d.settings.compat_mode = 15;
    assert_eq!((d.last_section.margin_left, d.last_section.text_width()), (72.0, 468.0));
    let mut t = Table::new(1, 1, s.table_w);
    t.props.style = None;
    t.props.width = Some(s.table_w);
    t.props.fixed = true;
    t.props.cell_margins = Some([0.0; 4]);
    t.props.float = Some(TableFloat {
        h_rel: Anchor::Margin,
        v_rel: Anchor::Paragraph,
        x: 0.0,
        y: s.table_y,
        dist: [0.0; 4],
        overlap: s.table_overlap,
        ..Default::default()
    });
    d.body.insert(1, Arc::new(Block::Table(t)));
    d.para_mut(StoryRef::Body, &Path(vec![1, 0, 0, 0])).unwrap().insert_text(0, "TABLEROW", &Default::default()).unwrap();
    if let Some((x, w, h, dist_r)) = s.pic {
        // The model keeps one left/right distance; Word's distR = 0 row is the one that differs.
        let float = Float {
            wrap: Wrap::Square,
            h_rel: Anchor::Column,
            v_rel: Anchor::Paragraph,
            x,
            y: 0.0,
            dist: dist_r,
            no_overlap: s.pic_no_overlap,
            ..Default::default()
        };
        let pic = InlineObject::Image { media: "m".into(), w, h, alt: String::new(), float, crop: [0.0; 4], ole: None, fx: Default::default() };
        d.insert_object(&Pos::body(0, 0), pic, &Default::default()).unwrap();
    }
    d
}

/// The table cell's left edge and top on page 1.
fn table_at(s: &Setup) -> (f32, f32) {
    crate::test_fonts();
    let l = layout(&doc(s), &mut LayoutCache::new(), &LayoutOptions::default());
    l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, table, .. } if table.0 == [1] => Some((rect.x, rect.y)),
            _ => None,
        })
        .expect("the table is placed on page 1")
}

/// The table's top without the picture.
fn plain_top(s: &Setup) -> f32 {
    table_at(&Setup { pic: None, ..*s }).1
}

fn assert_over(s: Setup) {
    let (x, y) = table_at(&s);
    assert!((x - 72.0).abs() <= 0.5, "the table stays at the margin, over the picture: {x}");
    assert!((y - plain_top(&s)).abs() <= 0.5, "the table keeps its height: {y} vs {}", plain_top(&s));
}

fn assert_beside(s: Setup) {
    let (x, y) = table_at(&s);
    assert!((171.0..=173.0).contains(&x), "the table starts at the picture's right edge (172): {x}");
    assert!((y - plain_top(&s)).abs() <= 0.5, "the table keeps its height: {y} vs {}", plain_top(&s));
}

#[test]
fn row1_overlap_allowed_the_table_covers_the_picture() {
    assert_over(ALLOWED);
}

#[test]
fn row2_overlap_allowed_a_table_lower_down_stays_at_the_margin() {
    assert_over(Setup { pic: Some((0.0, 100.0, 50.0, 9.0)), table_y: 100.0, table_w: 400.0, ..ALLOWED });
}

#[test]
fn row3_overlap_allowed_a_picture_to_the_right_leaves_the_table() {
    assert_over(Setup { pic: Some((300.0, 100.0, 100.0, 9.0)), ..ALLOWED });
}

#[test]
fn row5_picture_overlap_off_moves_the_table_beside_it() {
    assert_beside(Setup { pic_no_overlap: true, ..ALLOWED });
}

#[test]
fn row5_table_overlap_off_moves_the_table_beside_the_picture() {
    assert_beside(Setup { table_overlap: false, ..ALLOWED });
}

#[test]
fn row5_both_overlap_off_moves_the_table_beside_the_picture() {
    assert_beside(Setup { pic_no_overlap: true, table_overlap: false, ..ALLOWED });
}

#[test]
fn row5_a_table_already_below_the_picture_does_not_move() {
    let s = Setup { pic_no_overlap: true, table_overlap: false, table_y: 120.0, ..ALLOWED };
    assert_over(s);
}

#[test]
fn row8_a_wide_table_that_still_fits_moves_beside_the_picture() {
    assert_beside(Setup { table_overlap: false, table_w: 350.0, ..ALLOWED });
}

#[test]
fn row9_the_pictures_right_distance_does_not_add() {
    assert_beside(Setup { pic: Some((0.0, 100.0, 100.0, 0.0)), table_overlap: false, ..ALLOWED });
}

#[test]
fn row10_a_short_picture_moves_the_table_too() {
    assert_beside(Setup { pic: Some((0.0, 100.0, 40.0, 9.0)), table_overlap: false, ..ALLOWED });
}
