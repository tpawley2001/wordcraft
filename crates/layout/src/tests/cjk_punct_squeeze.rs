//! `w:characterSpacingControl="compressPunctuation"` (ECMA-376 §17.15.1.18) in compatibility mode
//! 11: Word squeezes full-width punctuation only to pull ONE overrunning character onto the line
//! (plus any following characters that may not start a line, such as `。`), and only by the amount
//! that needs, spread evenly over the line's marks (each at most half its advance). Closing marks
//! lose their right half, opening marks their left half. A closing mark that overruns hangs under
//! `w:overflowPunct` instead, with nothing squeezed. Mode 15 and `doNotCompress` are unchanged.
//!
//! Measured on Microsoft 365 Word's PDFs of Chinese documents (SimSun 10.5 pt left-aligned, column
//! 22.843 em; 9 pt justified, column 46.68 em). The widths here are given in em of the test font's
//! ideograph advance, so the fixtures don't depend on the CJK fallback face being exactly 1 em.

use crate::*;
use wordcraft_doc::props::Align;
use wordcraft_doc::{CharSpacing, Path, StoryRef};

const CLOSING: &str = "、。，．；：）〕］｝〉》」』】”’";
const OPENING: &str = "（〔［｛〈《「『【“‘";

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// A one-paragraph document with a text column `width` pt wide at `size` pt.
fn doc(text: &str, width: f32, size: f32, align: Align, cs: CharSpacing, mode: u32) -> Document {
    let mut d = Document::from_text(text);
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width + 36.0;
    d.settings.char_spacing = cs;
    d.settings.compat_mode = mode;
    if let Ok(p) = d.para_mut(StoryRef::Body, &Path::top(0)) {
        p.props.align = Some(align);
        p.props.space_after = Some(0.0);
        for r in &mut p.runs {
            r.props.size = Some(size);
        }
    }
    d
}

struct Line {
    text: String,
    /// Each character of the first line with its x (page coordinates).
    xs: Vec<(char, usize, f32)>,
    /// x where the first line's last character ends.
    end: f32,
    right_margin: f32,
}

fn first_line(text: &str, width_em: f32, size: f32, align: Align, cs: CharSpacing, mode: u32) -> Line {
    let adv = advance(size);
    let d = doc(text, width_em * adv, size, align, cs, mode);
    let l = lay(&d);
    let (pl, x) =
        l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, x, .. } = it { Some((para.clone(), *x)) } else { None }).unwrap();
    let line = &pl.lines[0];
    let shown = text[line.start..line.stop].trim_end_matches('\n').to_string();
    let xs = shown.char_indices().map(|(i, c)| (c, line.start + i, pl.x_of(0, line.start + i).unwrap() + x)).collect();
    let end = pl.x_of(0, line.start + shown.len()).unwrap() + x;
    Line { text: shown, xs, end, right_margin: d.last_section.page_w - d.last_section.margin_right }
}

/// One ideograph's advance at `size` pt in the test fonts.
fn advance(size: f32) -> f32 {
    let text = "春".repeat(4);
    let d = doc(&text, 400.0, size, Align::Left, CharSpacing::DoNotCompress, 11);
    let l = lay(&d);
    let pl = l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap();
    (pl.x_of(0, 3 * "春".len()).unwrap() - pl.x_of(0, 0).unwrap()) / 3.0
}

/// How much narrower each squeezable mark on the line is than a plain ideograph (closing marks:
/// their own advance; opening marks: the advance of the character before them).
fn squeezes(line: &Line, adv: f32) -> Vec<(char, f32)> {
    let mut out = Vec::new();
    for k in 0..line.xs.len() {
        let (c, _, x) = line.xs[k];
        let next_x = line.xs.get(k + 1).map(|t| t.2).unwrap_or(line.end);
        if CLOSING.contains(c) && k + 1 < line.xs.len() {
            out.push((c, adv - (next_x - x)));
        } else if OPENING.contains(c) && k > 0 {
            out.push((c, adv - (x - line.xs[k - 1].2)));
        }
    }
    out
}

const LEFT_EM: f32 = 239.85 / 10.5;
const JUST_EM: f32 = 420.12 / 9.0;

fn count(s: &str) -> usize {
    s.chars().count()
}

#[test]
fn an_overrunning_ideograph_is_pulled_in_by_squeezing_the_commas() {
    let text = "春春哈巴谷爱神，但却很少有人像他这样，预备好与神进行对话";
    let l = first_line(text, LEFT_EM, 10.5, Align::Left, CharSpacing::CompressPunctuation, 11);
    assert_eq!(count(&l.text), 23, "{}", l.text);
    assert!(l.text.ends_with('与'), "{}", l.text);
    let adv = advance(10.5);
    let overrun = 23.0 * adv - LEFT_EM * adv;
    for (c, s) in squeezes(&l, adv) {
        assert!((s - overrun / 2.0).abs() < 0.05, "{c} squeezed by {s}, expected {}", overrun / 2.0);
    }
    assert!(l.end <= l.right_margin + 0.05, "{} vs {}", l.end, l.right_margin);
}

