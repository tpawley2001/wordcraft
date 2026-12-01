//! Before Word 2013 layout (compatibility mode < 15) a centred or right-aligned percentage-width
//! table takes its share of the text width plus its first cell's left and last cell's right
//! margin, as a start-aligned one does. A centred table is centred on the text area; a
//! right-aligned one's right edge stands its right cell margin past the right margin.
//! Measured in Microsoft 365 Word for Windows on synthetic DOCX files: US Letter, 1 in margins,
//! one row of two equal cells, table cell margins `m` on both sides.

use super::*;

/// (first cell's text x on the page, second cell's text x minus the first's, text width, left margin).
fn place(mode: u32, align: Option<Align>, pct: f32, m: f32, fixed: bool) -> (f32, f32, f32, f32) {
    crate::test_fonts();
    let mut t = Table::new(1, 2, 234.0);
    t.props.width_pct = Some(pct);
    t.props.align = align;
    t.props.fixed = fixed;
    t.props.cell_margins = Some([0.0, m, 0.0, m]);
    for c in t.rows[0].cells.iter_mut() {
        c.blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("x", Default::default()))];
    }
    let mut d = Document::from_text("After");
    d.settings.compat_mode = mode;
    d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(t)).unwrap();
    let (tw, ml) = d.sections().first().map_or((0.0, 0.0), |(_, s)| (s.text_width(), s.margin_left));
    let l = lay(&d);
    let [(x0, _, _)] = para_at(&l, &[0, 0, 0, 0])[..] else { panic!("first cell missing") };
    let [(x1, _, _)] = para_at(&l, &[0, 0, 1, 0])[..] else { panic!("second cell missing") };
    (x0, x1 - x0, tw, ml)
}

fn close(got: f32, want: f32, case: &str) {
    assert!((got - want).abs() < 0.3, "{case}: got {got}, Word {want}");
}

#[test]
fn a_centred_percentage_table_before_word_2013_adds_its_outer_cell_margins() {
    // Word (text width 468, margin 72): 99.8% m 5.75 -> x 72.48, gap 239.19; 50% -> x 191.88, gap 119.91.
    for (mode, pct, m, fixed) in
        [(14, 99.8, 5.75, true), (14, 50.0, 5.75, true), (11, 99.8, 5.75, true), (14, 50.0, 5.75, false), (12, 50.0, 10.0, true)]
    {
        let (x, gap, tw, ml) = place(mode, Some(Align::Center), pct, m, fixed);
        let w = pct / 100.0 * (tw + 2.0 * m);
        let case = format!("mode {mode}, centred, {pct}%, margins {m}, fixed {fixed}");
        close(gap, w / 2.0, &format!("{case}: gap"));
        close(x, ml + (tw - w) / 2.0 + m, &format!("{case}: first cell's text x"));
    }
}

#[test]
fn a_right_aligned_percentage_table_before_word_2013_adds_its_outer_cell_margins() {
    // Word: 50% m 5.75 -> x 311.79, gap 119.90; 99.8% -> x 72.96; mode 12 50% m 10 -> x 315.99, gap 122.06.
    for (mode, pct, m) in [(14, 50.0, 5.75), (14, 99.8, 5.75), (12, 50.0, 10.0)] {
        let (x, gap, tw, ml) = place(mode, Some(Align::Right), pct, m, true);
        let w = pct / 100.0 * (tw + 2.0 * m);
        let case = format!("mode {mode}, right, {pct}%, margins {m}");
        close(gap, w / 2.0, &format!("{case}: gap"));
        close(x, ml + tw + m - w + m, &format!("{case}: first cell's text x"));
    }
}

#[test]
fn word_2013_layout_and_marginless_centred_tables_are_unchanged() {
    // Mode 15: a share of the text width alone, centred (Word 50% -> x 194.88, gap 116.91 with
    // 0.5 pt borders; these tables have none).
    let (x, gap, tw, ml) = place(15, Some(Align::Center), 50.0, 5.75, true);
    close(gap, tw / 4.0, "mode 15 centred 50%: gap");
    close(x, ml + tw / 4.0 + 5.75, "mode 15 centred 50%: first cell's text x");
    // No cell margins: nothing to add (Word 100% m 0 -> x 72.0).
    let (x, gap, tw, ml) = place(14, Some(Align::Center), 100.0, 0.0, true);
    close(gap, tw / 2.0, "mode 14 centred 100% no margins: gap");
    close(x, ml, "mode 14 centred 100% no margins: first cell's text x");
}
