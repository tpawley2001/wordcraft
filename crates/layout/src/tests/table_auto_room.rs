//! Table widths: a table sized by its columns takes them from its cells and is narrowed to the room
//! it has (from storytold/wordcraft#6606, which carries #1630; Word-measured by their authors).

use super::*;

/// Preferred cell widths wider than the page (a template library writing 6000 and 24000 twips
/// on A4) are squeezed the way Word does: each column gets its longest word, and the room left
/// is shared in proportion to how far each preferred width exceeds that. On a label column and a
/// text column Word gives the label column 116 pt where a plain proportional split gives 94.
#[test]
fn preferred_widths_wider_than_the_page_are_squeezed_like_word() {
    let text = |s: &str| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(s, Default::default()));
    let mut t = Table::new(2, 2, 468.0);
    t.grid = vec![300.0, 1200.0];
    for r in &mut t.rows {
        r.cells[0].props.width = Some(300.0);
        r.cells[1].props.width = Some(1200.0);
    }
    t.rows[0].cells[0].blocks = vec![text("Territorial limits")];
    t.rows[0].cells[1].blocks = vec![text(&"Running text that wraps over several lines in the wide column. ".repeat(3))];
    t.rows[1].cells[0].blocks = vec![text("Operations")];
    t.rows[1].cells[1].blocks = vec![text("Open and specific")];
    let mut d = Document::from_text("After");
    d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
    let l = lay(&d);
    let (&[(sx, _, n)], &[(lx, _, _)]) = (&para_at(&l, &[0, 0, 0, 0])[..], &para_at(&l, &[0, 0, 1, 0])[..]) else { panic!("lines missing") };
    assert!(lx < 72.0 + 468.0, "the table runs past the margin: second column at {lx}");
    let label_w = lx - sx;
    assert!((100.0..150.0).contains(&label_w), "the label column is {label_w} pt wide");
    assert_eq!(n, 1, "the label wraps over {n} lines");
}

/// A table that sets its own width keeps it even when it is wider than the text area (Word lets
/// it run into the margin and past the page): only a table whose width comes from its columns
/// is squeezed into the room.
#[test]
fn a_table_with_its_own_width_keeps_it_past_the_margin() {
    let text = |s: &str| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(s, Default::default()));
    let second_column_x = |own_width: Option<f32>| {
        let mut t = Table::new(1, 2, 468.0);
        t.grid = vec![200.0, 350.0];
        t.props.width = own_width;
        for (c, w) in t.rows[0].cells.iter_mut().zip([200.0, 350.0]) {
            c.props.width = Some(w);
            c.blocks = vec![text("Cell")];
        }
        let mut d = Document::from_text("After");
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
        let [(x, _, _)] = para_at(&lay(&d), &[0, 0, 1, 0])[..] else { panic!("second cell missing") };
        x - 72.0
    };
    let kept = second_column_x(Some(550.0));
    assert!((kept - 200.0).abs() < 8.0, "own width kept: second column at {kept}");
    let squeezed = second_column_x(None);
    assert!(squeezed < 190.0, "columns alone are squeezed into the 468 pt: second column at {squeezed}");
}

/// When no cell asks for a width, Word sizes the columns by their content and ignores the grid
/// (generators write a placeholder one); a table with a width of its own is then stretched to
/// it, every column in proportion to its widest line.
#[test]
fn without_cell_widths_columns_follow_their_content_whatever_the_grid() {
    let text = |s: &str| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(s, Default::default()));
    let widths = |own_pct: Option<f32>, grid: Vec<f32>| {
        let mut t = Table::new(1, 3, 468.0);
        t.grid = grid;
        t.props.width = None;
        t.props.width_pct = own_pct;
        for (c, s) in t.rows[0].cells.iter_mut().zip(["a", "bb bb bb", "ccc"]) {
            c.props.width = None;
            c.blocks = vec![text(s)];
        }
        let mut d = Document::from_text("After");
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
        let l = lay(&d);
        let xs: Vec<f32> = (0..3).map(|i| para_at(&l, &[0, 0, i, 0])[0].0).collect();
        [xs[1] - xs[0], xs[2] - xs[1]]
    };
    // A placeholder grid of equal 5 pt columns, or one favouring the first column: the same widths.
    let placeholder = widths(Some(100.0), vec![5.0, 5.0, 5.0]);
    let skewed = widths(Some(100.0), vec![300.0, 50.0, 100.0]);
    assert!((placeholder[0] - skewed[0]).abs() < 0.5 && (placeholder[1] - skewed[1]).abs() < 0.5, "{placeholder:?} vs {skewed:?}");
    // Stretched to the full width in proportion to the content: the middle column is the widest.
    assert!(placeholder[1] > placeholder[0] * 1.5, "{placeholder:?}");
    // Without a width of its own the table stays as narrow as its content.
    let narrow = widths(None, vec![300.0, 50.0, 100.0]);
    assert!(narrow[0] < placeholder[0] / 2.0, "{narrow:?} vs {placeholder:?}");
}