#[test]
fn do_not_compress_breaks_as_before() {
    let text = "春春哈巴谷爱神，但却很少有人像他这样，预备好与神进行对话";
    let l = first_line(text, LEFT_EM, 10.5, Align::Left, CharSpacing::DoNotCompress, 11);
    assert_eq!(count(&l.text), 22, "{}", l.text);
    let t = "章。除此之外，报考法律硕士的政法系统考生还须经省级主管部门签署推荐意见；报考公共管理硕士的政府部门工作";
    let l = first_line(t, JUST_EM, 9.0, Align::Justify, CharSpacing::DoNotCompress, 11);
    assert_eq!(count(&l.text), 46, "{}", l.text);
}

#[test]
fn squeezing_never_pulls_in_a_second_character() {
    let text = "神进行对话，质询神的作为是否公义。当然，在属灵生活中";
    let l = first_line(text, LEFT_EM, 10.5, Align::Left, CharSpacing::CompressPunctuation, 11);
    assert_eq!(count(&l.text), 23, "three marks could make room for 生 too, Word takes one: {}", l.text);
    assert!(l.text.ends_with('灵'), "{}", l.text);
    let adv = advance(10.5);
    let overrun = 23.0 * adv - LEFT_EM * adv;
    let sq = squeezes(&l, adv);
    assert_eq!(sq.len(), 3, "{sq:?}");
    for (c, s) in sq {
        assert!((s - overrun / 3.0).abs() < 0.05, "{c} squeezed by {s}, expected {}", overrun / 3.0);
    }
}

#[test]
fn a_justified_line_squeezes_just_enough_and_ends_at_the_margin() {
    let t = "章。除此之外，报考法律硕士的政法系统考生还须经省级主管部门签署推荐意见；报考公共管理硕士的政府部门工作";
    let l = first_line(t, JUST_EM, 9.0, Align::Justify, CharSpacing::CompressPunctuation, 11);
    assert_eq!(count(&l.text), 47, "{}", l.text);
    assert!(l.text.ends_with('府'), "{}", l.text);
    let adv = advance(9.0);
    let overrun = 47.0 * adv - JUST_EM * adv;
    for (c, s) in squeezes(&l, adv) {
        assert!((s - overrun / 3.0).abs() < 0.05, "{c} squeezed by {s}, expected {}", overrun / 3.0);
    }
    assert!((l.end - l.right_margin).abs() < 0.05, "{} vs {}", l.end, l.right_margin);
}

#[test]
fn a_following_full_stop_is_pulled_in_with_the_overrunning_character() {
    // Word's line had curly quotes in the East Asian font (full width); the test faces draw curly
    // quotes narrow, so corner brackets stand in for them: the same eight full-width marks.
    let t = "注册号；如无注册号，请填写证书上的「证书编号」或「学校编号」等由发证院校（科研单位）编排的号码。其他";
    let l = first_line(t, JUST_EM, 9.0, Align::Justify, CharSpacing::CompressPunctuation, 11);
    assert_eq!(count(&l.text), 48, "{}", l.text);
    assert!(l.text.ends_with("码。"), "{}", l.text);
    assert!(l.end <= l.right_margin + 0.05, "the full stop does not hang: {} vs {}", l.end, l.right_margin);
    let adv = advance(9.0);
    let overrun = 48.0 * adv - JUST_EM * adv;
    let sq = squeezes(&l, adv);
    assert_eq!(sq.len(), 8, "{sq:?}");
    let total: f32 = sq.iter().map(|t| t.1).sum();
    assert!((total - overrun).abs() < 0.3, "total squeeze {total} vs overrun {overrun}: {sq:?}");
    for (c, s) in sq {
        assert!(s > 0.0 && s <= adv / 2.0 + 0.01, "{c} squeezed by {s}");
    }
}

#[test]
fn a_closing_mark_that_overruns_hangs_instead_of_squeezing() {
    let t = "在神面前，当面质问神对人的举动是明显不合理的，下一个";
    let l = first_line(t, LEFT_EM, 10.5, Align::Left, CharSpacing::CompressPunctuation, 11);
    assert_eq!(count(&l.text), 23, "{}", l.text);
    assert!(l.text.ends_with('，'), "{}", l.text);
    let adv = advance(10.5);
    let (_, _, x4) = l.xs[4];
    let (_, _, x5) = l.xs[5];
    assert!(((x5 - x4) - adv).abs() < 0.05, "the first comma keeps its advance: {}", x5 - x4);
}

#[test]
fn mode_15_is_unchanged() {
    let text = "春春哈巴谷爱神，但却很少有人像他这样，预备好与神进行对话";
    let l = first_line(text, LEFT_EM, 10.5, Align::Left, CharSpacing::CompressPunctuation, 15);
    assert_eq!(count(&l.text), 22, "{}", l.text);
}
