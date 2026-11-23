//! `Settings::grow_autofit` (`w:growAutofit`, a `.doc`'s `Copts.fGrowAutoFit`, "allow tables to
//! AutoFit into the page margins"): below compatibility mode 15 an AutoFit table keeps each column
//! as wide as its longest word needs and runs past the margins instead of breaking words. Measured
//! in Microsoft 365 Word (Nov 2026) on a Letter page with 90pt side margins, one centred table of
//! eight automatic columns, each cell holding `C{i}x Responsiveness{i} involvement`: in modes 11
//! and 14 the cells' text starts at x = 31.20, 123.02 … 581.86 pt (C1x..C7x; C0x left of the page),
//! eight equal columns, none breaking "Responsiveness"; in mode 15 or without the flag the table
//! stays inside the margins. The pinned test fonts (docs/testing.md) aren't Word's, so these tests
//! check the relations: each column as wide as its longest word, centred, past both margins.
use super::*;
use wordcraft_doc::props::{Border, Borders};

const GRID_TW: [f32; 8] = [840.0, 1893.0, 1963.0, 1893.0, 2003.0, 1200.0, 1906.0, 1958.0];

#[derive(Clone, Copy)]
enum Width {
    Pct,
    Auto,
}

fn doc(mode: u32, grow: bool, width: Width, align: Option<Align>, fixed: bool) -> Document {
    let mut d = Document::new();
    d.styles = std::sync::Arc::new(wordcraft_doc::StyleSheet::empty());
    std::sync::Arc::make_mut(&mut d.styles).default_chr.size = Some(10.0);
    d.settings.compat_mode = mode;
    d.settings.grow_autofit = grow;
    d.last_section.page_w = 612.0;
    d.last_section.page_h = 792.0;
    d.last_section.margin_left = 90.0;
    d.last_section.margin_right = 90.0;
    let mut t = Table::new(2, 8, 432.0);
    t.props.style = None;
    t.props.align = align;
    t.props.fixed = fixed;
    match width {
        Width::Pct => t.props.width_pct = Some(100.0),
        Width::Auto => t.props.width = None,
    }
    t.props.borders = Some(Borders { top: Some(Border::single(0.75)), ..Default::default() });
    t.grid = GRID_TW.iter().map(|w| w / 20.0).collect();
    for row in &mut t.rows {
        for (i, cell) in row.cells.iter_mut().enumerate() {
            cell.props.width = None;
            let mut p = Paragraph::with_text(&format!("C{i}x Responsiveness{i} involvement"), CharProps::default());
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            cell.blocks = vec![wordcraft_doc::para_block(p)];
        }
    }
    d.body = vec![wordcraft_doc::para_block(Paragraph::new())];
    d.insert_block(StoryRef::Body, &Path::top(0), Block::Table(t)).unwrap();
    d
}

/// The x of each first-row cell's text (C0x..C7x), and whether any cell broke a word.
fn cells(d: &Document) -> (Vec<f32>, bool) {
    let l = lay(d);
    let mut xs = vec![f32::NAN; 8];
    let mut broken = false;
    for it in &l.pages[0].items {
        // A first-row cell paragraph: table block 0, row 0, cell `i`, paragraph 0.
        if let Placed::Lines { para, path, x, l0, .. } = it
            && let [0, 0, i, 0] = path.0[..]
        {
            // "Responsiveness{i}" takes bytes 4..19: no line may start inside it.
            broken |= para.lines.iter().filter_map(|ln| para.clusters.get(ln.c0)).any(|c| (5..19).contains(&c.start));
            if *l0 == 0 {
                xs[i as usize] = *x;
            }
        }
    }
    (xs, broken)
}

/// The table's columns' narrowest widths (longest word plus cell margins).
fn min_widths(d: &Document) -> Vec<f32> {
    let Block::Table(t) = &*d.body[0] else { panic!("table first") };
    crate::table::measure_table_columns(d, t).iter().map(|c| c.0).collect()
}

#[test]
fn below_mode_15_the_table_grows_past_both_margins() {
    for (mode, width) in [(11, Width::Pct), (11, Width::Auto), (14, Width::Pct), (14, Width::Auto)] {
        let d = doc(mode, true, width, Some(Align::Center), false);
        let (xs, broken) = cells(&d);
        assert!(!broken, "mode {mode}: a word was broken");
        let mins = min_widths(&d);
        for (i, pair) in xs.windows(2).enumerate() {
            assert!((pair[1] - pair[0] - mins[i]).abs() < 0.5, "mode {mode}: column {i} not at its content width: {xs:?} {mins:?}");
        }
        // The table (text inset 5.4 pt each side) is centred on the text area, then moved out by
        // its first cell's margin, as in Word.
        let left = xs[0] - 5.4;
        let right = xs[7] - 5.4 + mins[7];
        assert!(left < 90.0 && right > 522.0, "mode {mode}: into both margins: {xs:?}");
        assert!(((left + right) / 2.0 - (306.0 - 5.4)).abs() < 0.5, "mode {mode}: centred: {xs:?}");
    }
}

#[test]
fn mode_15_and_no_flag_keep_the_table_inside_the_margins() {
    for (mode, grow) in [(15, true), (11, false)] {
        let (xs, _) = cells(&doc(mode, grow, Width::Pct, Some(Align::Center), false));
        assert!(xs.iter().all(|x| (84.0..522.0).contains(x)), "mode {mode}, flag {grow}: {xs:?}");
    }
}

#[test]
fn a_fixed_table_keeps_its_width() {
    let plain = cells(&doc(11, false, Width::Pct, Some(Align::Center), true)).0;
    let grown = cells(&doc(11, true, Width::Pct, Some(Align::Center), true)).0;
    assert_eq!(plain, grown);
}

#[test]
fn a_left_aligned_table_starts_at_the_indent_and_runs_into_the_right_margin() {
    let (xs, broken) = cells(&doc(11, true, Width::Auto, None, false));
    assert!(!broken);
    assert!((xs[0] - 90.0).abs() < 1.0, "C0x at the margin: {xs:?}");
    assert!(xs[7] > 522.0, "past the right margin: {xs:?}");
}
