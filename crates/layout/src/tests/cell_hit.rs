//! A click inside a table cell lands in that cell (port of storytold/wordcraft#6077): below a
//! short paragraph in a tall row, in an empty cell, above or below vertically centred text, in a
//! cell of turned text (even within the 2 pt tolerance of a neighbour's turned text), in a nested
//! table's cell, and in header and footer tables, as Word puts the caret.

use super::*;

#[test]
fn clicking_in_a_table_cell_stays_in_that_cell_even_away_from_center() {
    use wordcraft_doc::props::VAlign;
    crate::test_fonts();
    let mut d = Document::from_text("before\nafter");
    let mut t = Table::new(2, 3, 468.0);
    // Row 0, Cell 0 has one short line:
    t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Short", Default::default()))];
    // Row 0, Cell 1 has multiple lines, making the row tall:
    t.rows[0].cells[1].blocks =
        vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Line 1\nLine 2\nLine 3\nLine 4\nLine 5\nLine 6", Default::default()))];
    // Row 0, Cell 2 is empty:
    t.rows[0].cells[2].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::new())];

    // Row 1, Cell 0 is vertically centered:
    t.rows[1].cells[0].props.valign = Some(VAlign::Center);
    t.rows[1].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Centered", Default::default()))];
    // Row 1, Cell 1 is tall:
    t.rows[1].cells[1].blocks =
        vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("R1 L1\nR1 L2\nR1 L3\nR1 L4\nR1 L5", Default::default()))];
    // Row 1, Cell 2 has turned text:
    t.rows[1].cells[2].props.text_direction = TextDirection::Down;
    t.rows[1].cells[2].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Turned", Default::default()))];

    d.insert_block(StoryRef::Body, &Path::top(1), wordcraft_doc::Block::Table(t)).unwrap();
    let l = lay(&d);

    let cell_rect = |r: usize, c: usize| {
        l.pages[0]
            .items
            .iter()
            .find_map(|it| match it {
                Placed::Cell { rect, row, cell, .. } if *row == r && *cell == c => Some(*rect),
                _ => None,
            })
            .unwrap()
    };
    let r00 = cell_rect(0, 0);
    let r02 = cell_rect(0, 2);
    let r10 = cell_rect(1, 0);
    let r12 = cell_rect(1, 2);

    // 1. Click near the bottom of Row 0, Cell 0 (away from its short text, near row boundary):
    let click00 = l.hit(0, r00.x + 10.0, r00.bottom() - 4.0, StoryRef::Body).unwrap();
    assert_eq!(click00.path, Path(vec![1, 0, 0, 0]), "click in (0, 0) must stay in (0, 0), got {:?}", click00.path);

    // 2. Click in the middle/bottom of empty Row 0, Cell 2:
    let click02 = l.hit(0, r02.x + 20.0, r02.y + r02.h * 0.75, StoryRef::Body).unwrap();
    assert_eq!(click02.path, Path(vec![1, 0, 2, 0]), "click in empty (0, 2) must stay in (0, 2), got {:?}", click02.path);

    // 3. Click near top of vertically centered Row 1, Cell 0 (above centered text):
    let click10_top = l.hit(0, r10.x + 15.0, r10.y + 4.0, StoryRef::Body).unwrap();
    assert_eq!(click10_top.path, Path(vec![1, 1, 0, 0]), "click near top of centered (1, 0) must stay in (1, 0), got {:?}", click10_top.path);

    // 4. Click near bottom of vertically centered Row 1, Cell 0 (below centered text):
    let click10_bot = l.hit(0, r10.x + 15.0, r10.bottom() - 4.0, StoryRef::Body).unwrap();
    assert_eq!(click10_bot.path, Path(vec![1, 1, 0, 0]), "click near bottom of centered (1, 0) must stay in (1, 0), got {:?}", click10_bot.path);

    // 5. Click in turned text Row 1, Cell 2 (away from text edge, inside cell):
    let click12 = l.hit(0, r12.x + 10.0, r12.bottom() - 6.0, StoryRef::Body).unwrap();
    assert_eq!(click12.path, Path(vec![1, 1, 2, 0]), "click in turned cell (1, 2) must stay in (1, 2), got {:?}", click12.path);
}

