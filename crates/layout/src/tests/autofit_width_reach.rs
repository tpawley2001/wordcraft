//! A table with its own width (`w:tblW` in points, AutoFit layout) whose content needs more room:
//! before Word 2013's layout (compatibility mode below 15) Word lets it grow until its last cell's
//! text reaches the right margin, i.e. its right border stands one right cell margin past the
//! margin, the same reach a table without a width already has. Mode 15 keeps it inside the margins.
//! Measured in Microsoft 365 Word (Nov 2026), A4 with 72 pt side margins, a 4-column table, grid
//! 2204/1407/1310/4321 tw, `w:tblW` 8827 dxa, 108 tw cell margins, every cell holding the unbreakable
//! `CoverPageProperties[1]/ns0:CompanyAddress`: mode 14 -> four equal columns whose right border is
//! at x = 528.6 pt (the 523.3 pt margin plus 5.4); mode 15 -> four equal columns ending at the margin
//! (523.0). With short text (`a`) both modes keep the 8827 tw width, scaled from the grid.
use super::*;

const GRID_TW: [f32; 4] = [2204.0, 1407.0, 1310.0, 4321.0];
const LONG: &str = "CoverPageProperties[1]/ns0:CompanyAddress";
const PAGE_W: f32 = 595.3;
const MARGIN: f32 = 72.0;
const CELL_MARGIN: f32 = 5.4;

fn doc(mode: u32, text: &str, width: Option<f32>) -> Document {
    let mut d = Document::new();
    d.styles = std::sync::Arc::new(wordcraft_doc::StyleSheet::empty());
    std::sync::Arc::make_mut(&mut d.styles).default_chr.size = Some(11.0);
    d.settings.compat_mode = mode;
    d.last_section.page_w = PAGE_W;
    d.last_section.page_h = 841.9;
    d.last_section.margin_left = MARGIN;
    d.last_section.margin_right = MARGIN;
    let mut t = Table::new(2, 4, 441.35);
    t.props.style = None;
    t.props.width = width;
    t.props.borders = Some(Borders { top: Some(Border::single(0.5)), ..Default::default() });
    t.grid = GRID_TW.iter().map(|w| w / 20.0).collect();
    for row in &mut t.rows {
        for (i, cell) in row.cells.iter_mut().enumerate() {
            cell.props.width = Some(GRID_TW[i] / 20.0);
            let mut p = Paragraph::with_text(text, CharProps::default());
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            cell.blocks = vec![wordcraft_doc::para_block(p)];
        }
    }
    d.body = vec![wordcraft_doc::para_block(Paragraph::new())];
    d.insert_block(StoryRef::Body, &Path::top(0), Block::Table(t)).unwrap();
    d
}

/// The x where each first-row cell's text starts.
fn text_xs(d: &Document) -> Vec<f32> {
    let l = lay(d);
    let mut xs = vec![f32::NAN; 4];
    for it in &l.pages[0].items {
        if let Placed::Lines { path, x, l0, .. } = it
            && let [0, 0, i, 0] = path.0[..]
            && *l0 == 0
        {
            xs[i as usize] = *x;
        }
    }
    assert!(xs.iter().all(|x| x.is_finite()), "{xs:?}");
    xs
}

fn assert_equal_columns(xs: &[f32], col: f32) {
    for k in 1..4 {
        let w = xs[k] - xs[k - 1];
        assert!((w - col).abs() < 0.3, "column {} is {w} pt wide, expected {col}: {xs:?}", k - 1);
    }
}

#[test]
fn mode_14_a_table_with_a_width_its_content_outgrows_reaches_the_cell_margin_past_the_margin() {
    let xs = text_xs(&doc(14, LONG, Some(8827.0 / 20.0)));
    // The first cell's text stands at the margin (the table moved out by its left cell margin).
    assert!((xs[0] - MARGIN).abs() < 0.3, "{xs:?}");
    // Last cell's text ends at the right margin: right border at the margin plus the cell margin.
    let text_w = PAGE_W - 2.0 * MARGIN;
    let total = text_w + 2.0 * CELL_MARGIN;
    assert_equal_columns(&xs, total / 4.0);
}

#[test]
fn mode_15_the_same_table_stays_inside_the_margins() {
    let xs = text_xs(&doc(15, LONG, Some(8827.0 / 20.0)));
    assert!((xs[0] - (MARGIN + CELL_MARGIN)).abs() < 0.3, "{xs:?}");
    assert_equal_columns(&xs, (PAGE_W - 2.0 * MARGIN) / 4.0);
}

#[test]
fn short_text_keeps_the_tables_own_width() {
    for mode in [14, 15] {
        let xs = text_xs(&doc(mode, "a", Some(8827.0 / 20.0)));
        // Word's first three columns: 2108 + 1348 + 1260 tw (mode 14), 2108 + 1352 + 1258 (mode 15).
        let want = if mode == 14 { 4716.0 / 20.0 } else { 4718.0 / 20.0 };
        assert!((xs[3] - xs[0] - want).abs() < 0.5, "mode {mode}: {xs:?}, want {want}");
    }
}

#[test]
fn mode_14_a_table_without_a_width_reaches_as_far() {
    // Already the rule for tables without a width; kept as the reference for the change.
    let xs = text_xs(&doc(14, LONG, None));
    assert_equal_columns(&xs, (PAGE_W - 2.0 * MARGIN + 2.0 * CELL_MARGIN) / 4.0);
}
