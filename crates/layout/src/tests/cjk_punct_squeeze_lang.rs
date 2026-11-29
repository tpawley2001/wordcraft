//! `w:characterSpacingControl="compressPunctuation"` (ECMA-376 §17.15.1.18) below mode 15 squeezes full-width
//! marks only in Chinese and Japanese text: with the marks' East Asian language (`w:lang w:eastAsia`,
//! §17.3.2.20) set to English, French or Korean, Word gives them no room and the character that doesn't fit
//! wraps. Text with no language keeps squeezing.
//!
//! Measured in Microsoft 365 Word (SimSun, a line with two `，` before an ideograph that overruns the line by a
//! quarter em; only the language changed between the cases). Widths are in pt of a 9 pt em, scaled by the
//! test font's ideograph advance.

use crate::*;
use wordcraft_doc::props::Align;
use wordcraft_doc::{CharProps, CharSpacing, Path, StoryRef};

/// Two `，`, then the ideograph that overruns.
const LINE: &str = "水仙为我国十大名花之一，我国民间的请供佳品每过新年人们都喜欢清供水仙，";
const REST: &str = "点缀做为年花。因水仙只用清水供养而不需土壤来培植。";

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn doc(text: &str, width: f32, lang_ea: Option<&str>, cs: CharSpacing) -> Document {
    let mut d = Document::from_text(text);
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width + 36.0;
    d.settings.char_spacing = cs;
    d.settings.compat_mode = 12;
    d.settings.balance_sbcs_dbcs_width = true;
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.props.align = Some(Align::Left);
    p.props.space_after = Some(0.0);
    let n = p.text.len();
    let lang: Option<Box<str>> = lang_ea.map(Into::into);
    p.format(0, n, &move |c: &mut CharProps| {
        c.font = Some("SimSun".into());
        c.font_ea = Some("SimSun".into());
        c.size = Some(9.0);
        c.lang_ea = lang.clone();
    })
    .unwrap();
    d
}

/// One ideograph's advance at 9 pt in the test fonts.
fn advance() -> f32 {
    let text = "春".repeat(4);
    let d = doc(&text, 400.0, None, CharSpacing::DoNotCompress);
    let l = lay(&d);
    let pl = l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap();
    (pl.x_of(0, 3 * "春".len()).unwrap() - pl.x_of(0, 0).unwrap()) / 3.0
}

struct Line {
    text: String,
    xs: Vec<f32>,
    end: f32,
    right_margin: f32,
    em: f32,
}

/// First line of LINE + REST in a column a quarter em short of LINE plus one ideograph.
fn first_line(lang_ea: Option<&str>) -> Line {
    let em = advance();
    let k = em / 9.0;
    let width = ((LINE.chars().count() + 1) as f32 * 9.0 - 2.25) * k;
    let text = format!("{LINE}{REST}");
    let d = doc(&text, width, lang_ea, CharSpacing::CompressPunctuation);
    let l = lay(&d);
    let (pl, x) =
        l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, x, .. } = it { Some((para.clone(), *x)) } else { None }).unwrap();
    let line = &pl.lines[0];
    let shown = text[line.start..line.stop].trim_end_matches('\n').to_string();
    let xs = shown.char_indices().map(|(i, _)| pl.x_of(0, line.start + i).unwrap() + x).collect();
    let end = pl.x_of(0, line.start + shown.len()).unwrap() + x;
    Line { text: shown, xs, end, right_margin: d.last_section.page_w - d.last_section.margin_right, em }
}

fn assert_pulled_in(lang: Option<&str>) {
    let l = first_line(lang);
    assert_eq!(l.text, format!("{LINE}点"), "lang {lang:?}: the overrunning ideograph is pulled in");
    assert!((l.end - l.right_margin).abs() < 0.05, "lang {lang:?}: line ends at the margin ({} vs {})", l.end, l.right_margin);
}

fn assert_wrapped(lang: &str) {
    let l = first_line(Some(lang));
    assert_eq!(l.text, LINE, "lang {lang}: the overrunning ideograph wraps");
    for (i, ch) in l.text.chars().enumerate() {
        if ch == '，' {
            let next = l.xs.get(i + 1).copied().unwrap_or(l.end);
            let adv = next - l.xs[i];
            assert!((adv - l.em).abs() < 0.05, "lang {lang}: '，' at {i} keeps its full advance ({adv} vs em {})", l.em);
        }
    }
}

#[test]
fn chinese_and_japanese_text_squeezes() {
    for lang in ["zh-CN", "zh-TW", "zh-HK", "ja-JP"] {
        assert_pulled_in(Some(lang));
    }
}

#[test]
fn language_tags_match_case_insensitively_and_without_region() {
    for lang in ["zh", "ja", "ZH-cn", "zh-SG"] {
        assert_pulled_in(Some(lang));
    }
}

#[test]
fn text_with_no_language_still_squeezes() {
    assert_pulled_in(None);
}

#[test]
fn english_french_and_korean_text_does_not_squeeze() {
    for lang in ["en-US", "fr-FR", "ko-KR"] {
        assert_wrapped(lang);
    }
}
