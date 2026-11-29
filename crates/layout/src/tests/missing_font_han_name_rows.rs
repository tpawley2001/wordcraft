//! Table rows in a missing font with a Chinese name take Microsoft YaHei's line, as in Word for
//! Microsoft 365: a ten-row table of `2014 12` cells, 10 pt, 8 pt after, line 278/240, rows at
//! least 14.25 pt, A4, steps (Word-measured) 28.35 pt a row in `仿宋_GB2312` and 23.52 in SimSun
//! without a line grid; 39.72 and 26.55 on a 15.6 pt grid with `adjustLineHeightInTable`.

#[allow(unused_imports)]
use crate::*;
use wordcraft_doc::Table;
use wordcraft_doc::props::{HeightRule, LineSpacing};
use wordcraft_doc::section::{DocGrid, DocGridType};

const ROWS: usize = 10;

/// The steps between the cell lines' baselines of a ten-row table in `font`, on a 15.6 pt line
/// grid with `adjustLineHeightInTable` when `grid`.
fn row_steps(font: &str, grid: bool) -> Vec<f32> {
    let chr = wordcraft_doc::CharProps { font: Some(font.into()), font_ea: Some(font.into()), size: Some(10.0), ..Default::default() };
    let mut d = Document::from_text("");
    if grid {
        d.last_section.doc_grid = Some(DocGrid { kind: DocGridType::Lines, line_pitch: 15.6, char_space: 0 });
        d.settings.adjust_line_height_in_table = true;
    }
    let mut t = Table::new(ROWS, 1, 300.0);
    for row in t.rows.iter_mut() {
        row.props.height = Some(14.25);
        row.props.height_rule = HeightRule::AtLeast;
        let mut p = wordcraft_doc::Paragraph::with_text("2014 12", chr.clone());
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(8.0);
        p.props.line_spacing = Some(LineSpacing::Multiple(278.0 / 240.0));
        row.cells[0].blocks = vec![wordcraft_doc::para_block(p)];
    }
    d.body.insert(0, Arc::new(Block::Table(t)));
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let mut cells = Vec::new();
    for it in &l.pages[0].items {
        if let Placed::Lines { story: StoryRef::Body, path, para, l0, l1, y, .. } = it
            && path.0.len() > 1
        {
            cells.extend(para.lines[*l0..*l1].iter().map(|line| y + line.baseline));
        }
    }
    cells.sort_by(f32::total_cmp);
    cells.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn a_chinese_named_missing_font_has_microsoft_yaheis_row_heights() {
    crate::test_fonts();
    if wordcraft_fonts::FontDb::global().has_family("Microsoft YaHei") {
        return;
    }
    let han = row_steps("仿宋_GB2312", false);
    assert_eq!(han.len(), ROWS - 1, "one line per row");
    assert!(han.iter().all(|s| (s - 28.35).abs() <= 0.6), "Word's rows step 28.35 pt: {han:?}");
    assert_eq!(han, row_steps("Microsoft YaHei", false));
    let grid = row_steps("仿宋_GB2312", true);
    assert!(grid.iter().all(|s| (s - 39.72).abs() <= 0.6), "Word's grid rows step 39.72 pt: {grid:?}");
    // SimSun keeps its own (shorter) rows.
    let simsun = row_steps("宋体", false);
    assert!(simsun.iter().all(|s| (s - 23.52).abs() <= 0.6), "{simsun:?}");
    let simsun_grid = row_steps("宋体", true);
    assert!(simsun_grid.iter().all(|s| (s - 26.55).abs() <= 0.6), "{simsun_grid:?}");
}
