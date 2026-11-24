//! All Caps and Small Caps (`w:caps`, `w:smallCaps`, ECMA-376 Part 1 §17.3.2.5 / §17.3.2.33) in a
//! French (France) run (`w:lang w:val="fr-FR"`, §17.3.2.20) draw a lowercase letter with an acute,
//! grave or circumflex accent as the plain capital; other accents, typed capitals and every other
//! language (en-US, fr-CA, fr-BE, fr-CH, fr-LU, a bare "fr") keep the accent. Measured in
//! Microsoft 365 Word 16.0.20625, PDFs of small RTF files.

use crate::display::{DisplayOptions, Draw, page_display};
use crate::para::caps_char;
use wordcraft_doc::resolve::ResolvedChar;
use wordcraft_doc::{CharProps, Document, Pos, StyleSheet};

fn rc(caps: bool, small_caps: bool, lang: Option<&str>) -> ResolvedChar {
    ResolvedChar { caps, small_caps, lang: lang.map(str::to_string), ..StyleSheet::builtin().resolve_char(None, &CharProps::default()) }
}

fn drawn(rc: &ResolvedChar, typed: &str) -> String {
    typed.chars().map(|c| caps_char(rc, c)).collect()
}

/// (typed, French (France) caps, every other language's caps).
const TABLE: &[(&str, &str, &str)] = &[
    ("éèê", "EEE", "ÉÈÊ"),
    ("àâá", "AAA", "ÀÂÁ"),
    ("îí", "II", "ÎÍ"),
    ("ôó", "OO", "ÔÓ"),
    ("ùûú", "UUU", "ÙÛÚ"),
    ("ëïüäö", "ËÏÜÄÖ", "ËÏÜÄÖ"),
    ("çñãåøæœÿ", "ÇÑÃÅØÆŒŸ", "ÇÑÃÅØÆŒŸ"),
    ("É", "É", "É"),
];

#[test]
fn french_france_caps_drop_acute_grave_and_circumflex() {
    for lang in ["fr-FR", "fr_fr", "FR-fr"] {
        for (caps, small) in [(true, false), (false, true), (true, true)] {
            let r = rc(caps, small, Some(lang));
            for (typed, fr, _) in TABLE {
                assert_eq!(drawn(&r, typed), *fr, "{typed} in {lang}, caps {caps} small caps {small}");
            }
        }
    }
}

#[test]
fn other_languages_keep_the_accents() {
    for lang in [Some("en-US"), Some("fr-CA"), Some("fr-BE"), Some("fr-CH"), Some("fr-LU"), Some("fr"), None] {
        for (caps, small) in [(true, false), (false, true)] {
            let r = rc(caps, small, lang);
            for (typed, _, other) in TABLE {
                assert_eq!(drawn(&r, typed), *other, "{typed} in {lang:?}");
            }
        }
    }
}

#[test]
fn french_france_without_caps_is_unchanged() {
    let r = rc(false, false, Some("fr-FR"));
    for (typed, _, _) in TABLE {
        assert_eq!(drawn(&r, typed), *typed);
    }
}

/// The text drawn on the first page of "Table des matières été" in All Caps, language `lang`.
fn drawn_text(lang: &str) -> String {
    crate::test_fonts();
    let text = "Table des matières été";
    let mut d = Document::from_text(text);
    d.format_range(&Pos::body(0, 0), &Pos::body(0, text.len()), &|c: &mut CharProps| {
        c.caps = Some(true);
        c.lang = Some(lang.to_string());
    })
    .unwrap();
    let l = super::lay(&d);
    let draws = page_display(&d, &l.pages[0], &DisplayOptions::default());
    draws.iter().filter_map(|x| if let Draw::Glyphs { text, .. } = x { Some(text.as_str()) } else { None }).collect()
}

#[test]
fn french_heading_in_caps_draws_plain_capitals() {
    assert!(drawn_text("fr-FR").contains("TABLE DES MATIERES ETE"), "{:?}", drawn_text("fr-FR"));
    assert!(drawn_text("en-US").contains("TABLE DES MATIÈRES ÉTÉ"), "{:?}", drawn_text("en-US"));
}

#[test]
fn french_caps_glyphs_are_the_plain_capitals() {
    // The glyphs, not only the text layer: the fr-FR line shapes the same glyphs as typed capitals.
    let gids = |text: &str, f: &dyn Fn(&mut CharProps)| -> Vec<u32> {
        crate::test_fonts();
        let mut d = Document::from_text(text);
        d.format_range(&Pos::body(0, 0), &Pos::body(0, text.len()), f).unwrap();
        let l = super::lay(&d);
        let pl = l.pages[0]
            .items
            .iter()
            .find_map(|it| if let crate::Placed::Lines { para, .. } = it { Some((**para).clone()) } else { None })
            .expect("a line");
        pl.glyphs.iter().map(|g| g.gid).collect()
    };
    let fr = gids("matières", &|c| {
        c.caps = Some(true);
        c.lang = Some("fr-FR".into());
    });
    let en = gids("matières", &|c| {
        c.caps = Some(true);
        c.lang = Some("en-US".into());
    });
    assert_eq!(fr, gids("MATIERES", &|_| {}));
    assert_ne!(fr, en, "en-US keeps È");
}
