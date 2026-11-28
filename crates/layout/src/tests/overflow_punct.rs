//! `w:overflowPunct` (ECMA-376 §17.3.1.21, on when unset): a closing punctuation mark that is the
//! first character not fitting on a line hangs past the right margin instead of pulling the
//! character before it down to the next line. A run of two or more closing marks does not hang
//! (kinsoku push-out as before), so no line starts with a closing mark either way.
//!
//! Measured in Microsoft 365 Word on a two-column zh-CN document (columns 240.6 pt, 10 pt text):
//! a line whose 25th character is `，` holds 25 characters with the mark past the margin; a line
//! whose 25th character is an ideograph holds 24.
//!
//! Note for the implementation: `tests/cjk.rs::wrapped_japanese_line_does_not_start_with_full_stop`
//! tests the kinsoku push-out with overflowPunct left unset; once marks hang by default it must set
//! `overflow_punct = Some(false)` in its `wrap` helper to keep testing the push-out (the hanging
//! case is tested here).

use crate::*;
use wordcraft_doc::props::Align;
use wordcraft_doc::{Path, StoryRef};

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn first_para(l: &DocLayout) -> Arc<ParaLayout> {
    l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap()
}

/// A one-paragraph document in a column `width` pt wide at `size` pt.
fn doc(text: &str, width: f32, size: f32, overflow: Option<bool>, align: Option<Align>) -> Document {
    let mut d = Document::from_text(text);
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width + 36.0;
    if let Ok(p) = d.para_mut(StoryRef::Body, &Path::top(0)) {
        p.props.overflow_punct = overflow;
        p.props.align = align;
        p.props.space_after = Some(0.0);
        for r in &mut p.runs {
            r.props.size = Some(size);
        }
    }
    d
}

/// The text of each line.
fn lines(text: &str, width: f32, size: f32, overflow: Option<bool>, align: Option<Align>) -> Vec<String> {
    let pl = first_para(&lay(&doc(text, width, size, overflow, align)));
    pl.lines.iter().map(|l| text.get(l.start..l.stop).unwrap_or("").trim_end_matches('\n').to_string()).collect()
}

const W: f32 = 72.0;

/// One ideograph's advance at `size` pt in the test fonts (the CJK fallback face need not be 1 em).
fn advance(size: f32) -> f32 {
    let text = "春".repeat(4);
    let pl = first_para(&lay(&doc(&text, 400.0, size, None, None)));
    (pl.x_of(0, 3 * "春".len()).unwrap() - pl.x_of(0, 0).unwrap()) / 3.0
}

/// How many ideographs fit on a line of the narrow test column (12 pt).
fn capacity() -> usize {
    let l = lines(&"春".repeat(40), W, 12.0, None, None);
    l[0].chars().count()
}

#[test]
fn a_comma_that_does_not_fit_hangs_by_default() {
    let n = capacity();
    assert!(n >= 3, "fixture needs at least three characters a line, got {n}");
    let text = format!("{}，{}", "春".repeat(n), "夏".repeat(5));
    let l = lines(&text, W, 12.0, None, None);
    assert_eq!(l[0], format!("{}，", "春".repeat(n)), "the comma hangs on line 1: {l:?}");
    assert_eq!(l[1], "夏".repeat(5), "{l:?}");
}

#[test]
fn with_overflow_punct_off_the_character_before_moves_down() {
    let n = capacity();
    let text = format!("{}，{}", "春".repeat(n), "夏".repeat(5));
    let l = lines(&text, W, 12.0, Some(false), None);
    assert_eq!(l[0], "春".repeat(n - 1), "{l:?}");
    assert!(l[1].starts_with("春，"), "{l:?}");
}

#[test]
fn a_run_of_closing_marks_does_not_hang() {
    let n = capacity();
    for marks in ["。」", "）。", "」）。"] {
        let text = format!("{}{marks}{}", "春".repeat(n), "夏".repeat(3));
        let l = lines(&text, W, 12.0, None, None);
        assert_eq!(l[0], "春".repeat(n - 1), "{marks}: push-out as with overflowPunct off: {l:?}");
        assert!(l[1].starts_with(&format!("春{marks}")), "{marks}: {l:?}");
        for line in &l[1..] {
            let c = line.chars().next().unwrap_or(' ');
            assert!(!"。」）、，".contains(c), "{marks}: no line starts with a closing mark: {l:?}");
        }
    }
}