/// The edges of a two-column table of one row (left, between the columns, right), from the left
/// margin. A width of 0 leaves the cell automatic; `set` changes the table before it is laid out.
fn two_column_edges(widths: [f32; 2], texts: [&str; 2], mode: u32, set: impl Fn(&mut Table)) -> [f32; 3] {
    let text = |s: &str| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(s, Default::default()));
    let mut t = Table::new(1, 2, 468.0);
    t.grid = widths.iter().map(|w| w.max(40.0)).collect();
    t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
    for ((c, w), s) in t.rows[0].cells.iter_mut().zip(widths).zip(texts) {
        c.props.width = (w > 0.0).then_some(w);
        c.blocks = vec![text(s)];
    }
    set(&mut t);
    let mut d = Document::from_text("After");
    d.settings.compat_mode = mode;
    d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
    let l = lay(&d);
    let (Some(a), Some(b)) = (cell_rect(&l, 0, 0, 0), cell_rect(&l, 0, 0, 1)) else { panic!("cells missing") };
    [a.x - 72.0, b.x - 72.0, b.right() - 72.0]
}

/// A table whose width comes from its columns (no `w:tblW` of its own) is narrowed to the room
/// it has, however little wider its cells make it (#6604). From Word 2013's layout on the room
/// is the text width less the table's indent and the outer halves of its outer borders; before
/// it the table starts its first cell's margin before the text and may run its last cell's
/// margin past it. Every column keeps its longest word and the rest is shared by how far each
/// preferred width exceeds it. Measured on Word with synthetic documents: a 100 pt and a 412 pt
/// cell in 481.9 pt of text come out 94.34 and 387.2 pt wide between 0.5 pt borders, 93.85 and
/// 385.04 between 3 pt ones, and 95.88 and 365.6 after a 20 pt indent.
#[test]
fn a_table_sized_by_its_columns_is_narrowed_to_the_room_it_has() {
    fn borders(width: f32) -> impl Fn(&mut Table) {
        move |t| t.props.borders = Some(Borders::all(Border::single(width)))
    }
    fn indent(by: f32) -> impl Fn(&mut Table) {
        move |t| {
            t.props.indent = Some(by);
            t.props.borders = Some(Borders::all(Border::single(0.5)));
        }
    }
    let both = ["ii", "ii"];
    // What a column of that one word needs: the word and the cell's margins.
    let [x0, x1, _] = two_column_edges([0.0, 0.0], both, 15, borders(0.5));
    let min = x1 - x0;
    assert!((14.0..30.0).contains(&min), "a short word's column is {min} pt wide");
    let first = |w: [f32; 2], room: f32| min + (room - 2.0 * min) * (w[0] - min) / (w[0] + w[1] - 2.0 * min);
    let close = |got: [f32; 3], want: [f32; 3], what: &str| {
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.02), "{what}: {got:?}, expected {want:?}");
    };
    // 5 pt wider than the 468 pt of text: the outer borders stand inside the margins.
    let w = [100.0, 373.0];
    close(two_column_edges(w, both, 15, borders(0.5)), [0.25, 0.25 + first(w, 467.5), 467.75], "5 pt wider");
    // As wide as the text: narrowed by the outer halves of its 3 pt borders.
    let w = [100.0, 368.0];
    close(two_column_edges(w, both, 15, borders(3.0)), [1.5, 1.5 + first(w, 465.0), 466.5], "3 pt borders");
    // Without borders the room is the text width, and 4 twips too many are taken off.
    let w = [100.0, 368.2];
    close(two_column_edges(w, both, 15, borders(0.0)), [0.0, first(w, 468.0), 468.0], "no borders");
    // An indent takes from the room, a negative one adds to it.
    let w = [100.0, 368.0];
    close(two_column_edges(w, both, 15, indent(20.0)), [20.25, 20.25 + first(w, 447.5), 467.75], "indent");
    close(two_column_edges([100.0, 387.5], both, 15, indent(-20.0)), [-19.75, 80.25, 467.75], "negative indent");
    // A centred table has no indent.
    let centred = |t: &mut Table| {
        indent(20.0)(t);
        t.props.align = Some(Align::Center);
    };
    close(two_column_edges([100.0, 373.0], both, 15, centred), [0.25, 0.25 + first([100.0, 373.0], 467.5), 467.75], "centred");
    // Before Word 2013's layout: both outer cell margins beyond the text are the table's too.
    close(two_column_edges([100.0, 378.8], both, 14, borders(0.5)), [-5.4, 94.6, 473.4], "before 2013, as wide as its room");
    let w = [100.0, 398.0];
    close(two_column_edges(w, both, 14, borders(0.5)), [-5.4, -5.4 + first(w, 478.8), 473.4], "before 2013, 30 pt wider");
    // A table with a width of its own keeps it.
    let own = |t: &mut Table| {
        borders(0.5)(t);
        t.props.width = Some(473.0);
    };
    close(two_column_edges([100.0, 373.0], both, 15, own), [0.25, 100.25, 473.25], "its own width");
}

