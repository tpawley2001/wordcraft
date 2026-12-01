//! A row of a minimum ("at least") height split across pages: every part of it is at least the
//! row's height (ECMA-376 §17.4.80 `w:hRule="atLeast"`), as measured in Word for Windows.

use super::{at_least_rows, lines_in_cell};
use crate::Placed;

/// Every part of a row of a minimum ("at least") height split across pages is at least that
/// tall, as measured in Word for Windows (rows at least 30 to 320 pt tall, split over two to four
/// pages): the part that goes on to the next page holds the text left for it at its top, also
/// in a cell aligned to the bottom, and what follows the row starts below the whole part.
#[test]
fn every_part_of_a_split_at_least_row_is_at_least_that_tall() {
    crate::test_fonts();
    use wordcraft_doc::props::{HeightRule, VAlign};
    for valign in [VAlign::Top, VAlign::Bottom] {
        // 140 pt left on the page: a row at least 100 pt tall starts there, and a few of its
        // twelve 14 pt lines go on to the next page.
        let (l, pages) = at_least_rows(140.0, 2, |t| {
            t.rows[0].props.height = Some(100.0);
            t.rows[0].props.height_rule = HeightRule::AtLeast;
            t.rows[0].cells[0].props.valign = Some(valign);
            t.rows[0].cells[0].blocks = lines_in_cell(12, "Line");
        });
        assert_eq!(pages, vec![vec![0], vec![0, 1]], "{valign:?}");
        let page = &l.pages[1];
        let cell = |row: usize| {
            page.items.iter().find_map(|it| if let Placed::Cell { row: r, rect, .. } = it { (*r == row).then_some((rect.y, rect.h)) } else { None })
        };
        let lines: Vec<f32> = page
            .items
            .iter()
            .filter_map(|it| match it {
                Placed::Lines { path, y, .. } if path.0.len() == 4 && path.0[..3] == [1, 0, 0] => Some(*y),
                _ => None,
            })
            .collect();
        let (Some((top, height)), Some((next, _))) = (cell(0), cell(1)) else { panic!("{valign:?}: no cells on page 2") };
        // The lines left need less than half of it.
        assert!(!lines.is_empty() && lines.len() < 4, "{valign:?}: {lines:?}");
        // 100 pt and the 0.5 pt top border band, as for the row on one page.
        assert!((height - 100.5).abs() < 0.05, "{valign:?}: the part that goes on is {height} pt tall");
        assert!((lines[0] - (top + 0.5)).abs() < 0.05, "{valign:?}: its text starts at its top ({top}): {lines:?}");
        assert!((next - (top + height)).abs() < 0.05, "{valign:?}: the next row at {next} follows the whole part");
    }
    // The band at the top of the part is that of the table's top border, which Word draws there,
    // not of the row's own top border: in a table with 3 pt lines between its rows and none
    // around it the part of the second row is 100 pt tall, and 103 pt with a 3 pt top border.
    use wordcraft_doc::props::{Border, BorderStyle, Borders};
    let line = |width: f32| Some(Border { style: if width > 0.0 { BorderStyle::Single } else { BorderStyle::None }, width, color: None, space: 0.0 });
    for (around, tall) in [(0.0, 100.0), (3.0, 103.0)] {
        let (l, pages) = at_least_rows(160.0, 3, |t| {
            t.props.borders =
                Some(Borders { top: line(around), left: line(0.0), bottom: line(0.0), right: line(0.0), between: line(3.0), inside_v: line(0.0) });
            t.rows[1].props.height = Some(100.0);
            t.rows[1].props.height_rule = HeightRule::AtLeast;
            t.rows[1].cells[0].blocks = lines_in_cell(12, "Line");
        });
        assert_eq!(pages, vec![vec![0, 1], vec![1, 2]], "top border {around}");
        let cell = |row: usize| {
            l.pages[1]
                .items
                .iter()
                .find_map(|it| if let Placed::Cell { row: r, rect, .. } = it { (*r == row).then_some((rect.y, rect.h)) } else { None })
        };
        let (Some((top, height)), Some((next, _))) = (cell(1), cell(2)) else { panic!("top border {around}: no cells on page 2") };
        assert!((height - tall).abs() < 0.05, "top border {around}: the part that goes on is {height} pt tall");
        assert!((next - (top + height)).abs() < 0.05, "top border {around}: the next row at {next} follows the part at {top}");
    }
}
