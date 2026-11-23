//! Border Painter paints the clicked border, and Border Sampler reads one back (Table Design ›
//! Borders, from storytold/wordcraft#1781). Acceptance tests; the spec names the others
//! (merged cells, column spans, the UI).

use super::*;
use serde_json::json;

fn first_table(s: &Session) -> Table {
    s.doc.body.iter().find_map(|b| b.as_table()).cloned().unwrap()
}

fn cell_rect(s: &mut Session, row: usize, cell: usize) -> Rect {
    s.layout().pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, row: r, cell: c, .. } if *r == row && *c == cell => Some(*rect),
            _ => None,
        })
        .unwrap()
}

fn two_by_two() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("table.quick", &json!({"rows": 2, "cols": 2})).unwrap();
    s
}

fn side(t: &Table, r: usize, c: usize) -> Borders {
    t.rows[r].cells[c].props.borders.unwrap_or_default()
}

/// A click on the line between two cells paints that line in both cells; nothing else changes.
#[test]
fn border_painter_paints_the_clicked_inside_edge_on_both_cells() {
    let mut s = two_by_two();
    let before = first_table(&s);
    let r = cell_rect(&mut s, 0, 0);
    let (x, y) = (r.right(), r.y + r.h / 2.0);
    s.run("table.borderPainter", &json!({"page": 0, "x": x, "y": y, "style": "double", "width": 1.5, "color": "FF0000"})).unwrap();
    let pen = Border { style: BorderStyle::Double, width: 1.5, color: Rgb::parse("FF0000"), space: 0.0 };
    let t = first_table(&s);
    assert_eq!((side(&t, 0, 0).right, side(&t, 0, 1).left), (Some(pen), Some(pen)));
    assert_eq!(side(&t, 0, 0).left, side(&before, 0, 0).left, "the other sides keep their borders");
    assert_eq!(side(&t, 1, 0), side(&before, 1, 0), "the row below is untouched");
    assert_eq!(t.props.borders, before.props.borders, "the table's own borders are untouched");
    // One undo step takes it back.
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(first_table(&s), before);
}

/// A click on the line under a cell paints it on that cell's bottom and the top of the one below.
#[test]
fn border_painter_paints_a_horizontal_inside_edge() {
    let mut s = two_by_two();
    let r = cell_rect(&mut s, 0, 1);
    s.run("table.borderPainter", &json!({"page": 0, "x": r.x + r.w / 2.0, "y": r.bottom(), "style": "dashed", "width": 1.0})).unwrap();
    let pen = Border { style: BorderStyle::Dashed, width: 1.0, color: None, space: 0.0 };
    let t = first_table(&s);
    assert_eq!((side(&t, 0, 1).bottom, side(&t, 1, 1).top), (Some(pen), Some(pen)));
}

/// A click away from every border is an error and changes nothing.
#[test]
fn border_painter_off_a_border_changes_nothing() {
    let mut s = two_by_two();
    let before = s.doc.body.clone();
    let r = cell_rect(&mut s, 0, 0);
    let middle = json!({"page": 0, "x": r.x + r.w / 2.0, "y": r.y + r.h / 2.0, "style": "double", "width": 1.5});
    assert!(s.run("table.borderPainter", &middle).is_err());
    assert_eq!(s.doc.body, before);
}

/// Border Sampler reads back what the painter painted.
#[test]
fn border_at_reads_back_what_the_painter_painted() {
    let mut s = two_by_two();
    let r = cell_rect(&mut s, 0, 0);
    let at = json!({"page": 0, "x": r.right(), "y": r.y + r.h / 2.0});
    let mut paint = at.clone();
    paint["style"] = json!("triple");
    paint["width"] = json!(0.75);
    paint["color"] = json!("00B050");
    s.run("table.borderPainter", &paint).unwrap();
    let got = s.run("table.borderAt", &at).unwrap();
    assert_eq!((got["style"].as_str(), got["width"].as_f64(), got["color"].as_str()), (Some("triple"), Some(0.75), Some("00B050")));
}

/// A bad colour is rejected and nothing changes.
#[test]
fn border_painter_rejects_a_bad_colour() {
    let mut s = two_by_two();
    let before = s.doc.body.clone();
    let r = cell_rect(&mut s, 0, 0);
    let bad = json!({"page": 0, "x": r.right(), "y": r.y + r.h / 2.0, "style": "single", "color": "not a colour"});
    assert!(s.run("table.borderPainter", &bad).is_err());
    assert_eq!(s.doc.body, before);
}