/// A column narrower than its longest word grows to it, and a table whose width comes from its
/// columns grows with it while there is room: the other columns keep their widths (#6604).
/// Measured on Word: cells of 50 and 250 pt, the first holding an 85 pt word, come out 95.78 and
/// 250.01 pt wide; with a width of 300 pt for the table, 95.78 and 204.29.
#[test]
fn a_column_narrower_than_its_longest_word_widens_a_table_sized_by_its_columns() {
    let texts = ["Incomprehensibilities", "ii"];
    let [x0, x1, _] = two_column_edges([0.0, 0.0], texts, 15, |_| {});
    let word = x1 - x0;
    assert!(word > 60.0, "the long word's column is {word} pt wide");
    let [left, mid, right] = two_column_edges([50.0, 250.0], texts, 15, |_| {});
    assert!((mid - left - word).abs() < 0.02, "the first column is {} pt wide, its word needs {word}", mid - left);
    assert!((right - mid - 250.0).abs() < 0.02, "the second column is {} pt wide", right - mid);
    // With a width of its own the table keeps it and the other column gives the difference.
    let [left, mid, right] = two_column_edges([50.0, 250.0], texts, 15, |t| t.props.width = Some(300.0));
    assert!((mid - left - word).abs() < 0.02 && (right - left - 300.0).abs() < 0.02, "{left} {mid} {right}");
}

/// A table whose width comes from its columns takes them from its cells, whatever its saved
/// grid says (#6604): each column is as wide as the widest of the cells that occupy it alone,
/// what a cell over several columns lacks goes to the last of them, and an automatic cell asks
/// for nothing. Measured on Word over a grid of 40, 175 and 235 pt (the columns' widths, pt).
#[test]
fn a_table_sized_by_its_columns_takes_them_from_its_cells() {
    type Cells<'a> = &'a [(u32, Option<f32>)];
    let columns = |rows: &[Cells]| {
        let mut t = Table::new(rows.len(), 3, 450.0);
        t.grid = vec![40.0, 175.0, 235.0];
        for (row, cells) in t.rows.iter_mut().zip(rows) {
            row.cells.truncate(cells.len());
            for (cell, (span, width)) in row.cells.iter_mut().zip(cells.iter()) {
                cell.props.span = *span;
                cell.props.width = *width;
                cell.blocks = vec![wordcraft_doc::para_block(Paragraph::with_text("A", Default::default()))];
            }
        }
        let mut d = Document::from_text("After");
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
        let l = lay(&d);
        // The last row has a cell in every column.
        let widths: Vec<f32> = (0..3).filter_map(|c| cell_rect(&l, 0, rows.len() - 1, c)).map(|r| r.w).collect();
        assert_eq!(widths.len(), 3, "cells missing");
        widths
    };
    let close = |got: Vec<f32>, want: [f32; 3], what: &str| {
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.02), "{what}: {got:?}, expected {want:?}");
    };
    let plain: Cells = &[(1, Some(50.0)), (1, Some(60.0)), (1, Some(340.0))];
    let wider: Cells = &[(1, Some(60.0)), (1, Some(60.0)), (1, Some(340.0))];
    // Word: 50.06, 60.00 and 340.04 over the grid's 40, 175 and 235.
    close(columns(&[plain, plain]), [50.0, 60.0, 340.0], "the same total as the grid");
    // Word: 60.02, 60.00 and 340.04, both ways.
    close(columns(&[wider, wider]), [60.0, 60.0, 340.0], "another total than the grid");
    close(columns(&[wider, plain]), [60.0, 60.0, 340.0], "rows that disagree");
    // Word: 50.06, 60.00 and 340.04: a cell over two columns that fits them changes nothing,
    // and neither does an automatic cell.
    close(columns(&[&[(2, Some(50.0)), (1, Some(340.0))], plain]), [50.0, 60.0, 340.0], "a merged pair that fits");
    close(columns(&[&[(1, None), (1, Some(60.0)), (1, Some(340.0))], plain]), [50.0, 60.0, 340.0], "an automatic cell");
    // What a merged pair lacks goes to its last column (Word, squeezed into its room: 46.1,
    // 134.07 and 301.37 for a 200 pt pair over 50 and 60 pt beside 340).
    let narrow: Cells = &[(1, Some(50.0)), (1, Some(60.0)), (1, Some(200.0))];
    close(columns(&[&[(2, Some(200.0)), (1, Some(200.0))], narrow]), [50.0, 150.0, 200.0], "a merged pair wider than its columns");
}

