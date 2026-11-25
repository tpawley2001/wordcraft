//! CSS `padding` on HTML table cells is kept as the cell's own margins, as Word keeps it when it
//! opens the page (#7355): `padding:16pt` -> 16 pt on every side (Word writes `w:tcMar` 320 twips),
//! `padding:0` -> an explicit zero, overriding the table's default cell margins.

use wordcraft_doc::Block;

/// Every cell's margins (top, left, bottom, right) in the first table, row by row: the full set,
/// else the sides the cell sets itself.
fn cell_margins(html: &str) -> Vec<Vec<(Option<[f32; 4]>, Option<[Option<f32>; 4]>)>> {
    let doc = crate::model::to_doc(&super::parse(html));
    let t = doc
        .body
        .iter()
        .find_map(|b| match &**b {
            Block::Table(t) => Some(t.clone()),
            _ => None,
        })
        .expect("a table");
    t.rows.iter().map(|r| r.cells.iter().map(|c| (c.props.margins, c.props.partial_margins)).collect()).collect()
}

fn one_row(cells: &str) -> String {
    format!("<html><body><table><tr>{cells}</tr></table></body></html>")
}

#[test]
fn padding_on_a_cell_sets_all_four_margins_and_zero_overrides() {
    let m = cell_margins(&one_row(r#"<td style="width:110pt;padding:16pt">Wide</td><td style="width:110pt;padding:0">Tight</td>"#));
    assert_eq!(m[0][0].0, Some([16.0; 4]));
    assert_eq!(m[0][1].0, Some([0.0; 4]));
}

/// CSS shorthand order is top, right, bottom, left (CSS 2.1 §8.4); the model's is top, left,
/// bottom, right. Lengths in px are 0.75 pt.
#[test]
fn padding_shorthand_with_two_three_and_four_values() {
    let m = cell_margins(&one_row(
        r#"<td style="padding:2pt 4pt">a</td><td style="padding:1pt 2pt 3pt">b</td><td style="padding:1pt 2pt 3pt 4pt">c</td><th style="padding:8px">d</th>"#,
    ));
    assert_eq!(m[0][0].0, Some([2.0, 4.0, 2.0, 4.0]));
    assert_eq!(m[0][1].0, Some([1.0, 2.0, 3.0, 2.0]));
    assert_eq!(m[0][2].0, Some([1.0, 4.0, 3.0, 2.0]));
    assert_eq!(m[0][3].0, Some([6.0; 4]));
}

/// Longhands set one side; a later declaration wins over an earlier one (shorthand or longhand).
#[test]
fn padding_longhands_set_their_own_side() {
    let m = cell_margins(&one_row(
        r#"<td style="padding-left:5pt">a</td><td style="padding:3pt;padding-top:9pt">b</td><td style="padding-right:7pt;padding:1pt">c</td>"#,
    ));
    assert_eq!(m[0][0], (None, Some([None, Some(5.0), None, None])));
    assert_eq!(m[0][1].0, Some([9.0, 3.0, 3.0, 3.0]));
    assert_eq!(m[0][2].0, Some([1.0; 4]));
}

/// Values CSS calls invalid for padding (negative, percentages Word can't place, garbage) are
/// ignored, as is the whole shorthand when one of its values is invalid; no padding stays `None`.
#[test]
fn invalid_padding_is_ignored() {
    let m = cell_margins(&one_row(
        r#"<td style="padding:-4pt">a</td><td style="padding:10%">b</td><td style="padding:abc">c</td><td style="padding:2pt -1pt">d</td><td>e</td>"#,
    ));
    for (i, c) in m[0].iter().enumerate() {
        assert_eq!(*c, (None, None), "cell {i}");
    }
}

/// A bordered table that gives its width or row heights keeps the table style its borders come
/// from (#6925).
#[test]
fn a_sized_bordered_table_keeps_its_borders() {
    let style = |html: &str| {
        let doc = crate::model::to_doc(&super::parse(html));
        doc.body.iter().find_map(|b| match &**b {
            Block::Table(t) => Some(t.props.style.clone()),
            _ => None,
        })
    };
    let plain = style(r#"<table border="1"><tr><td>a</td></tr></table>"#);
    let sized = style(r#"<table border="1" style="width:100%"><tr style="height:40pt"><td>a</td></tr></table>"#);
    assert!(plain.as_ref().is_some_and(Option::is_some));
    assert_eq!(sized, plain);
}
