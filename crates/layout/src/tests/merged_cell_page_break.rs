//! A vertically merged cell whose rows run onto the next page (#7932). Word draws the cell's text
//! once, on the page where the merge starts, and aligns it (centre, bottom) in the part of the
//! merge that is on that page; turned (bottom-to-top) text runs along that part from its bottom
//! edge. The parts on later pages stay empty. Measured in Microsoft 365 Word 16.0.20625 on six
//! synthetic DOCX files (a 2-column table of 60 rows, column 1 merged down all of them, its text
//! top/centre/bottom aligned, horizontal or bottom-to-top): with A4 and 1-inch margins Word keeps
//! rows 0-25 on page 1 (cell top 97.0 pt, last row bottom 759.2 pt), centres two lines of
//! "MERGED LABEL" at 407.4-439.1 pt and bottom-aligns them to 759.2 pt; the turned text starts
//! at 759.2 pt on page 1 in every case. These tests rebuild the same shape with the test font and
//! check positions against this layout's own rows.

use super::*;
use wordcraft_doc::props::{VAlign, VMerge};

const LABEL: &str = "MERGED LABEL";
const COL1: f32 = 75.0;
const COL2: f32 = 300.0;
const SIDE: f32 = 5.4;

fn chr() -> wordcraft_doc::CharProps {
    wordcraft_doc::CharProps { font: Some("Times New Roman".into()), size: Some(12.0), ..Default::default() }
}

fn para(text: &str) -> wordcraft_doc::Paragraph {
    let mut p = wordcraft_doc::Paragraph::with_text(text, chr());
    p.mark = chr();
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(wordcraft_doc::props::LineSpacing::Multiple(1.0));
    p
}

/// "before", a table of `rows` rows whose first column is one cell merged down all of them
/// (holding [`LABEL`], aligned `valign`, running `turn`), and "after".
fn merged_doc(rows: usize, valign: VAlign, turn: TextDirection) -> Document {
    let mut d = Document::new();
    let mut t = Table::new(rows, 2, COL1 + COL2);
    t.props.style = None;
    t.props.width = Some(COL1 + COL2);
    t.props.cell_margins = Some([0.0, SIDE, 0.0, SIDE]);
    t.grid = vec![COL1, COL2];
    for (ri, row) in t.rows.iter_mut().enumerate() {
        for (ci, cell) in row.cells.iter_mut().enumerate() {
            cell.props.width = Some(if ci == 0 { COL1 } else { COL2 });
            if ci == 0 {
                if ri == 0 {
                    cell.props.vmerge = VMerge::Restart;
                    cell.props.valign = Some(valign);
                    cell.props.text_direction = turn;
                    cell.blocks = vec![wordcraft_doc::para_block(para(LABEL))];
                } else {
                    cell.props.vmerge = VMerge::Continue;
                    cell.props.text_direction = turn;
                    cell.blocks = vec![wordcraft_doc::para_block(para(""))];
                }
            } else {
                cell.blocks = vec![wordcraft_doc::para_block(para(&format!("r{ri}")))];
            }
        }
    }
    d.body = vec![wordcraft_doc::para_block(para("before")), Arc::new(Block::Table(t)), wordcraft_doc::para_block(para("after"))];
    d
}

