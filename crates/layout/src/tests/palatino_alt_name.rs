//! A missing "Palatino" whose font table alternate (`w:altName`, .doc FFN xszAlt) is "Book Antiqua"
//! is laid out in Book Antiqua, as Word draws it: Word's PDFs of such documents embed Book Antiqua,
//! and single-spaced 12 pt lines are 14.88 pt apart (Book Antiqua's line), not Palatino Linotype's
//! 16.20 pt. Word has no font called Palatino; with no alternate (or one that can't be drawn) it
//! draws Palatino Linotype. A font Word draws under its own name (Univers) keeps its own line
//! whatever its alternate. Skipped where the fonts involved are really installed.

use crate::{Document, LayoutCache, LayoutOptions, Placed, layout};
use wordcraft_doc::props::LineSpacing;

const BOOK_ANTIQUA_LINE: f32 = 14.88;
const PALATINO_LINOTYPE_LINE: f32 = 16.20;
/// Univers' own line in Word's PDFs (see missing_font_univers.rs).
const UNIVERS_LINE: f32 = 14.88;

fn missing(family: &str) -> bool {
    crate::test_fonts();
    wordcraft_fonts::word::resolve(family, false, false).substituted
}

/// The line tops of three single-spaced 12 pt paragraphs in `font`, with the font table
/// alternate `alt` and, when `roman`, the font table family class roman.
fn tops(font: &str, alt: Option<&str>, roman: bool) -> Vec<f32> {
    let mut d = Document::new();
    let chr = wordcraft_doc::CharProps { font: Some(font.into()), size: Some(12.0), ..Default::default() };
    d.body = ["First line of text.", "Second line of text.", "Third line of text."]
        .iter()
        .map(|t| {
            let mut p = wordcraft_doc::Paragraph::with_text(t, chr.clone());
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
            wordcraft_doc::para_block(p)
        })
        .collect();
    if let Some(alt) = alt {
        d.settings.font_alt_names = vec![(font.into(), alt.into())];
    }
    if roman {
        d.settings.roman_fonts = vec![font.into()];
    }
    let mut c = LayoutCache::new();
    let l = layout(&d, &mut c, &LayoutOptions::default());
    let tops: Vec<f32> =
        l.pages.iter().flat_map(|p| &p.items).filter_map(|it| if let Placed::Lines { y, .. } = it { Some(*y) } else { None }).collect();
    assert_eq!(tops.len(), 3, "{font} {alt:?}: {tops:?}");
    tops
}

fn assert_apart(tops: &[f32], expected: f32, what: &str) {
    for w in tops.windows(2) {
        assert!((w[1] - w[0] - expected).abs() <= 0.05, "{what}: {tops:?} (Word {expected} apart)");
    }
}

#[test]
fn a_missing_palatino_with_alternate_book_antiqua_takes_book_antiquas_line() {
    if !missing("Palatino") || !missing("Book Antiqua") {
        return;
    }
    let alt = tops("Palatino", Some("Book Antiqua"), false);
    assert_apart(&alt, BOOK_ANTIQUA_LINE, "Palatino, altName Book Antiqua");
    assert_eq!(alt, tops("Book Antiqua", None, false), "laid out as Book Antiqua itself");
    // The real files' font tables class Palatino as roman; the alternate still comes first.
    assert_apart(&tops("Palatino", Some("Book Antiqua"), true), BOOK_ANTIQUA_LINE, "roman Palatino, altName Book Antiqua");
    // Case and padding of the names don't matter.
    assert_apart(&tops("palatino", Some(" Book Antiqua "), false), BOOK_ANTIQUA_LINE, "palatino, altName ' Book Antiqua '");
}

#[test]
fn a_missing_palatino_without_a_drawable_alternate_keeps_palatino_linotypes_line() {
    if !missing("Palatino") {
        return;
    }
    assert_apart(&tops("Palatino", None, false), PALATINO_LINOTYPE_LINE, "Palatino, no altName");
    assert_apart(&tops("Palatino", None, true), PALATINO_LINOTYPE_LINE, "roman Palatino, no altName");
    assert_apart(&tops("Palatino", Some("No Such Alternate"), false), PALATINO_LINOTYPE_LINE, "Palatino, missing altName");
    assert_apart(&tops("Palatino", Some("No Such Alternate"), true), PALATINO_LINOTYPE_LINE, "roman Palatino, missing altName");
}

#[test]
fn univers_keeps_its_own_line_whatever_its_alternate() {
    if !missing("Univers") {
        return;
    }
    assert_apart(&tops("Univers", Some("Arial"), false), UNIVERS_LINE, "Univers, altName Arial");
    assert_eq!(tops("Univers", Some("Arial"), false), tops("Univers", None, false), "the alternate changes nothing");
}
