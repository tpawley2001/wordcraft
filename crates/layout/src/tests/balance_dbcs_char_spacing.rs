//! Balance SBCS characters and DBCS characters (`w:balanceSingleByteDoubleByteWidth`, ECMA-376
//! Part 1 §17.15.3.1, `Settings::balance_sbcs_dbcs_width`) and character spacing (`w:spacing`,
//! §17.3.2.35): with the flag on, a double-byte (full-width) character takes its run's character
//! spacing twice; a single-byte one (Latin, half-width forms) once, as without the flag.
//!
//! Measured in Microsoft 365 Word on synthetic .docx files (SimSun 9 pt, PDF export): ideographs
//! with 0.75 pt spacing advance 10.50 pt with the flag and 9.75 without; 5 pt -> 19.00; -0.5 pt ->
//! 8.00; full-width punctuation and full-width Latin (U+FF01-FF5E) with 2 pt -> 13.00; half-width
//! katakana and Latin letters keep a single 2 pt; compatibility modes 12, 14 and 15 alike.
//! Assertions compare against the same layout with the flag off, never against font metrics.

use crate::*;

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn first_para(l: &DocLayout) -> Arc<ParaLayout> {
    l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap()
}

/// One paragraph of `text`, SimSun `size` pt for every script, `spacing` pt character spacing.
fn doc(text: &str, size: f32, spacing: Option<f32>, balance: bool, mode: u32) -> Document {
    let mut d = Document::from_text(text);
    d.settings.balance_sbcs_dbcs_width = balance;
    d.settings.compat_mode = mode;
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    let n = p.text.len();
    p.format(0, n, &move |c: &mut CharProps| {
        c.font = Some("SimSun".into());
        c.font_ea = Some("SimSun".into());
        c.size = Some(size);
        c.spacing = spacing;
    })
    .unwrap();
    d
}

/// (character, advance) of each visible cluster of the first paragraph.
fn advances(d: &Document) -> Vec<(String, f32)> {
    let text = d.body.first().and_then(|b| b.as_para()).unwrap().text.clone();
    let pl = first_para(&lay(d));
    pl.clusters.iter().filter_map(|c| text.get(c.start..c.end).filter(|s| !s.is_empty()).map(|s| (s.to_string(), c.adv))).collect()
}

/// With the flag on, each character's advance is the flag-off advance plus `extra(char)`.
fn check(text: &str, spacing: f32, mode: u32, extra: impl Fn(char) -> f32) {
    crate::test_fonts();
    let on = advances(&doc(text, 9.0, Some(spacing), true, mode));
    let off = advances(&doc(text, 9.0, Some(spacing), false, mode));
    assert_eq!(on.len(), off.len(), "{text:?}: {on:?} / {off:?}");
    for ((s, a_on), (_, a_off)) in on.iter().zip(&off) {
        let c = s.chars().next().unwrap();
        let want = a_off + extra(c);
        assert!((a_on - want).abs() < 0.01, "{text:?} spacing {spacing} mode {mode}: {s:?} is {a_on}, want {want} (flag off {a_off})");
    }
}

#[test]
fn balance_dbcs_ideographs_take_the_spacing_twice() {
    for mode in [12, 14, 15] {
        check("水仙为我国十大名花之一", 0.75, mode, |_| 0.75);
        check("水仙为我国十大名花之一", 5.0, mode, |_| 5.0);
        check("水仙为我国十大名花之一", -0.5, mode, |_| -0.5);
    }
}

#[test]
fn balance_dbcs_full_width_punctuation_and_latin_take_it_twice() {
    check("水，仙。为《我》国", 2.0, 15, |_| 2.0);
    check("ａｂｃｄｅ１２３", 2.0, 15, |_| 2.0);
}

#[test]
fn balance_dbcs_half_width_and_latin_characters_take_it_once() {
    check("ｱｲｳｴｵ", 2.0, 15, |_| 0.0);
    check("abcdefghij", 2.0, 15, |_| 0.0);
}

#[test]
fn balance_dbcs_no_spacing_changes_nothing() {
    crate::test_fonts();
    let on = advances(&doc("水仙为我国", 9.0, None, true, 15));
    let off = advances(&doc("水仙为我国", 9.0, None, false, 15));
    assert_eq!(on, off);
}

#[test]
fn balance_dbcs_flag_off_takes_the_spacing_once() {
    crate::test_fonts();
    let spaced = advances(&doc("水仙为我国", 9.0, Some(0.75), false, 15));
    let plain = advances(&doc("水仙为我国", 9.0, None, false, 15));
    for ((s, a), (_, b)) in spaced.iter().zip(&plain) {
        assert!((a - b - 0.75).abs() < 0.01, "{s:?}: {a} vs {b}");
    }
}

#[test]
fn balance_dbcs_a_spaced_ideograph_line_breaks_earlier() {
    crate::test_fonts();
    let text: String = "水仙为我国十大名花之一".chars().cycle().take(120).collect();
    let count = |balance: bool| {
        let d = doc(&text, 9.0, Some(1.0), balance, 15);
        let w = d.last_section.text_width();
        let pl = first_para(&lay(&d));
        let line = &pl.lines[0];
        // A single ideograph's advance without the flag (glyph + 1 pt).
        let adv = pl.clusters[0].adv;
        (line.c1 - line.c0, w, adv)
    };
    let (n_off, w, adv_off) = count(false);
    let (n_on, _, _) = count(true);
    // Every character is the same ideograph width, so a line holds as many as fit.
    let fit = |a: f32| ((w + 0.01) / a).floor() as usize;
    assert_eq!(n_off, fit(adv_off), "flag off: width {w}, advance {adv_off}");
    assert_eq!(n_on, fit(adv_off + 1.0), "flag on: width {w}, advance {}", adv_off + 1.0);
    assert!(n_on < n_off);
}
