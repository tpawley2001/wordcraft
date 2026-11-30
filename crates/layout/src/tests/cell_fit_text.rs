//! A table cell set to Fit text (`w:tcFitText`, ECMA-376 Part 1 §17.4.68): Word lays every paragraph
//! of the cell out on one line exactly `T` wide, `T` = the cell's text width (cell width minus its
//! cell margins) less 21 twips (1.05 pt). Wider text is squeezed (one whole-percent horizontal scale,
//! the leftover spread as spacing); narrower text keeps its glyph widths and the extra room goes
//! after every character but the last. Measured in Microsoft 365 Word on synthetic DOCX files:
//! fixed one-column table, gridCol 2880 twips, 5.4 pt cell margins, Courier New 12 pt (24 letters end
//! at x0 + 132.15 on one line; 8 letters keep 7.2 pt glyphs at a 17.86 pt pitch, last one ending at
//! x0 + 132.15; both paragraphs of a two-paragraph cell are fitted). Expectations come from this
//! layout's own natural advances (the same cell without Fit text), so they hold whatever the test
//! fonts' metrics.

use super::*;
use wordcraft_doc::{Path, Pos, StoryRef};

const MARGIN: f32 = 5.4;
const FIT_SLACK: f32 = 1.05;

fn chr() -> wordcraft_doc::CharProps {
    wordcraft_doc::CharProps { font: Some("Courier New".into()), size: Some(12.0), ..Default::default() }
}

fn para(text: &str) -> wordcraft_doc::Paragraph {
    let mut p = wordcraft_doc::Paragraph::with_text(text, chr());
    p.mark = chr();
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p
}

/// A fixed one-column table `cell_w` points wide with side cell margins `margin`, its cell holding `texts`.
fn doc(texts: &[&str], cell_w: f32, margin: f32, fit: bool) -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = 12;
    let mut t = Table::new(1, 1, cell_w);
    t.props.style = None;
    t.props.fixed = true;
    t.props.width = Some(cell_w);
    t.props.cell_margins = Some([0.0, margin, 0.0, margin]);
    t.grid = vec![cell_w];
    let cell = &mut t.rows[0].cells[0];
    cell.props.width = Some(cell_w);
    cell.props.fit_text = fit;
    cell.blocks = texts.iter().map(|s| wordcraft_doc::para_block(para(s))).collect();
    d.body = vec![wordcraft_doc::para_block(para("before")), Arc::new(Block::Table(t)), wordcraft_doc::para_block(para("after"))];
    d
}

/// Caret (x, top) at every byte offset of paragraph `p` of the cell.
fn carets(d: &Document, p: u32) -> Vec<(f32, f32)> {
    crate::test_fonts();
    let l = lay(d);
    let Some(Block::Table(t)) = d.body.get(1).map(|b| b.as_ref()) else { panic!("table") };
    let len = match t.rows[0].cells[0].blocks[p as usize].as_ref() {
        Block::Para(para) => para.text.len(),
        _ => panic!("paragraph"),
    };
    (0..=len)
        .map(|off| {
            let c = l.caret(&Pos { story: StoryRef::Body, path: Path(vec![1, 0, 0, p]), off }).expect("caret");
            (c.x, c.top)
        })
        .collect()
}

fn near(got: f32, want: f32, tol: f32, what: &str) {
    assert!((got - want).abs() <= tol, "{what}: got {got}, want {want} (±{tol})");
}

/// Checks a squeezed paragraph: one line, ends at x0 + t, every advance about natural x floor(100 t / n) %.
fn assert_squeezed(fit: &[(f32, f32)], nat: &[(f32, f32)], t: f32, what: &str) {
    let n = nat.last().unwrap().0 - nat[0].0;
    assert!(n > t, "{what}: the test text must be wider than the fit width ({n} <= {t})");
    assert!(fit.iter().all(|c| (c.1 - fit[0].1).abs() < 0.01), "{what}: one line, carets {fit:?}");
    near(fit.last().unwrap().0 - fit[0].0, t, 0.3, &format!("{what}: fitted width"));
    let p = (100.0 * t / n).floor() / 100.0;
    for k in 0..fit.len() - 2 {
        let a = fit[k + 1].0 - fit[k].0;
        let natural = nat[k + 1].0 - nat[k].0;
        near(a, natural * p, 0.35, &format!("{what}: advance {k}"));
    }
}