/// The reviewer's case on storytold/wordcraft#3462: `漢字漢字。」あ` at a four-character width.
#[test]
fn four_character_column_keeps_the_mark_run_together() {
    let n = capacity();
    let width = W * 4.0 / n as f32 + 0.5;
    let l = lines("漢字漢字。」あ", width, 12.0, None, None);
    assert!(l.iter().skip(1).all(|s| !s.starts_with('」') && !s.starts_with('。')), "{l:?}");
}

/// Justified and right-aligned lines are measured without the hanging mark: the last ideograph
/// ends at the margin. Right-aligned ideographs keep their natural advance; a justified line of
/// ideographs is spread between its characters to the margin (Word-measured, #3401), and the
/// hanging mark takes no share of the spread.
#[test]
fn alignment_ignores_the_hanging_mark() {
    let n = capacity();
    let text = format!("{}，{}", "春".repeat(n), "夏".repeat(5));
    for align in [Align::Justify, Align::Right] {
        let d = doc(&text, W, 12.0, None, Some(align));
        let l = lay(&d);
        let (pl, x) =
            l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, x, .. } = it { Some((para.clone(), *x)) } else { None }).unwrap();
        let line = &pl.lines[0];
        let comma = text.find('，').unwrap();
        assert_eq!(line.stop, comma + '，'.len_utf8(), "{align:?}: the comma is on line 1");
        let first = pl.x_of(0, 0).unwrap() + x;
        let comma_x = pl.x_of(0, comma).unwrap() + x;
        let per = (comma_x - first) / n as f32;
        let adv = advance(12.0);
        let right_edge = d.last_section.page_w - d.last_section.margin_right;
        if align == Align::Right {
            assert!((per - adv).abs() < 0.05, "{align:?}: ideographs at their natural {adv} pt advance (not squeezed for the mark), got {per}");
            assert!((comma_x - right_edge).abs() < 0.6, "{align:?}: the last ideograph ends at the margin ({comma_x} vs {right_edge})");
        } else {
            // Justified: the line starts at the left margin and its n ideographs are spread over
            // their n - 1 gaps so the last one ends at the margin; the comma hangs past it.
            let left = d.last_section.margin_left;
            assert!((first - left).abs() < 0.05, "{align:?}: the line starts at the margin ({first} vs {left})");
            assert!(per >= adv - 0.05, "{align:?}: never squeezed for the mark ({per} vs {adv})");
            assert!((comma_x - right_edge).abs() < 0.05, "{align:?}: the last ideograph ends at the margin ({comma_x} vs {right_edge})");
            let last = pl.x_of(0, comma - '春'.len_utf8()).unwrap() + x;
            assert!((comma_x - last - adv).abs() < 0.05, "{align:?}: the last ideograph keeps its advance, the gaps take the slack");
        }
    }
}

/// Word-measured: 240.6 pt column, 10 pt Chinese text, i.e. room for 24 ideographs plus 0.6 pt.
/// The column here is 24 of the test face's advances plus 0.6 pt, so it holds 24 the same way.
#[test]
fn word_measured_chinese_lines() {
    let width = 24.0 * advance(10.0) + 0.6;
    let probe = lines(&"春".repeat(40), width, 10.0, None, None);
    assert_eq!(probe[0].chars().count(), 24, "precondition: 24 ideographs a line at 10 pt");
    let a = "中，大部分信徒都会遭遇怀疑神、质问神的时刻。然而，很少人会像乔布那样公开地与神争辩";
    let l = lines(a, width, 10.0, None, None);
    assert_eq!(l[0], "中，大部分信徒都会遭遇怀疑神、质问神的时刻。然而，", "{l:?}");
    let b = "进行对话，质询神的作为是否公义。当然，在属灵生活中，大部分信徒";
    let l = lines(b, width, 10.0, None, None);
    assert_eq!(l[0], "进行对话，质询神的作为是否公义。当然，在属灵生活", "{l:?}");
}