/// Cells over several columns that overlap give the same columns in any order of the rows
/// (#6604): each is settled once the columns before its last one are, left to right by their
/// last columns. Measured on Word over a last row of single cells of 40 pt (the columns'
/// widths, pt).
#[test]
fn overlapping_merged_cells_give_the_same_columns_in_any_row_order() {
    type Cells<'a> = &'a [(u32, f32)];
    let columns = |rows: &[Cells]| {
        let mut t = Table::new(rows.len() + 1, 4, 160.0);
        for (row, cells) in t.rows.iter_mut().zip(rows) {
            row.cells.truncate(cells.len());
            for (cell, (span, width)) in row.cells.iter_mut().zip(cells.iter()) {
                cell.props.span = *span;
                cell.props.width = Some(*width);
            }
        }
        for cell in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
            cell.blocks = vec![wordcraft_doc::para_block(Paragraph::with_text("A", Default::default()))];
        }
        let mut d = Document::from_text("After");
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
        let l = lay(&d);
        let widths: Vec<f32> = (0..4).filter_map(|c| cell_rect(&l, 0, rows.len(), c)).map(|r| r.w).collect();
        assert_eq!(widths.len(), 4, "cells missing");
        widths
    };
    let close = |got: Vec<f32>, want: [f32; 4], what: &str| {
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.02), "{what}: {got:?}, expected {want:?}");
    };
    let first_two: Cells = &[(2, 150.0), (1, 40.0), (1, 40.0)];
    let middle_two: Cells = &[(1, 40.0), (2, 200.0), (1, 40.0)];
    let last_two: Cells = &[(1, 40.0), (1, 40.0), (2, 120.0)];
    let last_three: Cells = &[(1, 40.0), (3, 200.0)];
    let all: Cells = &[(4, 300.0)];
    // Word: 39.98, 110.07, 90.00 and 39.98, both ways.
    close(columns(&[first_two, middle_two, last_two]), [40.0, 110.0, 90.0, 40.0], "pairs, left to right");
    close(columns(&[last_two, middle_two, first_two]), [40.0, 110.0, 90.0, 40.0], "pairs, right to left");
    // Word: 39.98, 110.07, 39.96 and 50.04, both ways.
    close(columns(&[first_two, last_three]), [40.0, 110.0, 40.0, 50.0], "a pair, then three columns from inside it");
    close(columns(&[last_three, first_two]), [40.0, 110.0, 40.0, 50.0], "three columns, then a pair that ends inside them");
    // Word: 39.98, 40.08, 159.99 and 60.02, both ways: the cell over all four comes after the one
    // inside it, though it starts before it.
    close(columns(&[all, middle_two]), [40.0, 40.0, 160.0, 60.0], "the whole row, then a pair inside it");
    close(columns(&[middle_two, all]), [40.0, 40.0, 160.0, 60.0], "a pair, then the whole row over it");
}

