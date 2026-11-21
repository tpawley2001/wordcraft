//! Cell percentages (`w:tcW w:type="pct"`, fiftieths of a percent) that Word rounded so a
//! complete row comes one unit short of 100% still fill the table. Synthetic tables only.
use super::*;

/// A 468pt-wide, mode 15 body holding `t`; the first row's cell rectangles, left to right.
fn first_row(t: Table) -> Vec<Rect> {
    let mut d = Document::from_text("Body");
    d.last_section.page_w = 612.0;
    d.last_section.page_h = 792.0;
    d.last_section.margin_left = 72.0;
    d.last_section.margin_right = 72.0;
    d.settings.compat_mode = 15;
    d.insert_block(StoryRef::Body, &Path::top(0), Block::Table(t)).unwrap();
    let layout = lay(&d);
    let mut cells: Vec<(usize, Rect)> = layout.pages[0]
        .items
        .iter()
        .filter_map(|p| match p {
            Placed::Cell { rect, row: 0, cell, table, .. } if table.0 == vec![0] => Some((*cell, *rect)),
            _ => None,
        })
        .collect();
    cells.sort_by_key(|c| c.0);
    cells.into_iter().map(|c| c.1).collect()
}

/// 1666 / 1667 / 1666 fiftieths (99.98%) in a 100% table over a stale grid: the row spans the
/// whole table and its inner edges sit at a third and two thirds of it.
#[test]
fn rounded_thirds_fill_the_row() {
    let mut t = Table::new(2, 3, 468.0);
    t.props.style = None;
    t.props.width_pct = Some(100.0);
    t.grid = vec![100.0, 168.0, 200.0];
    for row in &mut t.rows {
        for (cell, fiftieths) in row.cells.iter_mut().zip([1666.0f32, 1667.0, 1666.0]) {
            cell.props.width = None;
            cell.props.width_pct = Some(fiftieths / 50.0);
        }
    }
    let cells = first_row(t);
    assert_eq!(cells.len(), 3, "{cells:?}");
    let (left, right) = (cells[0].x, cells[2].right());
    assert!((right - left - 468.0).abs() < 0.05, "{cells:?}");
    let third = (right - left) / 3.0;
    assert!((cells[0].right() - left - third).abs() < 0.05, "{cells:?}");
    assert!((cells[2].x - left - 2.0 * third).abs() < 0.05, "{cells:?}");
}
