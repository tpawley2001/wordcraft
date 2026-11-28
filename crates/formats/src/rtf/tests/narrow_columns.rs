//! A table column narrower than 6 pt keeps the width its `\cellx` edges give (a form exported from a
//! spreadsheet has many narrow columns; raising each to 6 pt pushed the table past the margin). A
//! column of 1 pt or less still gives the table equal columns, as before.

use super::*;
use wordcraft_doc::Document;

fn open(edges: &[i32]) -> Document {
    let defs: String = edges.iter().map(|e| format!(r"\cellx{e}")).collect();
    let cells: String = edges.iter().map(|_| r"x\cell ").collect();
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Arial;}}}}\trowd\trgaph0{defs}\pard\intbl {cells}\row\pard AFTER\par}}").as_bytes())
        .unwrap()
}

/// The table's grid in points, rounded to 0.01.
fn grid(d: &Document) -> Vec<f32> {
    let t = d.body.iter().find_map(|b| b.as_table()).expect("a table");
    t.grid.iter().map(|w| (w * 100.0).round() / 100.0).collect()
}

#[test]
fn three_point_columns_keep_their_width() {
    assert_eq!(grid(&open(&[60, 2000, 2060, 4000])), vec![3.0, 97.0, 3.0, 97.0]);
}

#[test]
fn a_two_point_column_keeps_its_width() {
    assert_eq!(grid(&open(&[2000, 2040, 4000])), vec![100.0, 2.0, 98.0]);
}

#[test]
fn ordinary_columns_are_unchanged() {
    assert_eq!(grid(&open(&[2000, 4000])), vec![100.0, 100.0]);
}

#[test]
fn a_column_of_a_point_or_less_never_reaches_the_grid() {
    let g = grid(&open(&[10, 2000]));
    assert!(g.iter().all(|&w| w > 1.0), "no column of 1 pt or less: {g:?}");
}
