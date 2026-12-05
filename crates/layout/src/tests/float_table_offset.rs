//! A floating table placed by an offset (`w:tblpPr` with `w:tblpX`, ECMA-376 Part 1 §17.4.57):
//! before Word 2013 its first cell's text is at the offset, moved by the table's indent; from it
//! its edge is, moved in by half its left border (a first row's `w:tblPrEx` border when it has
//! one), as for a table in the text.
use super::*;

/// A floating table placed by an offset from the margin (measured in Word for Windows): before
/// Word 2013 its first cell's text is at the offset, moved by `w:tblInd`; from it its edge is,
/// moved in by half its left border, and `w:tblInd` doesn't move it.
#[test]
fn a_floating_table_placed_by_an_offset_takes_its_indent_before_word_2013_only() {
    crate::test_fonts();
    use wordcraft_doc::para::Anchor;
    use wordcraft_doc::props::TableFloat;
    let text_x = |mode: u32, indent: Option<f32>| {
        let mut t = Table::new(1, 2, 300.0);
        t.props.fixed = true;
        t.props.indent = indent;
        t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
        t.props.borders = Some(wordcraft_doc::props::Borders::all(wordcraft_doc::props::Border::single(0.5)));
        t.props.float = Some(TableFloat { h_rel: Anchor::Margin, v_rel: Anchor::Paragraph, ..Default::default() });
        for c in &mut t.rows[0].cells {
            c.blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Cell", Default::default()))];
        }
        let mut d = Document::from_text("Below");
        d.settings.compat_mode = mode;
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
        lay(&d).pages[0]
            .items
            .iter()
            .find_map(|i| match i {
                Placed::Lines { path, x, .. } if path.0 == [0, 0, 0, 0] => Some(*x),
                _ => None,
            })
            .expect("the first cell's text")
    };
    let margin = 72.0;
    assert!((text_x(14, None) - margin).abs() < 0.01, "mode 14: {}", text_x(14, None));
    assert!((text_x(14, Some(-5.4)) - (margin - 5.4)).abs() < 0.01, "mode 14, indent: {}", text_x(14, Some(-5.4)));
    assert!((text_x(15, None) - (margin + 0.25 + 5.4)).abs() < 0.01, "mode 15: {}", text_x(15, None));
    assert!((text_x(15, Some(-5.4)) - (margin + 0.25 + 5.4)).abs() < 0.01, "mode 15, indent: {}", text_x(15, Some(-5.4)));
}

/// #8517: a floating right-to-left table placed by an offset has its left edge at the offset in
/// every mode, whatever its first cell's margins, its indent or its left border (measured in
/// Word for Windows: with `w:tblpX` 1 inch from the margin and cells of left 10 / right 2 pt,
/// the leftmost cell's text is 10 pt in from 144 in modes 14 and 15, with or without a 36 pt
/// indent or an 8 pt left border). A left-to-right one still moves out by its first cell's left
/// margin before Word 2013.
#[test]
fn a_floating_right_to_left_table_has_its_edge_at_its_offset() {
    crate::test_fonts();
    use wordcraft_doc::para::Anchor;
    use wordcraft_doc::props::TableFloat;
    let left_edge = |mode: u32, rtl: bool, indent: Option<f32>, border: bool| {
        let mut t = Table::new(1, 2, 300.0);
        t.props.fixed = true;
        t.props.bidi_visual = rtl;
        t.props.indent = indent;
        t.props.cell_margins = Some([0.0, 10.0, 0.0, 2.0]);
        if border {
            t.props.borders = Some(Borders { left: Some(Border::single(8.0)), ..Default::default() });
        }
        t.props.float = Some(TableFloat { h_rel: Anchor::Margin, v_rel: Anchor::Paragraph, x: 72.0, ..Default::default() });
        for c in &mut t.rows[0].cells {
            c.blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Cell", Default::default()))];
        }
        let mut d = Document::from_text("Below");
        d.settings.compat_mode = mode;
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
        lay(&d).pages[0]
            .items
            .iter()
            .filter_map(|i| match i {
                Placed::Cell { rect, .. } => Some(rect.x),
                _ => None,
            })
            .fold(f32::INFINITY, f32::min)
    };
    let offset = 72.0 + 72.0;
    for mode in [14, 15] {
        for indent in [None, Some(36.0)] {
            for border in [false, true] {
                let x = left_edge(mode, true, indent, border);
                assert!((x - offset).abs() < 0.01, "mode {mode}, indent {indent:?}, border {border}: {x}");
            }
        }
    }
    assert!((left_edge(14, false, None, false) - (offset - 10.0)).abs() < 0.01, "left to right, mode 14");
}

/// From Word 2013 a table moves in by half its first cell's left border, and a first row's
/// `w:tblPrEx` border is that border (measured in Word for Windows): with an 8 pt table border and
/// a 2 pt exception the first cell's text is at 78.38, 1 pt in; without the exception at 81.38.
/// The same inline and floating, and for every row.
#[test]
fn a_first_rows_exception_border_is_the_half_border_a_table_moves_in_by() {
    crate::test_fonts();
    use wordcraft_doc::para::Anchor;
    use wordcraft_doc::props::TableFloat;
    let text_x = |float: bool, exception: bool| {
        let mut t = Table::new(2, 2, 300.0);
        t.props.fixed = true;
        t.props.style = None;
        t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
        t.props.borders = Some(Borders { left: Some(Border::single(8.0)), ..Default::default() });
        if float {
            t.props.float = Some(TableFloat { h_rel: Anchor::Margin, v_rel: Anchor::Paragraph, ..Default::default() });
        }
        if exception {
            t.rows[0].props.exceptions = Some(Box::new(wordcraft_doc::props::TableProps {
                borders: Some(Borders { left: Some(Border::single(2.0)), ..Default::default() }),
                ..Default::default()
            }));
        }
        for r in &mut t.rows {
            for c in &mut r.cells {
                c.blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Cell", Default::default()))];
            }
        }
        let mut d = Document::from_text("Below");
        d.settings.compat_mode = 15;
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
        let l = lay(&d);
        let at = |row: u32| {
            l.pages[0]
                .items
                .iter()
                .find_map(|i| match i {
                    Placed::Lines { path, x, .. } if path.0 == [0, row, 0, 0] => Some(*x),
                    _ => None,
                })
                .expect("the first cell's text")
        };
        (at(0), at(1))
    };
    for float in [false, true] {
        for (exception, want) in [(false, 72.0 + 4.0 + 5.4), (true, 72.0 + 1.0 + 5.4)] {
            let (first, second) = text_x(float, exception);
            assert!((first - want).abs() < 0.01, "float {float}, exception {exception}: {first}");
            assert!((second - want).abs() < 0.01, "float {float}, exception {exception}, row 2: {second}");
        }
    }
}
