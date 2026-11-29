//! `w:characterSpacingControl="compressPunctuation"` (ECMA-376 §17.15.1.18) below mode 15: Word pulls the
//! first character that doesn't fit onto the line by squeezing full-width marks only when that character
//! overruns the line by half an em or less (the characters that may not start a line after it may then add
//! more, up to the marks' room). A closing mark that overruns hangs when it overruns by half an em or less;
//! when it overruns by more, the marks before it squeeze it in if they have the room, else it hangs.
//!
//! Measured in Microsoft 365 Word (SimSun 9 pt, no compatibility mode, left and justified alike). Widths are
//! given in pt of a 9 pt em and scaled by the test font's ideograph advance.

use crate::*;
use wordcraft_doc::props::Align;
use wordcraft_doc::{CharProps, CharSpacing, Path, StoryRef};

const L1: &str = "水仙为我国十大名花之一，我国民间的请供佳品，每过新年，人们都喜欢清供水仙，";
const L2: &str = "水仙为我国十大名花之一，我国民间的请供佳品每过新年人们都喜欢清供水仙，";
const L3: &str = "水仙为我国十大名花之一我国民间的请供佳品每过新年人们都喜欢清供水仙，";
const REST: &str = "点缀做为年花。因水仙只用清水供养而不需土壤来培植。";

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn doc(text: &str, width: f32, spacing: Option<f32>, align: Align, cs: CharSpacing) -> Document {
    let mut d = Document::from_text(text);
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width + 36.0;
    d.settings.char_spacing = cs;
    d.settings.compat_mode = 12;
    d.settings.balance_sbcs_dbcs_width = true;
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.props.align = Some(align);
    p.props.space_after = Some(0.0);
    let n = p.text.len();
    p.format(0, n, &move |c: &mut CharProps| {
        c.font = Some("SimSun".into());
        c.font_ea = Some("SimSun".into());
        c.size = Some(9.0);
        c.spacing = spacing;
    })
    .unwrap();
    d
}

/// One ideograph's advance at 9 pt with no spacing in the test fonts.
fn advance() -> f32 {
    let text = "春".repeat(4);
    let d = doc(&text, 400.0, None, Align::Left, CharSpacing::DoNotCompress);
    let l = lay(&d);
    let pl = l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap();
    (pl.x_of(0, 3 * "春".len()).unwrap() - pl.x_of(0, 0).unwrap()) / 3.0
}

struct Line {
    text: String,
    /// x of each character of the first line (page coordinates).
    xs: Vec<f32>,
    end: f32,
    right_margin: f32,
}

/// First line of `text` in a column `width_pt9` pt wide (pt of a 9 pt em), `spacing_pt9` pt spacing likewise.
fn first_line(text: &str, width_pt9: f32, spacing_pt9: f32, align: Align) -> Line {
    let k = advance() / 9.0;
    let sp = (spacing_pt9 != 0.0).then_some(spacing_pt9 * k);
    let d = doc(text, width_pt9 * k, sp, align, CharSpacing::CompressPunctuation);
    let l = lay(&d);
    let (pl, x) =
        l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, x, .. } = it { Some((para.clone(), *x)) } else { None }).unwrap();
    let line = &pl.lines[0];
    let shown = text[line.start..line.stop].trim_end_matches('\n').to_string();
    let xs = shown.char_indices().map(|(i, _)| pl.x_of(0, line.start + i).unwrap() + x).collect();
    let end = pl.x_of(0, line.start + shown.len()).unwrap() + x;
    Line { text: shown, xs, end, right_margin: d.last_section.page_w - d.last_section.margin_right }
}

fn n(s: &str) -> usize {
    s.chars().count()
}

/// Advance of the character at char index `i` of the line.
fn adv_at(l: &Line, i: usize) -> f32 {
    let next = l.xs.get(i + 1).copied().unwrap_or(l.end);
    next - l.xs[i]
}

#[test]
fn an_ideograph_overrunning_by_half_an_em_or_less_is_pulled_in() {
    let t = format!("{L1}{REST}");
    for w in [341.0, 340.0, 339.0, 338.0, 337.5] {
        for align in [Align::Left, Align::Justify] {
            let l = first_line(&t, w, 0.0, align);
            assert_eq!(n(&l.text), 38, "width {w}: {}", l.text);
            assert!(l.text.ends_with('点'), "width {w}: {}", l.text);
            assert!(l.end <= l.right_margin + 0.05, "width {w}: {} vs {}", l.end, l.right_margin);
        }
    }
}

