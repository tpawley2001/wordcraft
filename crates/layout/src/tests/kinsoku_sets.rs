//! Kinsoku sets by East Asian language and document setting (Word-measured, Microsoft 365, compat
//! mode 15): a column exactly ten full-width characters plus half a point wide, so the eleventh
//! character wraps. `あいうえおかきくけこ` + X + `さしす`: a line may start with X when line 2
//! starts with X, not when こ goes down with it. `あいうえおかきくけ` + X + `こさしす`: a line may end
//! with X when line 2 starts with こ, not when X goes down.

use crate::*;
use wordcraft_doc::{Align, KinsokuCustom, KinsokuSettings, StoryRef};

const HEAD_START: &str = "あいうえおかきくけこ";
const HEAD_END: &str = "あいうえおかきくけ";

fn doc(text: &str, width: f32, lang_ea: Option<&str>, kinsoku: &KinsokuSettings) -> Document {
    let mut d = Document::from_text(text);
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width + 36.0;
    d.settings.compat_mode = 15;
    d.settings.kinsoku = kinsoku.clone();
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.props.align = Some(Align::Left);
    // The kinsoku push-out, not a hanging closing mark.
    p.props.overflow_punct = Some(false);
    let n = p.text.len();
    let lang: Option<Box<str>> = lang_ea.map(Into::into);
    p.format(0, n, &move |c: &mut CharProps| {
        c.font = Some("MS Mincho".into());
        c.font_ea = Some("MS Mincho".into());
        c.size = Some(10.5);
        c.lang_ea = lang.clone();
    })
    .unwrap();
    d
}

fn first_para(d: &Document) -> Arc<ParaLayout> {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap()
}

/// The first character of line 2 of `text` in a column as wide as its first `fit` characters plus
/// half a point (measured in the test fonts, not assumed).
fn second_line_head(text: &str, fit: usize, lang: Option<&str>, k: &KinsokuSettings) -> Option<char> {
    let wide = first_para(&doc(text, 2000.0, lang, k));
    let at = text.char_indices().nth(fit).map_or(text.len(), |(i, _)| i);
    let width = wide.x_of(0, at).unwrap() - wide.x_of(0, 0).unwrap() + 0.5;
    let pl = first_para(&doc(text, width, lang, k));
    pl.lines.get(1).and_then(|l| text.get(l.start..)).and_then(|s| s.chars().next())
}

/// Whether a line may start with `x`.
fn may_start(x: char, lang: Option<&str>, k: &KinsokuSettings) -> bool {
    let text = format!("{HEAD_START}{x}さしす");
    match second_line_head(&text, 10, lang, k) {
        Some(c) if c == x => true,
        Some('こ') => false,
        other => panic!("{x} in {lang:?}: line 2 starts with {other:?}"),
    }
}

/// Whether a line may end with `x`.
fn may_end(x: char, lang: Option<&str>, k: &KinsokuSettings) -> bool {
    let text = format!("{HEAD_END}{x}こさしす");
    match second_line_head(&text, 10, lang, k) {
        Some('こ') => true,
        Some(c) if c == x => false,
        other => panic!("{x} in {lang:?}: line 2 starts with {other:?}"),
    }
}

const STARTS: [char; 9] = ['っ', 'ー', 'ゃ', '、', '々', '・', '｡', '〗', '～'];
const ENDS: [char; 3] = ['「', '｢', '〖'];

/// Check every probe character against `starts` / `ends` (true = allowed).
fn check(lang: Option<&str>, k: &KinsokuSettings, starts: [bool; 9], ends: [bool; 3]) {
    for (x, ok) in STARTS.into_iter().zip(starts) {
        assert_eq!(may_start(x, lang, k), ok, "{lang:?} {k:?}: may a line start with {x}?");
    }
    for (x, ok) in ENDS.into_iter().zip(ends) {
        assert_eq!(may_end(x, lang, k), ok, "{lang:?} {k:?}: may a line end with {x}?");
    }
}

fn strict() -> KinsokuSettings {
    KinsokuSettings { strict: true, custom: Vec::new() }
}

fn custom(no_start: &str, no_end: &str) -> KinsokuSettings {
    KinsokuSettings {
        strict: false,
        custom: vec![KinsokuCustom { lang: "ja-JP".into(), no_start: Some(no_start.into()), no_end: Some(no_end.into()) }],
    }
}

//                                   っ     ー     ゃ     、     々     ・     ｡     〗     ～
const JA_STANDARD: [bool; 9] = [true, true, true, false, false, false, false, true, true];
const JA_STRICT: [bool; 9] = [false, false, false, false, false, false, false, true, true];
const ZH: [bool; 9] = [true, true, true, false, true, true, true, false, false];
const OPEN: [bool; 9] = [true; 9];

#[test]
fn japanese_standard_lets_small_kana_and_the_prolonged_mark_start_a_line() {
    crate::test_fonts();
    let k = KinsokuSettings::default();
    check(Some("ja-JP"), &k, JA_STANDARD, [false, false, true]);
    // No East Asian language anywhere: the Japanese standard set.
    check(None, &k, JA_STANDARD, [false, false, true]);
}

#[test]
fn japanese_strict_keeps_small_kana_and_the_prolonged_mark_off_a_line_start() {
    crate::test_fonts();
    check(Some("ja-JP"), &strict(), JA_STRICT, [false, false, true]);
}

#[test]
fn chinese_uses_the_chinese_set_with_or_without_strict() {
    crate::test_fonts();
    for k in [KinsokuSettings::default(), strict()] {
        check(Some("zh-CN"), &k, ZH, [false, true, false]);
    }
}

#[test]
fn a_non_cjk_east_asian_language_takes_no_lists() {
    crate::test_fonts();
    check(Some("en-US"), &KinsokuSettings::default(), OPEN, [true; 3]);
}

#[test]
fn custom_lists_replace_the_japanese_defaults() {
    crate::test_fonts();
    let k = custom("っ", "$");
    // Only っ is kept off a line start; 「 may end a line.
    check(Some("ja-JP"), &k, [false, true, true, true, true, true, true, true, true], [true; 3]);
    let k = custom("ー", "あ");
    check(Some("ja-JP"), &k, [true, false, true, true, true, true, true, true, true], [true; 3]);
}

#[test]
fn strict_wins_over_custom_lists_for_japanese() {
    crate::test_fonts();
    let mut k = custom("っ", "$");
    k.strict = true;
    check(Some("ja-JP"), &k, JA_STRICT, [false, false, true]);
}
