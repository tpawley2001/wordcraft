//! A middle or bottom cell of a split row that goes on is lined up by the text it keeps (Word for
//! Windows 16.0.20625; ported unchanged from storytold/wordcraft#6580, issue #6579).
use super::*;

/// A middle or bottom cell whose text goes on to the next page is lined up, by the text it keeps,
/// in the part of the row left on the first page; on the next page every cell starts at the top.
/// Measured in Word for Windows (16.0.20625) with a row cut after 17 lines of 11.5 pt: beside a
/// cell that keeps all 17, a cell of three-line paragraphs keeps 15 (a paragraph of three lines
/// moves on whole) and starts 11.5 pt down when it is centred, 23 pt down when it is
/// bottom-aligned; also when the 17 lines are a centred cell's own. WordCraft lined up only the
/// cells whose text ended on the first page and ran the others from the top.
#[test]
fn a_split_rows_middle_and_bottom_cells_are_lined_up_by_the_text_they_keep() {
    crate::test_fonts();
    use wordcraft_doc::props::VAlign;
    let para = |s: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(s, Default::default());
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(0.0);
        p.props.widow_control = Some(true);
        wordcraft_doc::para_block(p)
    };
    let br = wordcraft_doc::para::LINE_BREAK;
    // A row of three cells pushed `push` down the page: `singles` one-line paragraphs, and
    // twice twelve paragraphs of three lines, each cell aligned as `valigns` says; a paragraph
    // follows the table.
    let row_of = |singles: usize, push: f32, valigns: [Option<VAlign>; 3]| {
        let mut d = Document::from_text("Filler\nAfter");
        if let Some(wordcraft_doc::Block::Para(p)) = d.body.first_mut().map(std::sync::Arc::make_mut) {
            p.props.space_before = Some(push);
            p.props.space_after = Some(0.0);
        }
        let mut t = Table::new(1, 3, 450.0);
        t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
        let cells = &mut t.rows[0].cells;
        cells[0].blocks = (0..singles).map(|i| para(&format!("One {i}"))).collect();
        for cell in &mut cells[1..] {
            cell.blocks = (0..12).map(|i| para(&format!("A{i}{br}B{i}{br}C{i}"))).collect();
        }
        for (cell, valign) in cells.iter_mut().zip(valigns) {
            cell.props.valign = valign;
        }
        d.insert_block(StoryRef::Body, &Path::top(1), wordcraft_doc::Block::Table(t)).unwrap();
        lay(&d)
    };
    let row = |push: f32, valigns: [Option<VAlign>; 3]| row_of(40, push, valigns);
    // On page `page`, each cell's first line top and the lines it has there.
    let cells = |l: &DocLayout, page: usize| -> [(f32, usize); 3] {
        let mut out = [(f32::MAX, 0); 3];
        for it in &l.pages[page].items {
            if let Placed::Lines { path, l0, l1, y, .. } = it
                && path.0.len() == 4
                && let Some(c) = out.get_mut(path.0[2] as usize)
            {
                *c = (c.0.min(*y), c.1 + l1 - l0);
            }
        }
        out
    };
    // The line pitch and where the row's text starts, from the row whole on its page.
    let l = row(0.0, [None; 3]);
    let ys: Vec<f32> = l.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Placed::Lines { path, y, .. } = it { (path.0.len() == 4 && path.0[2] == 0).then_some(*y) } else { None })
        .collect();
    let (top, line) = (ys[0], ys[1] - ys[0]);
    // Seventeen lines of the first cell stay above the page bottom (720), with 3 pt to spare.
    let push = 720.0 - 3.0 - (top + 17.0 * line);
    for (what, valigns, offsets) in [
        ("top, middle, bottom", [None, Some(VAlign::Center), Some(VAlign::Bottom)], [0.0, 0.5, 1.0]),
        ("middle, middle, top", [Some(VAlign::Center), Some(VAlign::Center), None], [0.0, 0.5, 0.0]),
        ("bottom, bottom, middle", [Some(VAlign::Bottom), Some(VAlign::Bottom), Some(VAlign::Center)], [0.0, 1.0, 0.5]),
    ] {
        let l = row(push, valigns);
        assert_eq!(l.pages.len(), 2, "{what}: the row splits over two pages");
        let first = cells(&l, 0);
        assert_eq!(first.map(|c| c.1), [17, 15, 15], "{what}: lines kept on the first page");
        // Two lines fewer than the first cell: one line down in the middle, two at the bottom.
        for (k, (cell, share)) in first.iter().zip(offsets).enumerate() {
            let down = cell.0 - first[0].0;
            assert!(
                (down - 2.0 * line * share).abs() < 0.05,
                "{what}: cell {k} starts {down} pt below the first on the first page, expected {}",
                2.0 * line * share
            );
        }
        let next = cells(&l, 1);
        assert_eq!(next.map(|c| c.1), [23, 21, 21], "{what}: lines on the second page");
        assert!(next.iter().all(|c| (c.0 - next[0].0).abs() < 0.05), "{what}: every cell goes on at the top: {next:?}");
    }
    // The rest of the row is as tall as without the lining up, also when the cells lined up are
    // the ones with the most text left: the paragraph after the table stays where it is.
    let after = |l: &DocLayout| {
        l.pages[1].items.iter().find_map(|it| if let Placed::Lines { path, y, .. } = it { (path.0 == [2]).then_some(*y) } else { None })
    };
    let plain = after(&row_of(30, push, [None; 3])).expect("the paragraph after the table");
    for valigns in [[None, Some(VAlign::Center), Some(VAlign::Bottom)], [Some(VAlign::Center); 3], [Some(VAlign::Bottom); 3]] {
        let l = row_of(30, push, valigns);
        assert_eq!(cells(&l, 1).map(|c| c.1), [13, 21, 21], "{valigns:?}: lines on the second page");
        let y = after(&l).expect("the paragraph after the table");
        assert!((y - plain).abs() < 0.05, "{valigns:?}: the paragraph after the table is at {y}, without the lining up at {plain}");
    }
}

