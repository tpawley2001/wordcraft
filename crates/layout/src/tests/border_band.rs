//! A cell's text sits below its top border's drawn width. Word draws a double border as line, gap,
//! line, each `width` thick (measured in Word's PDF of a real form: `double` sz 6 = 0.75 pt +
//! 0.75 pt + 0.75 pt = 2.25 pt), so the text clears 3 x width; a single border clears its width.

use super::lay;
use crate::{Arc, Block, Document, Placed};
use wordcraft_doc::props::{Border, BorderStyle, Borders, LineSpacing};
use wordcraft_doc::{CharProps, Paragraph, Table};

/// A table of `rows` one-line rows, cell margins 0, every edge `edge`; returns the offset of each
/// row's first text line below its cell's top.
fn text_offsets(edge: Border, rows: usize) -> Vec<f32> {
    let mut d = Document::new();
    let mut t = Table::new(rows, 1, 300.0);
    t.props.style = None;
    let e = Some(edge);
    t.props.borders = Some(Borders { top: e, bottom: e, left: e, right: e, between: e, inside_v: e });
    for row in &mut t.rows {
        row.cells[0].props.margins = Some([0.0, 5.4, 0.0, 5.4]);
        let mut p = Paragraph::with_text("Cell", CharProps { font: Some("Arial".into()), size: Some(9.0), ..Default::default() });
        p.props.line_spacing = Some(LineSpacing::Exactly(12.0));
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(0.0);
        row.cells[0].blocks = vec![wordcraft_doc::para_block(p)];
    }
    d.body = vec![Arc::new(Block::Table(t))];
    let l = lay(&d);
    let pg = &l.pages[0];
    let cells: Vec<f32> = pg.items.iter().filter_map(|it| if let Placed::Cell { rect, .. } = it { Some(rect.y) } else { None }).collect();
    let lines: Vec<f32> = pg.items.iter().filter_map(|it| if let Placed::Lines { y, .. } = it { Some(*y) } else { None }).collect();
    assert_eq!((cells.len(), lines.len()), (rows, rows), "cells {cells:?} lines {lines:?}");
    cells.iter().zip(&lines).map(|(c, y)| y - c).collect()
}

fn border(style: BorderStyle, width: f32) -> Border {
    Border { style, width, color: None, space: 0.0 }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn single_top_border_clears_its_width() {
    for w in [0.5, 0.75, 2.25] {
        let off = text_offsets(border(BorderStyle::Single, w), 1);
        assert!(close(off[0], w), "single {w}: {off:?}");
    }
}

#[test]
fn double_top_border_clears_line_gap_line() {
    for (w, band) in [(0.5, 1.5), (0.75, 2.25), (1.5, 4.5)] {
        let off = text_offsets(border(BorderStyle::Double, w), 1);
        assert!(close(off[0], band), "double {w}: expected {band}, got {off:?}");
    }
}

#[test]
fn double_inside_edge_clears_line_gap_line_in_later_rows() {
    let off = text_offsets(border(BorderStyle::Double, 0.75), 3);
    for (i, o) in off.iter().enumerate() {
        assert!(close(*o, 2.25), "row {i}: {off:?}");
    }
}

#[test]
fn double_border_rows_are_taller_by_the_gap_and_second_line() {
    // Row pitch: each row's text starts 1.5 pt (two extra line widths) further down than with a
    // single 0.75 pt border.
    let pitch = |style| {
        let mut d = text_offsets(border(style, 0.75), 1);
        d.pop().unwrap_or_default()
    };
    assert!(close(pitch(BorderStyle::Double) - pitch(BorderStyle::Single), 1.5));
}

/// Each row's (text offset below its cell top, cell height) for a 3-row table with every edge
/// `edge` (or no borders), laid out in `compat_mode`.
fn rows_in_mode(edge: Option<Border>, compat_mode: u32) -> Vec<(f32, f32)> {
    let mut d = Document::new();
    d.settings.compat_mode = compat_mode;
    let mut t = Table::new(3, 1, 300.0);
    t.props.style = None;
    t.props.borders = Some(Borders { top: edge, bottom: edge, left: edge, right: edge, between: edge, inside_v: edge });
    for row in &mut t.rows {
        row.cells[0].props.margins = Some([0.0, 5.4, 0.0, 5.4]);
        let mut p = Paragraph::with_text("Cell", CharProps { font: Some("Arial".into()), size: Some(8.0), ..Default::default() });
        p.props.line_spacing = Some(LineSpacing::Exactly(12.0));
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(0.0);
        row.cells[0].blocks = vec![wordcraft_doc::para_block(p)];
    }
    d.body = vec![Arc::new(Block::Table(t))];
    let l = lay(&d);
    let pg = &l.pages[0];
    let cells: Vec<(f32, f32)> =
        pg.items.iter().filter_map(|it| if let Placed::Cell { rect, .. } = it { Some((rect.y, rect.h)) } else { None }).collect();
    let lines: Vec<f32> = pg.items.iter().filter_map(|it| if let Placed::Lines { y, .. } = it { Some(*y) } else { None }).collect();
    assert_eq!((cells.len(), lines.len()), (3, 3), "cells {cells:?} lines {lines:?}");
    cells.iter().zip(&lines).map(|((cy, ch), y)| (y - cy, *ch)).collect()
}

/// Word 2003 layout (compatibility mode 11, every .doc): a 0.5 pt cell border sits inside the
/// cell's margin, so ruled rows are as tall as unruled ones and the text doesn't move (Word's PDF
/// of a Word 97-2003 report with 0.5 pt ruled cells); from mode 12 the border adds its width.
#[test]
fn mode_11_cell_borders_take_no_room() {
    let ruled = Some(border(BorderStyle::Single, 0.5));
    let (plain, old) = (rows_in_mode(None, 11), rows_in_mode(ruled, 11));
    for (i, (p, o)) in plain.iter().zip(&old).enumerate() {
        assert!(close(p.0, o.0) && close(p.1, o.1), "mode 11 row {i}: plain {plain:?} ruled {old:?}");
    }
    let (plain, new) = (rows_in_mode(None, 15), rows_in_mode(ruled, 15));
    for (i, (p, n)) in plain.iter().zip(&new).enumerate() {
        assert!(n.0 > p.0 && n.1 > p.1, "mode 15 row {i}: plain {plain:?} ruled {new:?}");
    }
}
