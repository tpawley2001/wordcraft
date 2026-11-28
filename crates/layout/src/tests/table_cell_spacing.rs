//! Table cell spacing (`TableProps::cell_spacing`, `w:tblCellSpacing`, ECMA-376 §17.4.43-17.4.45).
//! Measured in Microsoft 365 Word's PDFs (16.0.20625, 2026-11-23) of small documents: "Before", a
//! fixed 2-column x 6-row table of 150 pt cells with cell margins 0 top/bottom and 5.4 pt
//! left/right, one line per cell, "After". With spacing `w`, every gap is 2w (table edge to cell
//! and cell to cell), and each cell draws its own four borders, each taking its room.
//! Deltas are against the same table with no spacing and no borders.
use crate::*;
use wordcraft_doc::props::{Border, Borders, LineSpacing};
use wordcraft_doc::{Block, Pos, Table, para_block};

const TOL: f32 = 0.3;

fn chr() -> CharProps {
    CharProps { font: Some("Arial".into()), size: Some(10.0), ..Default::default() }
}

fn para(text: &str) -> Paragraph {
    let mut p = Paragraph::with_text(text, chr());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    p.mark = chr();
    p
}

/// The fixture with spacing `w` (points; 0 = none) and all six borders single `b` pt (0 = none).
fn doc(w: f32, b: f32) -> Document {
    let mut d = Document::new();
    let mut t = Table::new(6, 2, 300.0);
    t.props.style = None;
    t.props.fixed = true;
    t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
    if w > 0.0 {
        t.props.cell_spacing = Some(w);
    }
    if b > 0.0 {
        t.props.borders = Some(Borders::all(Border::single(b)));
    }
    for (ri, row) in t.rows.iter_mut().enumerate() {
        for (ci, cell) in row.cells.iter_mut().enumerate() {
            cell.blocks = vec![para_block(para(&format!("R{ri}C{ci}")))];
        }
    }
    d.body = vec![para_block(para("Before")), std::sync::Arc::new(Block::Table(t)), para_block(para("After"))];
    d
}

struct Geo {
    pitch: f32,
    first: f32,
    after: f32,
    x0: f32,
    x1: f32,
    rules: usize,
}

fn geo(w: f32, b: f32) -> Geo {
    crate::test_fonts();
    let l = layout(&doc(w, b), &mut LayoutCache::new(), &LayoutOptions::default());
    let cell = |r: u32, c: u32| l.caret(&Pos { story: StoryRef::Body, path: Path(vec![1, r, c, 0]), off: 0 }).unwrap();
    let before = l.caret(&Pos::body(0, 0)).unwrap().top;
    let rules = l.pages[0].items.iter().filter(|it| matches!(it, Placed::Rule { .. })).count();
    Geo {
        pitch: cell(1, 0).top - cell(0, 0).top,
        first: cell(0, 0).top - before,
        after: l.caret(&Pos::body(2, 0)).unwrap().top - before,
        x0: cell(0, 0).x,
        x1: cell(0, 1).x,
        rules,
    }
}

/// (w, border, pitch delta, first-row delta, After delta, cell 1 x delta, cell 2 x delta), from Word.
const WORD: [(f32, f32, f32, f32, f32, f32, f32); 5] = [
    (0.0, 0.5, 0.5, 0.5, 3.5, 0.0, 0.0),
    (0.75, 0.0, 1.5, 1.5, 10.5, 1.5, 3.0),
    (3.0, 0.0, 6.0, 6.0, 42.0, 6.0, 12.0),
    (3.0, 0.5, 7.0, 7.0, 49.0, 6.5, 12.5),
    (3.0, 1.5, 9.0, 9.0, 63.0, 7.5, 13.5),
];

#[test]
fn spacing_between_cells_matches_word() {
    let base = geo(0.0, 0.0);
    for (w, b, pitch, first, after, x0, x1) in WORD {
        let g = geo(w, b);
        let got = [g.pitch - base.pitch, g.first - base.first, g.after - base.after, g.x0 - base.x0, g.x1 - base.x1];
        let want = [pitch, first, after, x0, x1];
        for (i, name) in ["row pitch", "first row", "After", "cell 1 x", "cell 2 x"].iter().enumerate() {
            assert!((got[i] - want[i]).abs() <= TOL, "w {w} borders {b}: {name} delta {} (Word {})", got[i], want[i]);
        }
    }
}

#[test]
fn with_spacing_every_cell_draws_its_own_box() {
    // 12 cells x 4 sides, plus the table's 4 outer borders.
    let g = geo(3.0, 0.5);
    assert!(g.rules >= 12 * 4 + 4, "{} rules placed", g.rules);
}

#[test]
fn spacing_zero_still_separates_the_cells() {
    // Set to 0, spacing still gives every cell its own borders (Word 365, 2026-11, measured in
    // `cell_spacing_zero`): the table grows by the extra border bands.
    let a = geo(0.0, 0.5);
    let mut d = doc(0.0, 0.5);
    if let Block::Table(t) = std::sync::Arc::make_mut(&mut d.body[1]) {
        t.props.cell_spacing = Some(0.0);
    }
    crate::test_fonts();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let after = l.caret(&Pos::body(2, 0)).unwrap().top - l.caret(&Pos::body(0, 0)).unwrap().top;
    assert!(after > a.after + 1.0, "spacing 0 kept the collapsed borders: After at {after} vs {}", a.after);
}