#[test]
fn a_long_paragraph_is_squeezed_onto_one_line_the_cells_width() {
    let text = "abcdefghijklmnopqrstuvwx";
    let nat = carets(&doc(&[text], 144.0, MARGIN, false), 0);
    assert!(nat.iter().any(|c| c.1 > nat[0].1 + 1.0), "without Fit text the 24 letters wrap: {nat:?}");
    let fit = carets(&doc(&[text], 144.0, MARGIN, true), 0);
    near(fit[0].0, nat[0].0, 0.01, "starts where it would");
    // Natural advances, measured on one line: a cell wide enough for the text.
    let wide = carets(&doc(&[text], 400.0, MARGIN, false), 0);
    assert_squeezed(&fit, &wide, 144.0 - 2.0 * MARGIN - FIT_SLACK, "24 letters");
}

#[test]
fn spaces_count_as_characters_when_squeezing() {
    let text = "abcd efgh ijkl mnop qrst";
    let wide = carets(&doc(&[text], 400.0, MARGIN, false), 0);
    let fit = carets(&doc(&[text], 144.0, MARGIN, true), 0);
    assert_squeezed(&fit, &wide, 144.0 - 2.0 * MARGIN - FIT_SLACK, "with spaces");
}

#[test]
fn a_short_paragraph_is_spread_to_the_cells_width() {
    let text = "ABCDEFGH";
    let nat = carets(&doc(&[text], 144.0, MARGIN, false), 0);
    let fit = carets(&doc(&[text], 144.0, MARGIN, true), 0);
    let t = 144.0 - 2.0 * MARGIN - FIT_SLACK;
    let n = nat[8].0 - nat[0].0;
    assert!(n < t, "the test text must be narrower than the fit width");
    near(fit[0].0, nat[0].0, 0.01, "starts where it would");
    near(fit[8].0 - fit[0].0, t, 0.3, "ends at the fit width");
    let last = nat[8].0 - nat[7].0;
    near(fit[8].0 - fit[7].0, last, 0.05, "the last letter keeps its width");
    let pitch = (t - last) / 7.0;
    for k in 0..7 {
        near(fit[k + 1].0 - fit[k].0, pitch, 0.1, &format!("pitch {k}"));
    }
}

#[test]
fn every_paragraph_of_the_cell_is_fitted() {
    let text = "abcdefghijklmnopqrstuvwx";
    let wide = carets(&doc(&[text, text], 400.0, MARGIN, false), 1);
    let d = doc(&[text, text], 144.0, MARGIN, true);
    let t = 144.0 - 2.0 * MARGIN - FIT_SLACK;
    assert_squeezed(&carets(&d, 0), &wide, t, "first paragraph");
    assert_squeezed(&carets(&d, 1), &wide, t, "second paragraph");
}

#[test]
fn the_fit_width_follows_the_cell_width_and_margins() {
    let text = "abcdefghijklmnopqrstuvwx";
    let wide = carets(&doc(&[text], 400.0, MARGIN, false), 0);
    let narrow = carets(&doc(&[text], 108.0, MARGIN, true), 0);
    assert_squeezed(&narrow, &wide, 108.0 - 2.0 * MARGIN - FIT_SLACK, "2160 twips");
    let wide0 = carets(&doc(&[text], 400.0, 0.0, false), 0);
    let no_margins = carets(&doc(&[text], 144.0, 0.0, true), 0);
    assert_squeezed(&no_margins, &wide0, 144.0 - FIT_SLACK, "no cell margins");
}

#[test]
fn line_height_is_unchanged() {
    let text = "abcdefghijklmnopqrstuvwx";
    let plain = carets(&doc(&["x", "x"], 144.0, MARGIN, false), 1);
    let fitted = carets(&doc(&[text, "x"], 144.0, MARGIN, true), 1);
    near(fitted[0].1, plain[0].1, 0.01, "second paragraph's top");
}