/// A cell that gives no width is as wide as the table in it asks, and a table with no width of
/// its own asks for its cells' widths (#6604): not for its saved grid's, and not for more however
/// long its text; a column narrower than its longest word asks for the word. Measured on Word
/// with cells of 50, 60 and 200 pt: the cell around them is 321.43 pt wide over a grid of 450 pt,
/// over one of 75 pt and with three lines of text in the last cell (310 pt, the halves of the
/// table's outer lines and the cell's margins), and 367.15 pt with a word that makes the first
/// column 95.76 pt wide.
#[test]
fn a_cell_without_a_width_is_as_wide_as_the_table_in_it_asks_by_its_cells() {
    let text = |s: &str| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(s, Default::default()));
    let widths = |grid: [f32; 3], texts: [&str; 3]| {
        let mut inner = Table::new(1, 3, 310.0);
        inner.grid = grid.to_vec();
        for ((c, w), s) in inner.rows[0].cells.iter_mut().zip([50.0, 60.0, 200.0]).zip(texts) {
            c.props.width = Some(w);
            c.blocks = vec![text(s)];
        }
        let mut outer = Table::new(1, 1, 150.0);
        outer.rows[0].cells[0].props.width = None;
        outer.rows[0].cells[0].blocks = vec![Arc::new(Block::Table(inner)), text("")];
        let mut d = Document::from_text("After");
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(outer)).unwrap();
        let l = lay(&d);
        let cells = |depth: usize| -> Vec<f32> {
            l.pages[0]
                .items
                .iter()
                .filter_map(|i| if let Placed::Cell { rect, table, .. } = i { (table.0.len() == depth).then_some(rect.w) } else { None })
                .collect()
        };
        let (outer_cells, inner_cells) = (cells(1), cells(4));
        let ([outer_cell], [a, b, c]) = (&outer_cells[..], &inner_cells[..]) else { panic!("cells missing: {outer_cells:?} {inner_cells:?}") };
        (*outer_cell, [*a, *b, *c])
    };
    // The cell's margins (5.4 pt a side) and the halves of the nested table's outer lines.
    let around = 2.0 * 5.4 + 0.5;
    let long = "alpha bravo charlie delta echo foxtrot golf hotel india juliett kilo lima ".repeat(3);
    for (what, grid, last) in [
        ("a wider grid", [40.0, 175.0, 235.0], "A"),
        ("a narrower grid", [25.0, 25.0, 25.0], "A"),
        ("the cells' own grid", [50.0, 60.0, 200.0], "A"),
        ("long text", [50.0, 60.0, 200.0], long.trim_end()),
    ] {
        let (outer_cell, inner) = widths(grid, ["A", "A", last]);
        assert!(inner.iter().zip([50.0, 60.0, 200.0]).all(|(g, w)| (g - w).abs() < 0.02), "{what}: the nested columns are {inner:?}");
        assert!((outer_cell - 310.0 - around).abs() < 0.05, "{what}: the cell is {outer_cell} pt wide");
    }
    let (outer_cell, inner) = widths([40.0, 175.0, 235.0], ["WWWWWWWWWWWW", "A", "A"]);
    assert!(inner[0] > 60.0 && (inner[1] - 60.0).abs() < 0.02 && (inner[2] - 200.0).abs() < 0.02, "a long word: the nested columns are {inner:?}");
    assert!((outer_cell - inner.iter().sum::<f32>() - around).abs() < 0.05, "a long word: the cell is {outer_cell} pt wide around {inner:?}");
}

