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

/// The row pitch of a 4-row table whose cells have top and bottom margins `(top, bottom)`, a
/// single bottom border `bottom_border` points wide (none at 0) and an at-least height `at_least`.
fn row_pitch(at_least: Option<f32>, (top, bottom): (f32, f32), bottom_border: f32) -> f32 {
    use wordcraft_doc::props::HeightRule;
    let mut d = Document::new();
    let mut t = Table::new(4, 1, 300.0);
    t.props.style = None;
    t.props.borders = None;
    for row in &mut t.rows {
        row.props.height = at_least;
        row.props.height_rule = HeightRule::AtLeast;
        let cell = &mut row.cells[0];
        cell.props.margins = Some([top, 5.4, bottom, 5.4]);
        let b = (bottom_border > 0.0).then(|| border(BorderStyle::Single, bottom_border));
        cell.props.borders = Some(Borders { bottom: b.or(Some(Border::default())), ..Default::default() });
        let mut p = Paragraph::with_text("Cell", CharProps { font: Some("Arial".into()), size: Some(10.0), ..Default::default() });
        p.props.line_spacing = Some(LineSpacing::Exactly(12.0));
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(0.0);
        cell.blocks = vec![wordcraft_doc::para_block(p)];
    }
    d.body = vec![Arc::new(Block::Table(t))];
    let l = lay(&d);
    let cells: Vec<f32> = l.pages[0].items.iter().filter_map(|it| if let Placed::Cell { rect, .. } = it { Some(rect.y) } else { None }).collect();
    assert_eq!(cells.len(), 4, "cells {cells:?}");
    cells[2] - cells[1]
}

/// Word for Windows (compatibility modes 11 and 15 alike), single-column tables of identical
/// rows: a row is its content (or its at-least height) plus the wider of its top margin and the
/// border above it, plus its bottom margin. The top margin absorbs the border.
#[test]
fn top_margin_absorbs_the_border_above() {
    let base = row_pitch(None, (0.0, 0.0), 0.0);
    for ((top, bottom), b, extra) in [
        ((0.0, 0.0), 0.5, 0.5),
        ((0.85, 0.0), 0.5, 0.85),
        ((0.85, 0.0), 0.0, 0.85),
        ((0.0, 5.0), 3.0, 8.0),
        ((5.0, 0.0), 3.0, 5.0),
        ((1.0, 1.0), 3.0, 4.0),
    ] {
        let p = row_pitch(None, (top, bottom), b);
        assert!(close(p - base, extra), "margins {top}/{bottom}, border {b}: pitch {p}, base {base}");
    }
    for (h, (top, bottom), b, pitch) in [
        (30.0, (0.0, 5.0), 3.0, 38.0),
        (30.0, (5.0, 0.0), 3.0, 35.0),
        (30.0, (1.0, 1.0), 3.0, 34.0),
        (30.0, (5.0, 5.0), 3.0, 40.0),
        (15.0, (0.0, 0.0), 3.0, 18.0),
    ] {
        let p = row_pitch(Some(h), (top, bottom), b);
        assert!(close(p, pitch), "at least {h}, margins {top}/{bottom}, border {b}: pitch {p}");
    }
}
