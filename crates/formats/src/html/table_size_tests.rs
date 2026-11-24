//! HTML table sizes are kept on open (#6925): a table's width in percent or points, a cell's width
//! in percent, and a row's height from CSS `height` or the `height` attribute on the row or its
//! cells, as an "at least" height.

use wordcraft_doc::Block;
use wordcraft_doc::props::HeightRule;
use wordcraft_doc::table::Table;

fn tables(html: &str) -> Vec<Table> {
    let doc = crate::model::to_doc(&super::parse(html));
    doc.body
        .iter()
        .filter_map(|b| match &**b {
            Block::Table(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

fn first(html: &str) -> Table {
    tables(html).into_iter().next().expect("a table")
}

fn page(body: &str) -> String {
    format!("<!DOCTYPE html><html><head><meta charset=\"utf-8\"></head><body>{body}</body></html>")
}

#[test]
fn percentage_table_and_cell_widths_are_kept() {
    let t = first(&page(
        r#"<table style="width:100%; border-collapse:collapse" border="1"><tr><td style="width:30%">30%</td><td style="width:70%">70%</td></tr></table>"#,
    ));
    assert_eq!(t.props.width_pct, Some(100.0));
    assert_eq!(t.props.width, None);
    let pct: Vec<Option<f32>> = t.rows[0].cells.iter().map(|c| c.props.width_pct).collect();
    assert_eq!(pct, vec![Some(30.0), Some(70.0)]);
}

#[test]
fn percentage_width_attributes_are_kept() {
    let t = first(&page(r#"<table width="50%"><tr><td width="25%">a</td><td>b</td></tr></table>"#));
    assert_eq!(t.props.width_pct, Some(50.0));
    assert_eq!(t.rows[0].cells[0].props.width_pct, Some(25.0));
}

#[test]
fn point_and_pixel_table_widths_are_kept() {
    let t = first(&page(r#"<table style="width:400pt"><tr><td style="width:100pt">a</td><td style="width:300pt">b</td></tr></table>"#));
    assert_eq!(t.props.width, Some(400.0));
    assert_eq!(t.props.width_pct, None);
    // Cell widths in points already worked: still so.
    let w: Vec<Option<f32>> = t.rows[0].cells.iter().map(|c| c.props.width).collect();
    assert_eq!(w, vec![Some(100.0), Some(300.0)]);
    // 300 CSS px = 225 pt.
    let t = first(&page(r#"<table width="300"><tr><td>a</td></tr></table>"#));
    assert_eq!(t.props.width, Some(225.0));
}

#[test]
fn row_heights_from_css_and_attributes_are_at_least_heights() {
    let t = first(&page(concat!(
        r#"<table style="width:400pt">"#,
        r#"<tr style="height:60pt"><td style="width:100pt; height:60pt">A</td><td>B</td></tr>"#,
        r#"<tr height="80"><td height="80">C</td><td>D</td></tr>"#,
        r#"<tr><td style="height:45pt">E</td><td>F</td></tr>"#,
        r#"<tr style="height:20pt"><td style="height:30pt">G</td><td>H</td></tr>"#,
        r#"<tr><td>I</td><td>J</td></tr>"#,
        "</table>"
    )));
    let h: Vec<(Option<f32>, HeightRule)> = t.rows.iter().map(|r| (r.props.height, r.props.height_rule)).collect();
    assert_eq!(
        h,
        vec![
            (Some(60.0), HeightRule::AtLeast),
            // 80 px = 60 pt.
            (Some(60.0), HeightRule::AtLeast),
            // The tallest cell's height when the row has none.
            (Some(45.0), HeightRule::AtLeast),
            // The taller of the row's and its cells' heights.
            (Some(30.0), HeightRule::AtLeast),
            (None, HeightRule::Auto),
        ]
    );
}

#[test]
fn out_of_range_sizes_are_clamped_or_ignored() {
    let t =
        first(&page(r#"<table style="width:250%"><tr style="height:5000pt"><td style="width:-5%">a</td><td style="width:abc%">b</td></tr></table>"#));
    assert_eq!(t.props.width_pct, Some(100.0));
    assert_eq!(t.rows[0].props.height, Some(1584.0));
    assert_eq!(t.rows[0].props.height_rule, HeightRule::AtLeast);
    assert_eq!(t.rows[0].cells[0].props.width_pct, None);
    assert_eq!(t.rows[0].cells[1].props.width_pct, None);
}
