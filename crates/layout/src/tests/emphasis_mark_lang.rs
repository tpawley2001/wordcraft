//! Emphasis marks (`w:em`, ECMA-376 17.3.2.12) take the shape Word gives the run's East Asian
//! language (`w:lang/@w:eastAsia`). Measured 2026-11-30 in Microsoft 365 Word 16.0.20625's PDF
//! export of synthetic documents (SimSun 20 pt, modes 12 and 15 alike), ink edges at 720 dpi, in em:
//!
//! | mark | language | ink width x height | centre |
//! |---|---|---|---|
//! | dot | zh-CN, zh-SG | 0.1275 x 0.135 (the under-dot) | 0.309 below the baseline |
//! | dot | zh-TW, zh-HK, zh-MO | 0.200 x 0.205 | 0.905 above the baseline |
//! | dot | ko-KR | 0.095 x 0.100 | 0.916 above the baseline |
//! | circle | zh-TW, zh-HK, zh-MO | 0.215 x 0.215, stroke 0.03 | 0.885 above the baseline |
//!
//! Every mark is centred on the character. Japanese, English and untagged text, the comma in every
//! language and the under-dot in every language keep today's shapes (`emphasis_mark_shapes`).
use crate::display::{Draw, page_display};
use crate::*;
use wordcraft_doc::para_block;
use wordcraft_doc::props::EmphasisMark;

const SIZE: f32 = 20.0;

/// (baseline, ink box (left, top, right, bottom), stroke width or 0, centre of the letter) for one
/// paragraph "M" in Inter at [`SIZE`] with `mark` and East Asian language `lang`.
fn mark_of(mark: EmphasisMark, lang: Option<&str>) -> (f32, (f32, f32, f32, f32), f32, f32) {
    crate::test_fonts();
    let mut d = Document::new();
    let props =
        CharProps { font: Some("Inter".into()), size: Some(SIZE), emphasis: Some(mark), lang_ea: lang.map(Into::into), ..CharProps::default() };
    d.body = vec![para_block(Paragraph::with_text("M", props))];
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let page = l.pages.first().expect("one page");
    let draws = page_display(&d, page, &Default::default());
    let base = draws
        .iter()
        .find_map(|d| match d {
            Draw::Glyphs { glyphs, text, .. } if text.contains('M') => glyphs.first().map(|g| g.2),
            _ => None,
        })
        .expect("M is drawn");
    let mut found = None;
    for d in &draws {
        match d {
            Draw::Shape { rect, stroke, stroke_width, .. } => {
                let half = if stroke.is_some() { stroke_width / 2.0 } else { 0.0 };
                let ink = (rect.x - half, rect.y - half, rect.x + rect.w + half, rect.y + rect.h + half);
                found = Some((ink, if stroke.is_some() { *stroke_width } else { 0.0 }));
            }
            Draw::Path { segs, .. } => {
                let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for s in segs {
                    use wordcraft_doc::graphic::PathSeg as P;
                    let p = match *s {
                        P::Move(x, y) | P::Line(x, y) | P::Cubic(_, _, _, _, x, y) => (x, y),
                        P::Close => continue,
                    };
                    b = (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1));
                }
                found = Some((b, 0.0));
            }
            _ => {}
        }
    }
    let (ink, sw) = found.expect("the mark is drawn as a shape or a path");
    (base, ink, sw, untagged_centre())
}

/// The character centre: where the untagged dot (which Word centres on the letter) is centred.
fn untagged_centre() -> f32 {
    crate::test_fonts();
    let mut d = Document::new();
    let props = CharProps { font: Some("Inter".into()), size: Some(SIZE), emphasis: Some(EmphasisMark::Dot), ..CharProps::default() };
    d.body = vec![para_block(Paragraph::with_text("M", props))];
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let draws = page_display(&d, l.pages.first().expect("one page"), &Default::default());
    draws
        .iter()
        .find_map(|d| match d {
            Draw::Shape { rect, .. } => Some(rect.x + rect.w / 2.0),
            _ => None,
        })
        .expect("the untagged dot is drawn")
}

