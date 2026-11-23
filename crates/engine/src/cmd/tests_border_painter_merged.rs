//! Border Painter on merged cells, the selection fallback and hostile points (from
//! storytold/wordcraft#1781). The basic cases are in `tests_border_painter.rs`.

use super::*;

fn session() -> Session {
    Session::new(wordcraft_doc::Document::new())
}

/// A table of `rows` x `cols` whose grid cells `(r0..=r1, g0..=g1)` are merged.
fn merged_table(s: &mut Session, rows: u32, cols: u32, merge: (usize, usize, usize, usize)) {
    s.run("insert.table", &json!({"rows": rows, "cols": cols})).unwrap();
    let i = s.doc.body.iter().position(|b| b.as_table().is_some()).unwrap();
    let tp = Path(vec![i as u32]);
    s.doc.table_mut(StoryRef::Body, &tp).unwrap().merge(merge.0, merge.1, merge.2, merge.3);
    crate::cmd::table::touch_cells(s, &tp).unwrap();
}

/// The drawn (not covered) box of cell (`row`, `cell`) on page 0.
fn drawn_cell(s: &mut Session, row: usize, cell: usize) -> Rect {
    s.layout().pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, row: r, cell: c, covered: false, .. } if *r == row && *c == cell => Some(*rect),
            _ => None,
        })
        .unwrap()
}

/// The style of every rule the page draws through (`x`, `y`): horizontal rules at `y` covering
/// `x`, or vertical rules at `x` covering `y`.
fn rules_through(s: &mut Session, x: f32, y: f32, horizontal: bool) -> Vec<BorderStyle> {
    let near = |a: f32, b: f32| (a - b).abs() < 0.6;
    s.layout().pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Rule { x0, y0, x1, y1, border, .. } => {
                let hit = if horizontal {
                    near(*y0, y) && near(*y1, y) && x0.min(*x1) <= x && x <= x0.max(*x1)
                } else {
                    near(*x0, x) && near(*x1, x) && y0.min(*y1) <= y && y <= y0.max(*y1)
                };
                hit.then_some(border.style)
            }
            _ => None,
        })
        .collect()
}

fn all_double(drawn: &[BorderStyle]) -> bool {
    !drawn.is_empty() && drawn.iter().all(|b| *b == BorderStyle::Double)
}

fn paint(s: &mut Session, x: f32, y: f32) {
    s.run("table.borderPainter", &json!({"page": 0, "x": x, "y": y, "style": "double"})).unwrap();
}

/// A vertically merged cell's bottom is drawn under the merge's last row, and its side row by
/// row: a click on either paints the whole line the page draws.
#[test]
fn border_painter_paints_a_vertically_merged_cells_edges() {
    let mut s = session();
    // Column 0, rows 0-1 merged, in a 3 x 2 table.
    merged_table(&mut s, 3, 2, (0, 1, 0, 0));
    let m = drawn_cell(&mut s, 0, 0);
    let (mid_x, bottom) = (m.x + m.w / 2.0, m.bottom());
    assert!(!rules_through(&mut s, mid_x, bottom, true).contains(&BorderStyle::Double));
    paint(&mut s, mid_x, bottom - 1.0);
    let drawn = rules_through(&mut s, mid_x, bottom, true);
    assert!(all_double(&drawn), "the merge's bottom line: {drawn:?}");
    // Its right side, clicked beside the merge's second row: both rows' parts change.
    let right = m.right();
    let (row0, row1) = (drawn_cell(&mut s, 0, 1), drawn_cell(&mut s, 1, 1));
    paint(&mut s, right - 1.0, row1.y + row1.h / 2.0);
    for y in [row0.y + row0.h / 2.0, row1.y + row1.h / 2.0] {
        let drawn = rules_through(&mut s, right, y, false);
        assert!(all_double(&drawn), "the merge's right side at y {y}: {drawn:?}");
    }
}

/// Next to a cell spanning several columns, every cell along the line gets the pen, so no old
/// line is left drawn under the new one, from either side.
#[test]
fn border_painter_paints_across_a_column_span() {
    for from_below in [false, true] {
        let mut s = session();
        // Row 0: grid columns 0-1 merged into one wide cell, in a 2 x 3 table.
        merged_table(&mut s, 2, 3, (0, 0, 0, 1));
        let wide = drawn_cell(&mut s, 0, 0);
        let bottom = wide.bottom();
        if from_below {
            let below = drawn_cell(&mut s, 1, 1);
            paint(&mut s, below.x + below.w / 2.0, below.y + 1.0);
        } else {
            // A quarter in: the middle is where the row below's cells meet.
            paint(&mut s, wide.x + wide.w / 4.0, bottom - 1.0);
        }
        for x in [wide.x + wide.w * 0.25, wide.x + wide.w * 0.75] {
            let drawn = rules_through(&mut s, x, bottom, true);
            assert!(all_double(&drawn), "under the wide cell at x {x} (from below: {from_below}): {drawn:?}");
        }
        let last = drawn_cell(&mut s, 0, 1);
        assert!(!rules_through(&mut s, last.x + last.w / 2.0, bottom, true).contains(&BorderStyle::Double), "not past the line");
    }
}

/// Without a point, Border Painter keeps painting the selection's table borders (`kind`).
#[test]
fn border_painter_without_a_point_keeps_selection_behaviour() {
    let mut s = session();
    s.run("insert.table", &json!({"rows": 2, "cols": 2})).unwrap();
    s.run("table.borderPainter", &json!({"kind": "top", "style": "dashed", "width": 3.0, "color": "FF0000"})).unwrap();
    let t = s.doc.body.iter().find_map(|b| b.as_table()).unwrap();
    let top = t.props.borders.and_then(|b| b.top).unwrap();
    assert_eq!((top.style, top.width, top.color), (BorderStyle::Dashed, 3.0, Rgb::parse("FF0000")));
}

/// Off the table, a page that isn't there, junk coordinates and a hostile width: errors or a
/// clamped pen, never a crash; an error leaves the undo history alone.
#[test]
fn border_painter_survives_hostile_points() {
    let mut s = session();
    s.run("insert.table", &json!({"rows": 2, "cols": 2})).unwrap();
    let depth = s.undo_depth();
    for bad in [
        json!({"page": 0, "x": 1.0, "y": 1.0}),
        json!({"page": 1e18, "x": -1e30, "y": 1e30}),
        json!({"page": 0, "x": "left"}),
        json!({"page": 0, "x": f32::MAX, "y": f32::MIN}),
    ] {
        assert!(s.run("table.borderPainter", &bad).is_err(), "{bad}");
        assert!(s.run("table.borderAt", &bad).is_err(), "{bad}");
    }
    let r = drawn_cell(&mut s, 0, 0);
    assert!(s.run("table.borderPainter", &json!({"page": 0, "x": r.right(), "y": r.y + 2.0, "style": "none"})).is_err(), "none isn't a pen");
    assert_eq!(s.undo_depth(), depth);
    s.run("table.borderPainter", &json!({"page": 0, "x": r.right(), "y": r.y + 2.0, "width": 1e30})).unwrap();
    let got = s.run("table.borderAt", &json!({"page": 0, "x": r.right(), "y": r.y + 2.0})).unwrap();
    assert_eq!(got["width"].as_f64(), Some(6.0), "clamped to Word's heaviest");
}
