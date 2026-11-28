//! A table or row with spacing between cells set to 0 (`w:tblCellSpacing w:w="0"`, common in
//! tables pasted from web pages) separates its cells like any other spacing: each cell draws its
//! own four borders, each taking its room. Measured in Microsoft 365 Word (2026-11) with 2
//! columns of 150 pt, one 12 pt exact line per cell, no space before or after, the same single
//! border on all four sides of every cell; the pitch is the distance between row tops.
use crate::*;
use wordcraft_doc::props::{Border, Borders, LineSpacing};
use wordcraft_doc::{Block, Pos, Table, para_block};

const ROWS: usize = 24;

#[derive(Clone, Copy)]
enum Spacing {
    None,
    Table(f32),
    Rows(f32),
}

fn para(text: &str) -> Paragraph {
    let chr = CharProps { font: Some("Arial".into()), size: Some(10.0), ..Default::default() };
    let mut p = Paragraph::with_text(text, chr.clone());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Exactly(12.0));
    p.mark = chr;
    p
}

fn doc(spacing: Spacing, border: f32) -> Document {
    let mut d = Document::new();
    let mut t = Table::new(ROWS, 2, 300.0);
    t.props.style = None;
    t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
    if let Spacing::Table(w) = spacing {
        t.props.cell_spacing = Some(w);
    }
    for (ri, row) in t.rows.iter_mut().enumerate() {
        if let Spacing::Rows(w) = spacing {
            row.props.cell_spacing = Some(w);
        }
        for (ci, cell) in row.cells.iter_mut().enumerate() {
            let b = Border::single(border);
            cell.props.borders = Some(Borders { top: Some(b), bottom: Some(b), left: Some(b), right: Some(b), between: None, inside_v: None });
            cell.blocks = vec![para_block(para(&format!("R{ri}C{ci}")))];
        }
    }
    d.body = vec![std::sync::Arc::new(Block::Table(t)), para_block(para("After"))];
    d
}

/// The row pitch (row 11's top less row 1's, over 10) and the first cell's text x.
fn geo(spacing: Spacing, border: f32) -> (f32, f32) {
    crate::test_fonts();
    let l = layout(&doc(spacing, border), &mut LayoutCache::new(), &LayoutOptions::default());
    let cell = |r: u32| l.caret(&Pos { story: StoryRef::Body, path: Path(vec![0, r, 0, 0]), off: 0 }).unwrap();
    ((cell(11).top - cell(1).top) / 10.0, cell(0).x)
}

#[test]
fn row_pitch_matches_word() {
    let cases = [
        ("no spacing, 0.75 pt", Spacing::None, 0.75, 12.75),
        ("table spacing 0, 0.75 pt", Spacing::Table(0.0), 0.75, 13.5),
        ("row spacing 0, 3 pt", Spacing::Rows(0.0), 3.0, 18.0),
        ("no spacing, 3 pt", Spacing::None, 3.0, 15.0),
        ("spacing 1 pt, 0.75 pt", Spacing::Table(1.0), 0.75, 15.5),
    ];
    for (name, spacing, border, word) in cases {
        let (pitch, _) = geo(spacing, border);
        assert!((pitch - word).abs() <= 0.02, "{name}: row pitch {pitch} (Word {word})");
    }
}

#[test]
fn spacing_zero_moves_text_right_by_half_the_left_border() {
    let (_, collapsed) = geo(Spacing::None, 0.75);
    let (_, spaced) = geo(Spacing::Table(0.0), 0.75);
    let dx = spaced - collapsed;
    assert!((dx - 0.375).abs() <= 0.05, "text moved {dx} (Word +0.36)");
}
