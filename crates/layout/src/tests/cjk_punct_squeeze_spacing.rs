//! `w:characterSpacingControl="compressPunctuation"` (ECMA-376 §17.15.1.18) below mode 15: Word pulls the
//! first character that doesn't fit onto the line by squeezing the full-width marks before it only when it
//! overruns the line by half an em or less, and that em is an ideograph's advance WITH its character spacing
//! (`w:spacing`, doubled by Balance SBCS/DBCS width), not the bare font size.
//!
//! Measured in Microsoft 365 Word: SimSun 9 pt, left aligned, East Asian language zh-CN. `d` is how far the
//! first character that doesn't fit passes the right edge. Widths are given in pt of a 9 pt em and scaled by
//! the test font's ideograph advance.

use crate::*;
use wordcraft_doc::props::Align;
use wordcraft_doc::{CharProps, CharSpacing, Path, StoryRef};

/// Three commas in the first twelve characters, ideographs after them: the 21st and 22nd characters are
/// ideographs, so only the 21st can be pulled in.
const PROBE: &str = "一二三，四五六，七八九，十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九";
const L1: &str = "水仙为我国十大名花之一，我国民间的请供佳品，每过新年，人们都喜欢清供水仙，";
const REST: &str = "点缀做为年花。因水仙只用清水供养而不需土壤来培植。";

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn doc(text: &str, width: f32, spacing: Option<f32>, balance: bool, mode: u32, cs: CharSpacing) -> Document {
    let mut d = Document::from_text(text);
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width + 36.0;
    d.settings.char_spacing = cs;
    d.settings.compat_mode = mode;
    d.settings.balance_sbcs_dbcs_width = balance;
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.props.align = Some(Align::Left);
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
    let d = doc(&text, 400.0, None, true, 12, CharSpacing::DoNotCompress);
    let l = lay(&d);
    let pl = l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap();
    (pl.x_of(0, 3 * "春".len()).unwrap() - pl.x_of(0, 0).unwrap()) / 3.0
}

struct Line {
    text: String,
    xs: Vec<f32>,
    end: f32,
    right_margin: f32,
}

/// First line of `text` in a column `width_pt9` pt wide, with `spacing_pt9` pt spacing (pt of a 9 pt em).
fn first_line(text: &str, width_pt9: f32, spacing_pt9: f32, balance: bool, mode: u32) -> Line {
    let k = advance() / 9.0;
    let sp = (spacing_pt9 != 0.0).then_some(spacing_pt9 * k);
    let d = doc(text, width_pt9 * k, sp, balance, mode, CharSpacing::CompressPunctuation);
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

fn adv_at(l: &Line, i: usize) -> f32 {
    let next = l.xs.get(i + 1).copied().unwrap_or(l.end);
    next - l.xs[i]
}

/// (width, characters on the first line Word shows) for 21 ideograph advances `a` minus the overrun `d`.
fn check(spacing: f32, balance: bool, mode: u32, a: f32, cases: &[(f32, usize)]) {
    for &(d, want) in cases {
        let w = 21.0 * a - d;
        let l = first_line(PROBE, w, spacing, balance, mode);
        assert_eq!(n(&l.text), want, "spacing {spacing} balance {balance} mode {mode}, overrun {d}: {}", l.text);
        if want == 21 {
            assert!(l.end <= l.right_margin + 0.05, "overrun {d}: the pulled-in line ends at the margin: {} vs {}", l.end, l.right_margin);
        }
    }
}

#[test]
fn no_spacing_limit_is_half_the_font_size() {
    check(0.0, true, 12, 9.0, &[(4.4, 21), (4.6, 20)]);
}

#[test]
fn spacing_without_balance_counts_once_in_the_em() {
    // Advance 9.75: limit 4.875.
    check(0.75, false, 12, 9.75, &[(4.6, 21), (4.8, 21), (5.0, 20)]);
}

#[test]
fn spacing_with_balance_counts_twice_in_the_em() {
    // Advance 10.5: limit 5.25.
    check(0.75, true, 12, 10.5, &[(4.6, 21), (5.0, 21), (5.4, 20), (6.0, 20)]);
}

#[test]
fn mode_14_is_the_same() {
    check(0.75, true, 14, 10.5, &[(5.0, 21)]);
}

#[test]
fn mode_15_never_pulls_a_character_in() {
    check(0.0, true, 15, 9.0, &[(4.4, 20)]);
    check(0.75, true, 15, 10.5, &[(4.4, 20), (5.0, 20)]);
    check(0.75, false, 15, 9.75, &[(4.4, 20)]);
}

#[test]
fn spaced_list_line_from_a_real_file_fits_37_characters() {
    // SimSun 9 pt, 0.75 pt spacing, Balance on: 35 fit in 373.3 (367.5); 仙 overruns by 4.7 <= 5.25, the
    // comma after it can't start a line, the three commas before squeeze 15.2 pt between them.
    let k = advance() / 9.0;
    let l = first_line(&format!("{L1}{REST}"), 373.3, 0.75, true, 12);
    assert_eq!(n(&l.text), 37, "{}", l.text);
    assert!(l.text.ends_with('，'), "{}", l.text);
    assert!((l.end - l.right_margin).abs() <= 0.05, "ends at the margin: {} vs {}", l.end, l.right_margin);
    let full = 10.5 * k;
    let squeezed: Vec<f32> = [11, 21, 26].iter().map(|&i| full - adv_at(&l, i)).collect();
    let total: f32 = squeezed.iter().sum();
    assert!((total - 15.2 * k).abs() < 0.1, "squeezed {squeezed:?}, expected 15.2 in all");
    for s in &squeezed {
        assert!((s - 15.2 * k / 3.0).abs() < 0.05, "evenly: {squeezed:?}");
    }
}
