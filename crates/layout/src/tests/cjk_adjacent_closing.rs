//! A full-width closing mark directly followed by another full-width closing mark (`，。`) takes
//! half its advance (it loses its right half), even with punctuation compression off
//! (`doNotCompress`, the default of ECMA-376 §17.15.1.18) and in compatibility modes 12 and 15.
//!
//! Measured on Microsoft 365 Word's PDF of a Chinese document (SimSun 12 pt, text column 8.375 em,
//! justified, no `w:characterSpacingControl`): the line `植，。水仙为我国` has character steps
//! 13.55, 7.44, 13.55, 13.55, 13.43, 13.55, 13.55 pt: ideographs 12 pt plus the justification gap,
//! the comma 6 pt plus the gap. Widths are given in em of the test font's ideograph advance.

use crate::*;
use wordcraft_doc::props::Align;
use wordcraft_doc::{CharSpacing, Path, StoryRef};

const COLUMN_EM: f32 = 100.5 / 12.0;
const SIZE: f32 = 12.0;

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn doc(text: &str, width: f32, align: Align, mode: u32) -> Document {
    let mut d = Document::from_text(text);
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width + 36.0;
    d.settings.char_spacing = CharSpacing::DoNotCompress;
    d.settings.compat_mode = mode;
    if let Ok(p) = d.para_mut(StoryRef::Body, &Path::top(0)) {
        p.props.align = Some(align);
        p.props.space_after = Some(0.0);
        for r in &mut p.runs {
            r.props.size = Some(SIZE);
        }
    }
    d
}

/// One ideograph's advance at 12 pt in the test fonts.
fn advance() -> f32 {
    let text = "春".repeat(4);
    let l = lay(&doc(&text, 400.0, Align::Left, 15));
    let pl = l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap();
    (pl.x_of(0, 3 * "春".len()).unwrap() - pl.x_of(0, 0).unwrap()) / 3.0
}

/// The text of line `n` and the step from each of its characters to the next (the last one: to
/// the line's end).
fn line_steps(text: &str, n: usize, align: Align, mode: u32) -> (String, Vec<(char, f32)>) {
    let adv = advance();
    let d = doc(text, COLUMN_EM * adv, align, mode);
    let l = lay(&d);
    let pl = l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap();
    let line = &pl.lines[n];
    let shown = text[line.start..line.stop].trim_end_matches('\n').to_string();
    let idx: Vec<(char, usize)> = shown.char_indices().map(|(i, c)| (c, line.start + i)).collect();
    let end = line.start + shown.len();
    let steps = idx
        .iter()
        .enumerate()
        .map(|(k, &(c, i))| {
            let next = idx.get(k + 1).map(|t| t.1).unwrap_or(end);
            (c, pl.x_of(n, next).unwrap() - pl.x_of(n, i).unwrap())
        })
        .collect();
    (shown, steps)
}

fn check_half_comma(mode: u32) {
    let adv = advance();
    let text = format!("{}植，。水仙为我国春春春", "春".repeat(8));
    let (shown, steps) = line_steps(&text, 1, Align::Justify, mode);
    assert!(shown.starts_with("植，。水仙为我国"), "line 2 = {shown}");
    // The justification gap: what the first ideograph's step adds to its advance.
    let gap = steps[0].1 - adv;
    assert!(adv > 1.0 && gap > -0.05 && gap < adv, "adv {adv}, gap {gap} (steps {steps:?})");
    let comma = (steps[1].1 - gap) / adv;
    assert!((comma - 0.5).abs() <= 0.06, "mode {mode}: ， before 。 is {comma} em, Word 0.5 em (steps {steps:?})");
    for (k, &(c, s)) in steps.iter().enumerate().take(shown.chars().count() - 1) {
        if k == 1 {
            continue;
        }
        let w = (s - gap) / adv;
        assert!((w - 1.0).abs() <= 0.02, "mode {mode}: {c} is {w} em, expected 1 em (steps {steps:?})");
    }
}

#[test]
fn comma_before_full_stop_is_half_width_justified_mode15() {
    check_half_comma(15);
}

#[test]
fn comma_before_full_stop_is_half_width_justified_mode12() {
    check_half_comma(12);
}

#[test]
fn comma_before_ideograph_keeps_full_width() {
    let adv = advance();
    let text = format!("{}植，水仙为我国春春春", "春".repeat(8));
    let (shown, steps) = line_steps(&text, 1, Align::Justify, 15);
    assert!(shown.starts_with("植，水仙为我国"), "line 2 = {shown}");
    let gap = steps[0].1 - adv;
    assert!(adv > 1.0 && gap > -0.05 && gap < adv, "adv {adv}, gap {gap} (steps {steps:?})");
    let comma = (steps[1].1 - gap) / adv;
    assert!((comma - 1.0).abs() <= 0.02, "， before 水 is {comma} em, expected 1 em (steps {steps:?})");
}