fn close(what: &str, got: f32, want: f32, tol: f32) {
    assert!((got - want).abs() <= tol, "{what}: got {got:.4} em, want {want:.4} em (± {tol})");
}

/// Checks a filled or stroked mark: width, height, centre from the letter's centre and centre
/// above the baseline (negative = below), all in em.
fn check(lang: &str, mark: EmphasisMark, w: f32, h: f32, above: f32) -> f32 {
    let (base, ink, sw, cx) = mark_of(mark, Some(lang));
    close(&format!("{lang} {mark:?} width"), (ink.2 - ink.0) / SIZE, w, 0.012);
    close(&format!("{lang} {mark:?} height"), (ink.3 - ink.1) / SIZE, h, 0.012);
    close(&format!("{lang} {mark:?} centre from the letter's centre"), ((ink.0 + ink.2) / 2.0 - cx) / SIZE, 0.0, 0.012);
    close(&format!("{lang} {mark:?} centre above the baseline"), (base - (ink.1 + ink.3) / 2.0) / SIZE, above, 0.02);
    sw
}

#[test]
fn simplified_chinese_dot_is_drawn_under_the_text() {
    for lang in ["zh-CN", "zh-SG", "zh-Hans", "ZH_cn"] {
        let sw = check(lang, EmphasisMark::Dot, 0.1275, 0.135, -0.309);
        assert_eq!(sw, 0.0, "{lang}: the dot is filled");
    }
}

#[test]
fn traditional_chinese_dot_is_bigger_and_lower() {
    for lang in ["zh-TW", "zh-HK", "zh-MO", "zh-Hant", "zh-Hant-TW"] {
        let sw = check(lang, EmphasisMark::Dot, 0.200, 0.205, 0.905);
        assert_eq!(sw, 0.0, "{lang}: the dot is filled");
    }
}

#[test]
fn korean_dot_is_smaller_and_lower() {
    for lang in ["ko-KR", "ko"] {
        let sw = check(lang, EmphasisMark::Dot, 0.095, 0.100, 0.916);
        assert_eq!(sw, 0.0, "{lang}: the dot is filled");
    }
}

#[test]
fn traditional_chinese_circle_is_a_bigger_lower_ring() {
    for lang in ["zh-TW", "zh-HK", "zh-MO"] {
        let sw = check(lang, EmphasisMark::Circle, 0.215, 0.215, 0.885);
        close(&format!("{lang} ring thickness"), sw / SIZE, 0.03, 0.006);
    }
}

#[test]
fn other_languages_keep_todays_marks() {
    // Japanese, English and Korean circles, every comma and every under-dot are what untagged text draws.
    let cases = [
        ("ja-JP", EmphasisMark::Dot),
        ("en-US", EmphasisMark::Dot),
        ("ja-JP", EmphasisMark::Circle),
        ("zh-CN", EmphasisMark::Circle),
        ("ko-KR", EmphasisMark::Circle),
        ("zh-TW", EmphasisMark::Comma),
        ("ko-KR", EmphasisMark::Comma),
        ("zh-CN", EmphasisMark::Comma),
        ("zh-TW", EmphasisMark::UnderDot),
        ("ko-KR", EmphasisMark::UnderDot),
    ];
    for (lang, mark) in cases {
        let (b0, i0, s0, _) = mark_of(mark, None);
        let (b1, i1, s1, _) = mark_of(mark, Some(lang));
        let rel = |b: f32, i: (f32, f32, f32, f32)| [i.0, i.1 - b, i.2, i.3 - b];
        let (a, z) = (rel(b0, i0), rel(b1, i1));
        for k in 0..4 {
            assert!((a[k] - z[k]).abs() < 0.01, "{lang} {mark:?}: ink edge {k} moved: {} -> {}", a[k], z[k]);
        }
        assert!((s0 - s1).abs() < 0.001, "{lang} {mark:?}: stroke changed");
    }
}