/// A cell that gives no width makes room for all the table in it takes: its indent beside its
/// columns too, and its columns whether their widths come from its cells or, where a column has
/// no cell with a width, from its grid (#6604). Measured on Word around cells of 50, 60 and 200
/// pt indented by 20 pt: the cell is 341.35 pt wide and the columns keep their widths. With a
/// first cell that gives no width the other two keep 60.00 and 199.97 pt (60.00 and 200.09 when
/// indented), and a word in the first makes it 95.76 pt wide in a cell of 367.15 pt; before,
/// the table was narrowed by its indent.
#[test]
fn a_cell_without_a_width_makes_room_for_the_indent_of_the_table_in_it() {
    let text = |s: &str| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(s, Default::default()));
    let widths = |first: Option<f32>, word: &str, indent: Option<f32>| {
        let mut inner = Table::new(1, 3, 310.0);
        inner.grid = vec![50.0, 60.0, 200.0];
        inner.props.indent = indent;
        for ((c, w), s) in inner.rows[0].cells.iter_mut().zip([first, Some(60.0), Some(200.0)]).zip([word, "A", "A"]) {
            c.props.width = w;
            c.blocks = vec![text(s)];
        }
        let mut outer = Table::new(1, 1, 150.0);
        outer.rows[0].cells[0].props.width = None;
        outer.rows[0].cells[0].blocks = vec![Arc::new(Block::Table(inner)), text("")];
        let mut d = Document::from_text("After");
        d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(outer)).unwrap();
        let l = lay(&d);
        let cells = |depth: usize| -> Vec<wordcraft_geom::Rect> {
            l.pages[0]
                .items
                .iter()
                .filter_map(|i| if let Placed::Cell { rect, table, .. } = i { (table.0.len() == depth).then_some(*rect) } else { None })
                .collect()
        };
        let (outer_cells, inner_cells) = (cells(1), cells(4));
        let ([outer_cell], [a, b, c]) = (&outer_cells[..], &inner_cells[..]) else { panic!("cells missing: {outer_cells:?} {inner_cells:?}") };
        (outer_cell.w, a.x - outer_cell.x, [a.w, b.w, c.w])
    };
    // The cell's margins (5.4 pt a side) and the halves of the nested table's outer lines.
    let around = 2.0 * 5.4 + 0.5;
    for (what, first, word, indent) in [
        ("cells' widths, indented", Some(50.0), "A", 20.0),
        ("a column without a cell width", None, "A", 0.0),
        ("a column without a cell width, indented", None, "A", 20.0),
        ("a long word in a column without a cell width", None, "WWWWWWWWWWWW", 0.0),
    ] {
        let (outer_cell, start, inner) = widths(first, word, (indent > 0.0).then_some(indent));
        assert!((inner[1] - 60.0).abs() < 0.02 && (inner[2] - 200.0).abs() < 0.02, "{what}: the nested columns are {inner:?}");
        assert!((start - 5.4 - indent).abs() < 0.3, "{what}: the nested table starts {start} pt into the cell");
        assert!((outer_cell - inner.iter().sum::<f32>() - indent - around).abs() < 0.05, "{what}: the cell is {outer_cell} pt wide around {inner:?}");
        if first.is_some() {
            assert!((inner[0] - 50.0).abs() < 0.02, "{what}: the nested columns are {inner:?}");
        }
    }
}

/// A nested table whose width comes from its columns is narrowed to the cell it is in and
/// doesn't widen that cell's column (#6604). Measured on Word: cells of 100 and 200 pt in a
/// column of 240.77 pt come out 75.74 and 153.75 pt wide, and the outer columns stay equal.
#[test]
fn a_nested_table_sized_by_its_columns_is_narrowed_to_its_cell() {
    let text = |s: &str| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(s, Default::default()));
    let mut inner = Table::new(1, 2, 300.0);
    inner.grid = vec![100.0, 200.0];
    for (c, w) in inner.rows[0].cells.iter_mut().zip([100.0, 200.0]) {
        c.props.width = Some(w);
        c.blocks = vec![text("ii")];
    }
    let mut outer = Table::new(1, 2, 468.0);
    outer.props.width_pct = Some(100.0);
    outer.rows[0].cells[0].blocks = vec![text("ii")];
    outer.rows[0].cells[1].blocks = vec![Arc::new(Block::Table(inner)), text("")];
    let mut d = Document::from_text("After");
    d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(outer)).unwrap();
    let l = lay(&d);
    let cells = |depth: usize| -> Vec<wordcraft_geom::Rect> {
        l.pages[0]
            .items
            .iter()
            .filter_map(|i| if let Placed::Cell { rect, table, .. } = i { (table.0.len() == depth).then_some(*rect) } else { None })
            .collect()
    };
    let (outer_cells, inner_cells) = (cells(1), cells(4));
    let ([a, b], [c, d]) = (&outer_cells[..], &inner_cells[..]) else { panic!("cells missing: {outer_cells:?} {inner_cells:?}") };
    assert!((a.w - b.w).abs() < 0.02, "the outer columns are {} and {} pt wide", a.w, b.w);
    assert!(
        c.x >= b.x && d.right() <= b.right() + 0.01,
        "the nested table runs from {} to {}, its cell from {} to {}",
        c.x,
        d.right(),
        b.x,
        b.right()
    );
    assert!(c.w < 100.0 && d.w < 200.0 && d.w > c.w, "the nested columns are {} and {} pt wide", c.w, d.w);
}