/// Where the label is drawn: (page, line start x, line start y, line extent across, turn) for
/// every placed run of its lines. Horizontal runs: (x, y) is the first line's top-left and the
/// extent is the lines' total height (downwards). Bottom-to-top runs: (x, y) is where the lines
/// start (they run up from y) and the extent is their total height to the right of x.
fn label_runs(l: &DocLayout) -> Vec<(usize, f32, f32, f32, TextDirection)> {
    fn walk(items: &[Placed], page: usize, out: &mut Vec<(usize, f32, f32, f32, TextDirection)>) {
        for it in items {
            match it {
                Placed::Lines { para, l0, l1, x, y, turn, .. } if para.text_len == LABEL.len() => {
                    let h: f32 = para.lines[*l0..*l1].iter().map(|ln| ln.height).sum();
                    out.push((page, *x, *y, h, *turn));
                }
                Placed::Clip { items, .. } => walk(items, page, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (pi, p) in l.pages.iter().enumerate() {
        walk(&p.items, pi, &mut out);
    }
    out
}

/// The part of the merge on page 1: the top of row 0 and the bottom of the last row there,
/// from column 2's cells.
fn first_page_part(l: &DocLayout) -> (f32, f32) {
    let cells: Vec<Rect> = l.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Placed::Cell { rect, cell: 1, covered: false, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    assert!(!cells.is_empty(), "column 2 has cells on page 1");
    let top = cells.iter().map(|r| r.y).fold(f32::INFINITY, f32::min);
    let bottom = cells.iter().map(|r| r.y + r.h).fold(f32::NEG_INFINITY, f32::max);
    (top, bottom)
}

/// The merged cell's left and right edges on page 1.
fn first_column(l: &DocLayout) -> (f32, f32) {
    let r = l.pages[0]
        .items
        .iter()
        .find_map(|i| match i {
            Placed::Cell { rect, cell: 0, row: 0, .. } => Some(*rect),
            _ => None,
        })
        .expect("the merged cell's box on page 1");
    (r.x, r.x + r.w)
}

struct Drawn {
    part: (f32, f32),
    column: (f32, f32),
    runs: Vec<(usize, f32, f32, f32, TextDirection)>,
}

fn drawn(rows: usize, valign: VAlign, turn: TextDirection) -> Drawn {
    crate::test_fonts();
    let l = lay(&merged_doc(rows, valign, turn));
    if rows > 40 {
        assert!(l.pages.len() >= 2, "the 60-row table crosses a page break: {} page(s)", l.pages.len());
    }
    Drawn { part: first_page_part(&l), column: first_column(&l), runs: label_runs(&l) }
}

/// The label's runs, all of which must be on page 1 (and there must be some).
fn on_first_page_only(d: &Drawn, what: &str) -> Vec<(f32, f32, f32)> {
    assert!(!d.runs.is_empty(), "{what}: the label is drawn somewhere (it was lost)");
    for r in &d.runs {
        assert_eq!(r.0, 0, "{what}: the label is drawn on page 1 only, found a run on page {}", r.0 + 1);
    }
    d.runs.iter().map(|r| (r.1, r.2, r.3)).collect()
}

/// Top and bottom of the horizontal label lines on page 1.
fn horizontal_extent(d: &Drawn, what: &str) -> (f32, f32) {
    let runs = on_first_page_only(d, what);
    for r in &d.runs {
        assert_eq!(r.4, TextDirection::Horizontal, "{what}: horizontal lines");
    }
    let top = runs.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
    let bottom = runs.iter().map(|r| r.1 + r.2).fold(f32::NEG_INFINITY, f32::max);
    assert!(top >= d.part.0 - 0.5 && bottom <= d.part.1 + 0.5, "{what}: label {top}..{bottom} inside the page-1 part {:?}", d.part);
    (top, bottom)
}

const ROWS: usize = 60;

#[test]
fn top_aligned_merge_across_pages_starts_at_its_top() {
    let d = drawn(ROWS, VAlign::Top, TextDirection::Horizontal);
    let (top, _) = horizontal_extent(&d, "top");
    assert!((top - d.part.0).abs() <= 1.0, "top: label top {top}, cell top {}", d.part.0);
}

#[test]
fn centred_merge_across_pages_centres_in_its_first_page_part() {
    let d = drawn(ROWS, VAlign::Center, TextDirection::Horizontal);
    let (top, bottom) = horizontal_extent(&d, "center");
    let above = top - d.part.0;
    let below = d.part.1 - bottom;
    assert!((above - below).abs() <= 1.0, "center: {above} pt above the label, {below} pt below it in the page-1 part {:?}", d.part);
}

#[test]
fn bottom_aligned_merge_across_pages_ends_at_its_first_page_part_bottom() {
    let d = drawn(ROWS, VAlign::Bottom, TextDirection::Horizontal);
    let (_, bottom) = horizontal_extent(&d, "bottom");
    assert!((d.part.1 - bottom).abs() <= 1.0, "bottom: label ends at {bottom}, page-1 part ends at {}", d.part.1);
}

/// Where a bottom-to-top label starts (y) and how far across the cell it sits (x0, x1).
fn turned_run(valign: VAlign) -> (Drawn, f32, f32, f32) {
    let what = format!("btLr {valign:?}");
    let d = drawn(ROWS, valign, TextDirection::Up);
    let runs = on_first_page_only(&d, &what);
    for r in &d.runs {
        assert_eq!(r.4, TextDirection::Up, "{what}: the lines run bottom to top");
    }
    let start = runs.iter().map(|r| r.1).fold(f32::NEG_INFINITY, f32::max);
    let x0 = runs.iter().map(|r| r.0).fold(f32::INFINITY, f32::min);
    let x1 = runs.iter().map(|r| r.0 + r.2).fold(f32::NEG_INFINITY, f32::max);
    assert!(start <= d.part.1 + 0.5, "{what}: the run starts at {start}, below the page-1 part's bottom {}", d.part.1);
    assert!(start >= d.part.1 - 6.0, "{what}: the run starts at {start}, not at the page-1 part's bottom {}", d.part.1);
    assert!(start > d.part.0, "{what}: the run starts inside the part {:?}", d.part);
    (d, start, x0, x1)
}

#[test]
fn turned_merge_across_pages_runs_from_its_first_page_part_bottom() {
    let (_, _, top_x0, _) = turned_run(VAlign::Top);
    let (d, _, mid_x0, mid_x1) = turned_run(VAlign::Center);
    let (_, _, bot_x0, _) = turned_run(VAlign::Bottom);
    assert!(top_x0 + 5.0 < mid_x0 && mid_x0 + 5.0 < bot_x0, "across the cell: top {top_x0} < center {mid_x0} < bottom {bot_x0}");
    let (left, right) = (d.column.0 + SIDE, d.column.1 - SIDE);
    let (gap_l, gap_r) = (mid_x0 - left, right - mid_x1);
    assert!((gap_l - gap_r).abs() <= 1.5, "center: {gap_l} pt left of the run, {gap_r} pt right of it in {left}..{right}");
}

#[test]
fn a_merge_on_one_page_still_centres_in_its_full_height() {
    let d = drawn(10, VAlign::Center, TextDirection::Horizontal);
    let (top, bottom) = horizontal_extent(&d, "one page");
    let above = top - d.part.0;
    let below = d.part.1 - bottom;
    assert!(above > 20.0, "the label moved down from the top: {above} pt");
    assert!((above - below).abs() <= 1.0, "one page: {above} pt above the label, {below} pt below it in {:?}", d.part);
}