#[test]
fn clicking_in_a_nested_table_cell_stays_in_nested_cell() {
    crate::test_fonts();
    let mut d = Document::new();
    let mut outer = Table::new(1, 1, 468.0);
    let mut inner = Table::new(1, 2, 300.0);
    inner.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Inner", Default::default()))];
    inner.rows[0].cells[1].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("L1\nL2\nL3\nL4\nL5", Default::default()))];
    outer.rows[0].cells[0].blocks = vec![
        wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Outer\n\n\n\n\n\n", Default::default())),
        wordcraft_doc::Block::Table(inner).into(),
    ];
    d.body = vec![wordcraft_doc::Block::Table(outer).into()];
    let l = lay(&d);

    let inner_cell = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, table, row, cell, .. } if table.0 == vec![0, 0, 0, 1] && *row == 0 && *cell == 0 => Some(*rect),
            _ => None,
        })
        .unwrap();

    // Click near the bottom of inner cell (0, 0), closer to outer cell's bottom or away from "Inner":
    let click = l.hit(0, inner_cell.x + 10.0, inner_cell.bottom() - 4.0, StoryRef::Body).unwrap();
    assert_eq!(click.path, Path(vec![0, 0, 0, 1, 0, 0, 0]), "click in nested cell must stay in nested cell, got {:?}", click.path);
}

#[test]
fn clicking_in_a_turned_cell_on_an_all_turned_page_stays_in_that_cell() {
    crate::test_fonts();
    let mut d = Document::new();
    let mut t = Table::new(1, 2, 468.0);
    // TextDirection::Up places text on the left side of each cell, so a click near the right
    // edge of cell 0 is much closer to cell 1's text than cell 0's own text.
    t.rows[0].cells[0].props.text_direction = TextDirection::Up;
    t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Left", Default::default()))];
    t.rows[0].cells[1].props.text_direction = TextDirection::Up;
    t.rows[0].cells[1].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Right", Default::default()))];
    // Turned text never makes a row taller (#5634), so give the row its own height: the click
    // below must land inside cell 0, not below the table.
    t.rows[0].props.height = Some(72.0);
    t.rows[0].props.height_rule = wordcraft_doc::props::HeightRule::Exact;
    d.body = vec![wordcraft_doc::Block::Table(t).into()];
    let l = lay(&d);

    assert!(crate::hit::page_lines(&l.pages[0], StoryRef::Body).is_empty(), "page should have only turned lines");
    let left_cell = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, row, cell, .. } if *row == 0 && *cell == 0 => Some(*rect),
            _ => None,
        })
        .unwrap();
    assert!(left_cell.h >= 72.0 - 0.5, "the row must keep its 72 pt height, got {}", left_cell.h);

    let click_right = l.hit(0, left_cell.right() - 4.0, left_cell.y + 10.0, StoryRef::Body).unwrap();
    assert_eq!(click_right.path, Path(vec![0, 0, 0, 0]), "click on right of turned cell 0 must stay in cell 0, got {:?}", click_right.path);
}

