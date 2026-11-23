//! `w:rFonts/@w:hint="eastAsia"` (ECMA-376 §17.3.2.26): a hinted run's characters of ambiguous
//! script (curly quotes, dashes, bullets, Greek, Cyrillic, Latin-1 signs) are set in its East Asian
//! font, with that font's advances; its Latin letters keep the Latin font (from #5005).

use crate::*;

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn first_para(l: &DocLayout) -> std::sync::Arc<para::ParaLayout> {
    l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap()
}

#[test]
fn east_asian_hint_sets_ambiguous_punctuation_in_the_east_asian_font() {
    // Bundled faces stand in for a Latin and an East Asian font, so every machine agrees: with
    // `w:hint="eastAsia"` the curly quotes, the dash, Greek, Cyrillic and the hinted Latin-1 signs
    // take the East Asian font, the Latin letter keeps the run's font; without it everything stays
    // in the run's font.
    crate::test_fonts();
    let face_of = |hint: Option<bool>, ch: char| {
        let text = "“x—α¡ж½”";
        let mut d = Document::from_text(text);
        if let Some(Block::Para(p)) = d.body.first_mut().map(std::sync::Arc::make_mut) {
            p.runs[0].props.font = Some("Source Serif 4".into());
            p.runs[0].props.font_ea = Some("Source Sans 3".into());
            p.runs[0].props.hint_ea = hint;
        }
        let g = first_para(&lay(&d));
        let k = g.clusters.iter().position(|c| text.get(c.start..).and_then(|t| t.chars().next()) == Some(ch)).unwrap();
        g.styles[g.clusters[k].style as usize].face.id()
    };
    let latin = face_of(Some(true), 'x');
    assert_ne!(face_of(Some(true), '“'), latin, "hinted quote in the Latin font");
    assert_ne!(face_of(Some(true), '—'), latin, "hinted dash in the Latin font");
    for c in ['α', '¡', 'ж', '½'] {
        assert_ne!(face_of(Some(true), c), latin, "hinted {c} in the Latin font");
        assert_eq!(face_of(None, c), latin, "unhinted {c} left the run's font");
    }
    assert_eq!(face_of(Some(true), '“'), face_of(Some(true), '”'));
    assert_eq!(face_of(None, '“'), face_of(None, 'x'), "unhinted quote left the run's font");
    assert_eq!(face_of(Some(false), '—'), face_of(Some(false), 'x'));
}

#[test]
fn east_asian_hint_ignores_a_missing_named_font_with_no_installed_substitute() {
    // A Khmer-named East Asian font has named substitutes (Khmer faces); where none is installed
    // it resolves to the generic fallback, and the hinted quotes stay in the run's font. Machines
    // with a Khmer-capable face have nothing to check.
    crate::test_fonts();
    let name = "Khmer Wc Missing";
    let fallback = wordcraft_fonts::word::resolve(wordcraft_fonts::FALLBACK_FAMILY, false, false).face;
    if wordcraft_fonts::word::resolve(name, false, false).face != fallback {
        return;
    }
    let text = "“x”";
    let mut d = Document::from_text(text);
    if let Some(Block::Para(p)) = d.body.first_mut().map(std::sync::Arc::make_mut) {
        p.runs[0].props.font = Some("Source Serif 4".into());
        p.runs[0].props.font_ea = Some(name.into());
        p.runs[0].props.hint_ea = Some(true);
    }
    let g = first_para(&lay(&d));
    let faces: Vec<_> = g.clusters.iter().map(|c| g.styles[c.style as usize].face.id()).collect();
    assert!(faces.iter().all(|f| *f == faces[1]), "{faces:?}");
}

/// The advances, in em of the run size, of `“`, `”` and `•` in `中“中”中•中` set in Times New Roman
/// with SimSun as the East Asian font, hinted or not.
fn quote_bullet_advances(hint: Option<bool>) -> [f32; 3] {
    let text = "中“中”中•中";
    let size = 20.0;
    let mut d = Document::from_text(text);
    if let Some(Block::Para(p)) = d.body.first_mut().map(std::sync::Arc::make_mut) {
        p.runs[0].props.font = Some("Times New Roman".into());
        p.runs[0].props.font_ea = Some("SimSun".into());
        p.runs[0].props.size = Some(size);
        p.runs[0].props.hint_ea = hint;
    }
    let g = first_para(&lay(&d));
    let adv =
        |ch: char| g.clusters.iter().find(|c| text.get(c.start..).and_then(|t| t.chars().next()) == Some(ch)).map_or(f32::NAN, |c| c.adv / size);
    [adv('“'), adv('”'), adv('•')]
}

#[test]
fn hinted_quotes_and_bullet_take_simsuns_widths() {
    // Word (measured): under the hint “ and ” are 1 em and • 0.5 em in SimSun, installed or not.
    crate::test_fonts();
    let [open, close, bullet] = quote_bullet_advances(Some(true));
    assert!((open - 1.0).abs() < 0.01 && (close - 1.0).abs() < 0.01, "quotes {open} {close}");
    assert!((bullet - 0.5).abs() < 0.01, "bullet {bullet}");
}

#[test]
fn unhinted_quotes_and_bullet_keep_the_latin_fonts_advances() {
    // Without the hint the same characters are Times New Roman's (or its substitute's), narrower
    // than SimSun's full-width quotes.
    crate::test_fonts();
    let [open, close, bullet] = quote_bullet_advances(None);
    assert!(open < 0.75 && close < 0.75, "quotes {open} {close}");
    assert_eq!(quote_bullet_advances(None), quote_bullet_advances(Some(false)));
    assert!(bullet.is_finite() && bullet < 0.5, "bullet {bullet}");
}