/// A middle or bottom cell whose text goes on is lowered by what it keeps on the page, and a row
/// of a table that it keeps is part of that down to the row's bottom border, not only to its
/// text: lowered by the text alone, the row's area would cross the page's bottom and be cut there
/// though it stays. Measured in Word for Windows: a bottom-aligned cell that keeps a nested row
/// with 30 pt of cell margin under its line, while the paragraph of three lines after it goes on,
/// has that row's bottom border where the text kept beside it ends, 15 pt down with 62 pt of room
/// and 24.2 pt down with 66, and a centred one half as far.
#[test]
fn a_cell_that_goes_on_is_lowered_by_the_nested_row_it_keeps_too() {
    crate::test_fonts();
    use wordcraft_doc::props::VAlign;
    let para = |s: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(s, Default::default());
        (p.props.space_before, p.props.space_after) = (Some(0.0), Some(0.0));
        p.props.widow_control = Some(true);
        wordcraft_doc::para_block(p)
    };
    let br = wordcraft_doc::para::LINE_BREAK;
    // Cell 0 has eight lines. Cell 1, aligned to the bottom, holds a one-line row of a nested
    // table with 30 pt of cell margin under its line, then a paragraph of three lines.
    let lay_row = |push: f32| {
        let mut d = Document::from_text("Filler");
        if let Some(wordcraft_doc::Block::Para(p)) = d.body.first_mut().map(std::sync::Arc::make_mut) {
            (p.props.space_before, p.props.space_after) = (Some(push), Some(0.0));
        }
        let mut inner = Table::new(1, 1, 150.0);
        inner.props.cell_margins = Some([0.0, 5.4, 30.0, 5.4]);
        inner.rows[0].props.cant_split = true;
        inner.rows[0].cells[0].blocks = vec![para("N")];
        let mut t = Table::new(2, 2, 400.0);
        t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
        let cells = &mut t.rows[0].cells;
        cells[0].blocks = (0..8).map(|i| para(&format!("A{i}"))).collect();
        cells[1].blocks = vec![std::sync::Arc::new(Block::Table(inner)), para(&format!("B0{br}B1{br}B2")), para("B3")];
        cells[1].props.valign = Some(VAlign::Bottom);
        d.insert_block(StoryRef::Body, &Path::top(1), wordcraft_doc::Block::Table(t)).unwrap();
        lay(&d)
    };
    // The nested row's area on page `pg`, and the lines of cell `c` there (the tops of the first two).
    let nested = |l: &DocLayout, pg: usize| {
        l.pages[pg].items.iter().find_map(|it| if let Placed::Cell { rect, table, .. } = it { (table.0.len() > 1).then_some(*rect) } else { None })
    };
    let lines = |l: &DocLayout, pg: usize, c: u32| -> Vec<f32> {
        let mut ys: Vec<f32> = l.pages[pg]
            .items
            .iter()
            .filter_map(
                |it| if let Placed::Lines { path, y, .. } = it { (path.0.len() == 4 && path.0[..3] == [1, 0, c]).then_some(*y) } else { None },
            )
            .collect();
        ys.sort_by(f32::total_cmp);
        ys
    };
    let free = lay_row(0.0);
    let (ys, area) = (lines(&free, 0, 0), nested(&free, 0).expect("the nested row is on the page"));
    let (top, line) = (ys[0], ys[1] - ys[0]);
    // The nested row and two of the paragraph's three lines fit above the page bottom (720),
    // with 3 pt to spare: the paragraph goes on whole, and the cell keeps the nested row alone.
    let l = lay_row(720.0 - 3.0 - (top + area.h + 2.0 * line));
    assert!(lines(&l, 0, 1).is_empty() && lines(&l, 1, 1).len() == 2, "the cell's paragraphs go on");
    let kept = lines(&l, 0, 0);
    assert!(kept.len() >= 4 && kept.len() < 8, "the cell beside it keeps some of its lines: {kept:?}");
    let on = nested(&l, 0).expect("the nested row stays");
    assert!(nested(&l, 1).is_none(), "none of it goes on: {:?}", nested(&l, 1));
    assert!((on.h - area.h).abs() < 0.01, "it stays whole: {on:?}, of {area:?}");
    // Lowered so that it ends with the last line kept beside it.
    let beside = kept.last().map_or(0.0, |y| y + line);
    assert!((on.bottom() - beside).abs() < 1.0, "the nested row ends at {}, the text beside it at {beside}", on.bottom());
}