#[test]
fn clicking_near_shared_edge_within_turned_tolerance_stays_in_clicked_cell() {
    crate::test_fonts();
    let mut d = Document::new();
    let mut t = Table::new(1, 2, 468.0);
    // Cell 0 is empty; Cell 1 has TextDirection::Up, which places turned text near Cell 1's left
    // edge (the shared border with Cell 0) so its 2pt expanded hit box reaches into Cell 0.
    t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::new())];
    t.rows[0].cells[1].props.margins = Some([0.0; 4]);
    t.rows[0].cells[1].props.text_direction = TextDirection::Up;
    t.rows[0].cells[1].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Turned", Default::default()))];
    d.body = vec![wordcraft_doc::Block::Table(t).into()];
    let l = lay(&d);

    let cell0 = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, row, cell, .. } if *row == 0 && *cell == 0 => Some(*rect),
            _ => None,
        })
        .unwrap();
    let turned_bounds = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Lines { path, .. } if path == &Path(vec![0, 0, 1, 0]) => it.turned_bounds(),
            _ => None,
        })
        .unwrap();

    // Click inside Cell 0, 0.5pt left of the shared border, and confirm it lies within the 2pt
    // expanded turned_bounds of Cell 1.
    let click_x = cell0.right() - 0.5;
    let click_y = turned_bounds.y + turned_bounds.h * 0.5;
    assert!(cell0.contains(wordcraft_geom::Point::new(click_x, click_y)));
    assert!(turned_bounds.expand(2.0).contains(wordcraft_geom::Point::new(click_x, click_y)));

    let hit = l.hit(0, click_x, click_y, StoryRef::Body).unwrap();
    assert_eq!(hit.path, Path(vec![0, 0, 0, 0]), "click inside cell 0 within 2pt of cell 1's turned text must stay in cell 0, got {:?}", hit.path);

    // Outside the table, the 2pt tolerance on turned text still applies.
    let mut d_out = Document::new();
    let mut t_out = Table::new(1, 1, 468.0);
    t_out.rows[0].cells[0].props.margins = Some([0.0; 4]);
    t_out.rows[0].cells[0].props.text_direction = TextDirection::Up;
    t_out.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Edge", Default::default()))];
    d_out.body = vec![
        wordcraft_doc::Block::Table(t_out).into(),
        wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Upright", Default::default())),
    ];
    let l_out = lay(&d_out);
    let out_cell = l_out.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, .. } => Some(*rect),
            _ => None,
        })
        .unwrap();
    let out_bounds = l_out.pages[0].items.iter().find_map(|it| it.turned_bounds()).unwrap();
    let out_x = out_bounds.x - 1.0;
    let out_y = out_bounds.y + out_bounds.h * 0.5;
    assert!(!out_cell.contains(wordcraft_geom::Point::new(out_x, out_y)));
    assert!(out_bounds.expand(2.0).contains(wordcraft_geom::Point::new(out_x, out_y)));
    let out_hit = l_out.hit(0, out_x, out_y, StoryRef::Body).unwrap();
    assert_eq!(out_hit.path, Path(vec![0, 0, 0, 0]));
    // Beyond the 2pt tolerance, the upright paragraph is hit instead (proving tolerance is required).
    let far_hit = l_out.hit(0, out_bounds.x - 3.0, out_y, StoryRef::Body).unwrap();
    assert_eq!(far_hit.path, Path(vec![1]));
}

#[test]
fn clicking_in_a_header_or_footer_table_cell_stays_in_that_cell() {
    crate::test_fonts();
    let mut d = Document::from_text("Body text");

    let mut ht = Table::new(1, 2, 468.0);
    ht.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Short", Default::default()))];
    ht.rows[0].cells[1].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("H1\nH2\nH3\nH4\nH5", Default::default()))];
    let hid = d.add_part(wordcraft_doc::PartKind::Header, vec![wordcraft_doc::Block::Table(ht).into()]);
    d.last_section.headers.default = Some(hid);

    let mut ft = Table::new(1, 2, 468.0);
    ft.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("FShort", Default::default()))];
    ft.rows[0].cells[1].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("F1\nF2\nF3\nF4\nF5", Default::default()))];
    let fid = d.add_part(wordcraft_doc::PartKind::Footer, vec![wordcraft_doc::Block::Table(ft).into()]);
    d.last_section.footers.default = Some(fid);

    let l = lay(&d);
    let h_cell0 = l.pages[0]
        .header
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, story, row, cell, .. } if *story == StoryRef::Part(hid) && *row == 0 && *cell == 0 => Some(*rect),
            _ => None,
        })
        .unwrap();
    let h_hit = l.hit(0, h_cell0.x + 10.0, h_cell0.bottom() - 4.0, StoryRef::Part(hid)).unwrap();
    assert_eq!(h_hit.path, Path(vec![0, 0, 0, 0]), "click in header cell (0, 0) must stay in (0, 0), got {:?}", h_hit.path);

    let f_cell0 = l.pages[0]
        .footer
        .iter()
        .find_map(|it| match it {
            Placed::Cell { rect, story, row, cell, .. } if *story == StoryRef::Part(fid) && *row == 0 && *cell == 0 => Some(*rect),
            _ => None,
        })
        .unwrap();
    let f_hit = l.hit(0, f_cell0.x + 10.0, f_cell0.bottom() - 4.0, StoryRef::Part(fid)).unwrap();
    assert_eq!(f_hit.path, Path(vec![0, 0, 0, 0]), "click in footer cell (0, 0) must stay in (0, 0), got {:?}", f_hit.path);
}
