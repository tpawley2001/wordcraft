//! A missing font is looked up by the script of its name: Word for Microsoft 365 (English install)
//! draws a missing font whose name has a Chinese ideograph (`仿宋_GB2312`, `方正书宋`) in Microsoft
//! YaHei and one with a Korean (Hangul) name in Malgun Gothic, whatever the font table's charset,
//! family and pitch, and ignores a font table alternate that isn't there either. Names in Latin
//! letters only, full-width Latin or kana only stay with the Calibri rule. Measured in Word: the
//! face its PDF embeds for a ten-row table of `2014 12` cells in each font.

use crate::{Document, LayoutCache, LayoutOptions, Placed, layout};
use wordcraft_doc::props::LineSpacing;

/// 120 one-line paragraphs in `font` (Latin and East Asian slots): (lines on page 1, pages).
fn lay(font: &str) -> (usize, usize) {
    let chr = wordcraft_doc::CharProps { font: Some(font.into()), font_ea: Some(font.into()), size: Some(10.0), ..Default::default() };
    let mut d = Document::new();
    d.body = (1..=120)
        .map(|i| {
            let mut p = wordcraft_doc::Paragraph::with_text(&format!("L{i:03} 2014 12 中文"), chr.clone());
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
            wordcraft_doc::para_block(p)
        })
        .collect();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let lines = l.pages.first().map_or(0, |p| p.items.iter().map(|it| if let Placed::Lines { l0, l1, .. } = it { l1 - l0 } else { 0 }).sum());
    (lines, l.pages.len())
}

#[test]
fn a_missing_font_is_looked_up_by_the_script_of_its_name() {
    crate::test_fonts();
    let subs = crate::FontSubstitutes::default();
    let mut d = Document::new();
    let fonts = [
        ("仿宋_GB2312", "Microsoft YaHei"),
        ("楷体_GB2312", "Microsoft YaHei"),
        ("方正书宋", "Microsoft YaHei"),
        ("方正Foo", "Microsoft YaHei"),
        ("맑은Foo", "Malgun Gothic"),
        ("ヒラギノFoo", "Calibri"),
        ("ＦｏｏＢａｒ", "Calibri"),
        ("FooBar_GB2312", "Calibri"),
        ("FooBarGBK", "Calibri"),
        ("Foo GB", "Calibri"),
    ];
    // The font table lists them all (one that isn't listed is drawn in Cambria).
    d.settings.listed_fonts = Some(fonts.iter().map(|(f, _)| f.to_string()).collect());
    for (font, drawn) in fonts {
        assert_eq!(crate::para::lookup_family(&d, &subs, font), drawn, "{font}");
    }
}

#[test]
fn a_chinese_named_missing_font_ignores_a_missing_alternate() {
    crate::test_fonts();
    let subs = crate::FontSubstitutes::default();
    let mut d = Document::new();
    // Word drew `仿宋_GB2312` with font table altName `Arial Unicode MS` (not installed) in YaHei.
    d.settings.font_alt_names = vec![("仿宋_GB2312".into(), "Arial Unicode MS".into())];
    if wordcraft_fonts::FontDb::global().has_family("Arial Unicode MS") {
        return;
    }
    assert_eq!(crate::para::lookup_family(&d, &subs, "仿宋_GB2312"), "Microsoft YaHei");
}

#[test]
fn a_chinese_named_missing_font_has_microsoft_yaheis_lines() {
    crate::test_fonts();
    if wordcraft_fonts::FontDb::global().has_family("Microsoft YaHei") {
        return;
    }
    assert_eq!(lay("仿宋_GB2312"), lay("Microsoft YaHei"));
    assert_eq!(lay("方正书宋"), lay("Microsoft YaHei"));
    assert_ne!(lay("仿宋_GB2312"), lay("FooBar"), "YaHei's line (1.716 em) is taller than Calibri's");
}