/// The cells of the part of a split row left on its page line up against the most text any cell
/// keeps there, also when that cell is itself aligned to the middle or the bottom and stays
/// whole. Measured in Word for Windows: beside a cell of four lines that stays whole (at the top,
/// in the middle or at the bottom alike) and a top cell that keeps three lines, a centred cell of
/// two lines starts one line down, a centred one of three half a line and a bottom cell of one
/// line three lines down.
#[test]
fn a_split_rows_cells_line_up_against_an_aligned_cell_that_stays_whole() {
    crate::test_fonts();
    use wordcraft_doc::props::VAlign;
    let para = |s: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(s, Default::default());
        (p.props.space_before, p.props.space_after) = (Some(0.0), Some(0.0));
        p.props.widow_control = Some(true);
        wordcraft_doc::para_block(p)
    };
    let br = wordcraft_doc::para::LINE_BREAK;
    // Cell 0 keeps three lines where four fit: its fourth and fifth are one paragraph. Cell 1
    // has four lines, cell 2 two, cell 3 one and cell 4 three.
    let lay_row = |push: f32, tall: Option<VAlign>| {
        let mut d = Document::from_text("Filler");
        if let Some(wordcraft_doc::Block::Para(p)) = d.body.first_mut().map(std::sync::Arc::make_mut) {
            (p.props.space_before, p.props.space_after) = (Some(push), Some(0.0));
        }
        let mut t = Table::new(2, 5, 450.0);
        t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
        let cells = &mut t.rows[0].cells;
        cells[0].blocks = vec![para("A0"), para("A1"), para("A2"), para(&format!("A3{br}A4")), para("A5"), para("A6")];
        for (cell, (lines, valign)) in
            cells[1..].iter_mut().zip([(4, tall), (2, Some(VAlign::Center)), (1, Some(VAlign::Bottom)), (3, Some(VAlign::Center))])
        {
            cell.blocks = (0..lines).map(|i| para(&format!("L{i}"))).collect();
            cell.props.valign = valign;
        }
        d.insert_block(StoryRef::Body, &Path::top(1), wordcraft_doc::Block::Table(t)).unwrap();
        lay(&d)
    };
    // Each cell's first line top and the lines it has on the first page.
    let cells = |l: &DocLayout| -> [(f32, usize); 5] {
        let mut out = [(f32::MAX, 0); 5];
        for it in &l.pages[0].items {
            if let Placed::Lines { path, l0, l1, y, .. } = it
                && path.0.len() == 4
                && path.0[..2] == [1, 0]
                && let Some(c) = out.get_mut(path.0[2] as usize)
            {
                *c = (c.0.min(*y), c.1 + l1 - l0);
            }
        }
        out
    };
    let whole = cells(&lay_row(0.0, None));
    let l = lay_row(0.0, None);
    let ys: Vec<f32> = l.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Placed::Lines { path, y, .. } = it { (path.0.len() == 4 && path.0[..3] == [1, 0, 1]).then_some(*y) } else { None })
        .collect();
    let (top, line) = (whole[0].0, ys[1] - ys[0]);
    // Four lines fit above the page bottom (720), with 3 pt to spare.
    let push = 720.0 - 3.0 - (top + 4.0 * line);
    for tall in [None, Some(VAlign::Center), Some(VAlign::Bottom)] {
        let c = cells(&lay_row(push, tall));
        assert_eq!([c[0].1, c[1].1, c[2].1, c[3].1, c[4].1], [3, 4, 2, 1, 3], "{tall:?}: the lines kept");
        let down: Vec<f32> = c.iter().map(|(y, _)| (y - c[0].0) / line).collect();
        for (cell, lines) in [(1, 0.0), (2, 1.0), (3, 3.0), (4, 0.5)] {
            assert!((down[cell] - lines).abs() < 0.01, "{tall:?}: cell {cell} starts {} lines down, not {lines}", down[cell]);
        }
    }
}
