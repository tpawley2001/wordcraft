//! A justified line of Chinese or Japanese text reaches the right margin: the slack is spread
//! over the gaps between its East Asian characters (and its spaces on a mixed line), as in Word
//! (Word-measured 2026-11-27: an 8-ideograph line in a column 4.5 pt wider than it steps
//! 12 + 4.5/7 pt per character and ends at the margin; the paragraph's last line is not spread).
//!
//! The pinned test fonts have no CJK face, so ideographs are not 1 em wide here: every expected
//! value is computed from the same text laid out left-aligned.

use crate::*;
use wordcraft_doc::props::Align;
use wordcraft_doc::{Path, StoryRef};

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn first_para(l: &DocLayout) -> Arc<ParaLayout> {
    l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap()
}

/// A one-paragraph document in a column `width` pt wide, 12 pt text.
fn doc(text: &str, width: f32, align: Option<Align>, mode: u32) -> Document {
    let mut d = Document::from_text(text);
    d.settings.compat_mode = mode;
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width + 36.0;
    if let Ok(p) = d.para_mut(StoryRef::Body, &Path::top(0)) {
        p.props.align = align;
        p.props.space_after = Some(0.0);
        for r in &mut p.runs {
            r.props.size = Some(12.0);
        }
    }
    d
}

fn para(text: &str, width: f32, align: Option<Align>, mode: u32) -> Arc<ParaLayout> {
    first_para(&lay(&doc(text, width, align, mode)))
}

/// The x of each character of `text` on line `li`, from the line's first character (byte offsets
/// `offs`).
fn xs(pl: &ParaLayout, li: usize, offs: &[usize]) -> Vec<f32> {
    let x0 = pl.x_of(li, offs[0]).unwrap();
    offs.iter().map(|o| pl.x_of(li, *o).unwrap() - x0).collect()
}

/// Byte offsets of the first `n` characters of line `li`.
fn char_offs(pl: &ParaLayout, text: &str, li: usize, n: usize) -> Vec<usize> {
    let l = &pl.lines[li];
    text[l.start..].char_indices().take(n).map(|(i, _)| l.start + i).collect()
}

/// One ideograph's advance at 12 pt in the test fonts.
fn advance() -> f32 {
    let text = "春".repeat(4);
    let pl = para(&text, 400.0, None, 15);
    (pl.x_of(0, 3 * "春".len()).unwrap() - pl.x_of(0, 0).unwrap()) / 3.0
}

const SLACK: f32 = 4.5;

#[test]
fn a_justified_line_of_ideographs_is_spread_between_its_characters() {
    let adv = advance();
    let width = 8.0 * adv + SLACK;
    for mode in [15, 12] {
        let text = "春".repeat(20);
        let pl = para(&text, width, Some(Align::Justify), mode);
        assert_eq!(text[pl.lines[0].start..pl.lines[0].stop].chars().filter(|c| *c == '春').count(), 8, "mode {mode}: 8 a line");
        let x = xs(&pl, 0, &char_offs(&pl, &text, 0, 8));
        let step = adv + SLACK / 7.0;
        for (i, v) in x.iter().enumerate() {
            assert!((v - step * i as f32).abs() < 0.01, "mode {mode}: character {i} at {v}, expected {}: {x:?}", step * i as f32);
        }
        let end = x[7] + adv;
        assert!((end - width).abs() < 0.01, "mode {mode}: the last character ends at the margin: {end} vs {width}");
    }
}

#[test]
fn the_last_line_of_a_justified_ideograph_paragraph_is_not_spread() {
    let adv = advance();
    let width = 8.0 * adv + SLACK;
    let text = "春".repeat(20);
    let pl = para(&text, width, Some(Align::Justify), 15);
    let last = pl.lines.len() - 1;
    assert_eq!(last, 2, "8 + 8 + 4");
    let x = xs(&pl, last, &char_offs(&pl, &text, last, 4));
    for (i, v) in x.iter().enumerate() {
        assert!((v - adv * i as f32).abs() < 0.01, "character {i} at {v}: natural steps {x:?}");
    }
}

#[test]
fn a_trailing_space_hangs_and_the_ideographs_reach_the_margin() {
    let adv = advance();
    let width = 8.0 * adv + SLACK;
    let text = format!("{} abcdefghijklmnop 春春", "春".repeat(7));
    let pl = para(&text, width, Some(Align::Justify), 15);
    assert_eq!(text[pl.lines[0].start..pl.lines[0].stop].trim_end(), "春".repeat(7), "the Latin word goes to line 2");
    let x = xs(&pl, 0, &char_offs(&pl, &text, 0, 7));
    let step = adv + (width - 7.0 * adv) / 6.0;
    for (i, v) in x.iter().enumerate() {
        assert!((v - step * i as f32).abs() < 0.01, "character {i} at {v}, expected {}: {x:?}", step * i as f32);
    }
}

#[test]
fn a_mixed_line_spreads_both_spaces_and_ideograph_gaps() {
    let head = "春春春 Word 夏夏";
    let text = format!("{head}秋秋秋秋秋秋秋秋秋秋秋秋");
    let n = head.chars().count();
    let natural_pl = para(&text, 400.0, None, 15);
    let natural = xs(&natural_pl, 0, &char_offs(&natural_pl, &text, 0, n + 1));
    let width = natural[n] + 4.0;
    let pl = para(&text, width, Some(Align::Justify), 15);
    assert_eq!(&text[pl.lines[0].start..pl.lines[0].stop], head, "fixture: the line holds the head only");
    let x = xs(&pl, 0, &char_offs(&pl, &text, 0, n));
    // extra[i]: what the gap after character i gained.
    let extra: Vec<f32> = (0..n - 1).map(|i| (x[i + 1] - x[i]) - (natural[i + 1] - natural[i])).collect();
    // 春 春 春 ␠ W o r d ␠ 夏 夏 (extra[3] and extra[8] are the spaces' own advances)
    let e = extra[0];
    assert!(e > 0.05, "ideograph gaps widen: {extra:?}");
    assert!((extra[1] - e).abs() < 0.01 && (extra[9] - e).abs() < 0.01, "every ideograph gap gets the same: {extra:?}");
    for i in [4, 5, 6] {
        assert!(extra[i].abs() < 0.01, "letters of 'Word' don't spread: {extra:?}");
    }
    assert!(extra[3] > e && extra[8] > e, "each space gets more than an ideograph gap: {extra:?}");
    assert!(extra[2].abs() < 0.01, "mode 15: the gap between an ideograph and the space after it takes nothing: {extra:?}");
    let end = x[n - 1] + (natural[n] - natural[n - 1]);
    assert!((end - width).abs() < 0.05, "the line ends at the margin: {end} vs {width}");
}

#[test]
fn a_latin_line_without_spaces_is_not_spread() {
    let text = "abcdefghij".repeat(10);
    let left = para(&text, 100.0, None, 15);
    let just = para(&text, 100.0, Some(Align::Justify), 15);
    let n = text[left.lines[0].start..left.lines[0].stop].chars().count();
    assert_eq!(xs(&just, 0, &char_offs(&just, &text, 0, n)), xs(&left, 0, &char_offs(&left, &text, 0, n)));
}
