//! `w:adjustLineHeightInTable` (ECMA-376 Part 1 §17.15.3.1) on a page with a line grid: a table of
//! one-line rows steps by the cell text's own line height without it and by at least the grid's
//! line pitch with it, while the body lines around the table keep the grid either way (Microsoft
//! 365 Word, 24 pt pitch, ten one-line rows, cell top and bottom margins 0). Assertions are
//! relations, not Word's values: the test fonts aren't Word's.

#[allow(unused_imports)]
use crate::*;
use wordcraft_doc::Table;
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::section::{DocGrid, DocGridType};

const PITCH: f32 = 24.0;
const ROWS: usize = 10;

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// "Before", a one-column table of ten one-line rows, "After", on a 24 pt line grid.
fn rows_on_grid(adjust: bool) -> Document {
    let mut d = Document::from_text("Before\nAfter");
    d.last_section.doc_grid = Some(DocGrid { kind: DocGridType::Lines, line_pitch: PITCH, char_space: 0 });
    d.settings.adjust_line_height_in_table = adjust;
    let mut t = Table::new(ROWS, 1, 300.0);
    t.props.cell_margins = Some([0.0; 4]);
    for (i, row) in t.rows.iter_mut().enumerate() {
        row.cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(&format!("Row {i}"), Default::default()))];
    }
    d.body.insert(1, Arc::new(Block::Table(t)));
    for b in d.body.iter_mut() {
        if let Block::Para(p) = Arc::make_mut(b) {
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
        }
    }
    d
}

/// (baselines of the cell lines on the page, in order; heights of the body's own lines).
fn measure(l: &DocLayout) -> (Vec<f32>, Vec<f32>) {
    let (mut cells, mut body) = (Vec::new(), Vec::new());
    for it in &l.pages[0].items {
        if let Placed::Lines { story: StoryRef::Body, path, para, l0, l1, y, .. } = it {
            for line in &para.lines[*l0..*l1] {
                if path.0.len() > 1 {
                    cells.push(y + line.baseline);
                } else {
                    body.push(line.height);
                }
            }
        }
    }
    cells.sort_by(f32::total_cmp);
    (cells, body)
}

#[test]
fn table_rows_take_the_grid_pitch_only_with_adjust_line_height_in_table() {
    crate::test_fonts();
    let (off_cells, off_body) = measure(&lay(&rows_on_grid(false)));
    let (on_cells, on_body) = measure(&lay(&rows_on_grid(true)));
    assert_eq!((off_cells.len(), on_cells.len()), (ROWS, ROWS), "one line per row");
    let steps = |b: &[f32]| b.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>();
    let (off, on) = (steps(&off_cells), steps(&on_cells));
    assert!(off.iter().all(|s| *s > 0.0 && *s < PITCH), "without the option rows step by their own line: {off:?}");
    assert!(on.iter().all(|s| *s >= PITCH - 0.01), "with it each row takes at least the pitch: {on:?}");
    // The body lines around the table snap to the grid either way.
    assert_eq!(off_body.len(), 2);
    assert_eq!(off_body, on_body, "body lines unchanged");
    assert!(off_body.iter().all(|h| (h / PITCH - (h / PITCH).round()).abs() < 1e-3 && *h >= PITCH), "{off_body:?}");
}