#[test]
fn an_ideograph_overrunning_by_more_than_half_an_em_wraps_though_the_marks_have_room() {
    let t = format!("{L1}{REST}");
    for w in [337.0, 336.0, 334.0] {
        for align in [Align::Left, Align::Justify] {
            let l = first_line(&t, w, 0.0, align);
            assert_eq!(n(&l.text), 37, "width {w}: four commas could make 18 pt of room, Word wraps: {}", l.text);
            assert!(l.text.ends_with('，'), "width {w}: {}", l.text);
        }
    }
}

#[test]
fn the_limit_is_the_same_with_two_commas() {
    let t = format!("{L2}{REST}");
    for w in [323.0, 322.0, 321.0, 319.5] {
        let l = first_line(&t, w, 0.0, Align::Left);
        assert_eq!(n(&l.text), 36, "width {w}: {}", l.text);
        assert!(l.text.ends_with('点'), "width {w}: {}", l.text);
    }
    let l = first_line(&t, 318.0, 0.0, Align::Left);
    assert_eq!(n(&l.text), 35, "{}", l.text);
    assert!(l.text.ends_with('，'), "{}", l.text);
}

#[test]
fn a_comma_overrunning_by_half_an_em_or_less_hangs() {
    let t = format!("{L1}{REST}");
    let k = advance() / 9.0;
    for w in [331.35, 330.0] {
        let l = first_line(&t, w, 0.0, Align::Left);
        assert_eq!(n(&l.text), 37, "width {w}: {}", l.text);
        assert!(l.text.ends_with('，'), "width {w}: {}", l.text);
        assert!(l.end > l.right_margin + 0.5, "width {w}: the comma hangs: {} vs {}", l.end, l.right_margin);
        for i in [11, 21, 26] {
            assert!((adv_at(&l, i) - 9.0 * k).abs() < 0.05, "width {w}: comma {i} keeps its advance, got {}", adv_at(&l, i));
        }
    }
}

#[test]
fn a_comma_overrunning_by_more_is_squeezed_in_by_the_marks_before_it() {
    let t = format!("{L1}{REST}");
    let k = advance() / 9.0;
    for w in [327.0, 325.0] {
        let l = first_line(&t, w, 0.0, Align::Left);
        assert_eq!(n(&l.text), 37, "width {w}: {}", l.text);
        assert!(l.text.ends_with('，'), "width {w}: {}", l.text);
        assert!((l.end - l.right_margin).abs() <= 0.05, "width {w}: ends at the margin: {} vs {}", l.end, l.right_margin);
        let squeezed: f32 = [11, 21, 26].iter().map(|&i| 9.0 * k - adv_at(&l, i)).sum();
        assert!((squeezed - (333.0 - w) * k).abs() < 0.1, "width {w}: squeezed {squeezed}, expected {}", (333.0 - w) * k);
    }
}

#[test]
fn a_comma_with_no_marks_before_it_hangs_however_far_it_overruns() {
    let t = format!("{L3}{REST}");
    for w in [300.0, 298.0] {
        let l = first_line(&t, w, 0.0, Align::Left);
        assert_eq!(n(&l.text), 34, "width {w}: {}", l.text);
        assert!(l.text.ends_with('，'), "width {w}: {}", l.text);
        assert!(l.end > l.right_margin + 0.5, "width {w}: {} vs {}", l.end, l.right_margin);
    }
}

#[test]
fn with_expanded_spacing_the_limit_uses_the_spaced_advances() {
    let t = format!("{L1}{REST}");
    // 0.5 pt spacing, Balance SBCS/DBCS on: full-width advance 10 pt. 仙 overruns by 2, 仙， by 12 <= 13.5 room.
    let l = first_line(&t, 358.0, 0.5, Align::Left);
    assert_eq!(n(&l.text), 37, "{}", l.text);
    assert!(l.text.ends_with('，'), "{}", l.text);
    assert!(l.end <= l.right_margin + 0.05, "{} vs {}", l.end, l.right_margin);
    // 0.75 pt: advance 10.5. 35 fit at 367.5; 仙 overruns by 10.5 / 8.5 -> wraps; at 364.5 水 overruns by 3 -> in.
    for w in [367.5, 369.5, 364.5] {
        let l = first_line(&t, w, 0.75, Align::Left);
        assert_eq!(n(&l.text), 35, "width {w}: {}", l.text);
        assert!(l.text.ends_with('水'), "width {w}: {}", l.text);
    }
}
