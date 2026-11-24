//! Toggle properties (ECMA-376 Part 1 §17.7.3) between style levels, measured in Microsoft 365 Word
//! (16.0.20625, PDF export of synthetic .docx files): bold and italic behaved the same in every case.
//! Levels: table style (whole table and its conditional parts, merged), paragraph style chain,
//! character style chain. Inside a level the last value set wins; between levels a level that turns
//! the property on flips it; direct formatting sets it outright.
use wordcraft_doc::{CharProps, Style, StyleKind, StyleSheet};

fn on() -> CharProps {
    CharProps { bold: Some(true), italic: Some(true), ..Default::default() }
}

fn style(id: &str, kind: StyleKind, based_on: Option<&str>, chr: CharProps) -> Style {
    Style { id: id.into(), name: id.into(), kind, based_on: based_on.map(Into::into), chr, ..Default::default() }
}

/// The styles of the Word test file: PB (para, b+i), PB2 (para based on PB, b+i again),
/// PI (para based on PB, sets nothing), CB (char, b+i), CB0 (char, b off).
fn sheet() -> StyleSheet {
    let mut s = StyleSheet::builtin();
    s.styles.push(style("PB", StyleKind::Paragraph, Some("Normal"), on()));
    s.styles.push(style("PB2", StyleKind::Paragraph, Some("PB"), on()));
    s.styles.push(style("PI", StyleKind::Paragraph, Some("PB"), CharProps::default()));
    s.styles.push(style("CB", StyleKind::Character, None, on()));
    s.styles.push(style("CB0", StyleKind::Character, None, CharProps { bold: Some(false), ..Default::default() }));
    s
}

fn run(char_style: Option<&str>, direct_on: bool) -> CharProps {
    let mut c = if direct_on { on() } else { CharProps::default() };
    c.style = char_style.map(Into::into);
    c
}

/// (case, table style run formatting given?, paragraph style, character style, direct b+i, Word bold, Word italic)
#[allow(clippy::type_complexity)]
const CASES: &[(&str, bool, Option<&str>, Option<&str>, bool, bool, bool)] = &[
    ("ParaB", false, Some("PB"), None, false, true, true),
    ("ParaChildB", false, Some("PB2"), None, false, true, true),
    ("ParaInh", false, Some("PI"), None, false, true, true),
    ("CharB", false, None, Some("CB"), false, true, true),
    ("ParaBCharB", false, Some("PB"), Some("CB"), false, false, false),
    ("ParaBDirB", false, Some("PB"), None, true, true, true),
    ("ParaBCharBDirB", false, Some("PB"), Some("CB"), true, true, true),
    ("TwNormal", true, None, None, false, true, true),
    ("TwParaB", true, Some("PB"), None, false, false, false),
    ("TwCharB", true, None, Some("CB"), false, false, false),
    ("TwParaBCharB", true, Some("PB"), Some("CB"), false, true, true),
    ("TfRow1ParaInh", true, Some("PI"), None, false, false, false),
    ("TfRow1ParaBDirB", true, Some("PB"), None, true, true, true),
];

#[test]
fn toggle_properties_flip_between_style_levels_as_in_word() {
    let s = sheet();
    let table = on();
    let mut wrong = Vec::new();
    for &(name, in_table, pstyle, cstyle, direct, want_b, want_i) in CASES {
        let t = in_table.then_some(&table);
        let got = s.resolve_char_in(pstyle, t, &run(cstyle, direct));
        if (got.bold, got.italic) != (want_b, want_i) {
            wrong.push(format!("{name}: bold/italic {}/{}, Word {want_b}/{want_i}", got.bold, got.italic));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn resolve_char_without_a_table_toggles_paragraph_and_character_styles() {
    let s = sheet();
    let got = s.resolve_char(Some("PB"), &run(Some("CB"), false));
    assert!(!got.bold && !got.italic, "bold paragraph style + bold character style: Word shows neither");
}

#[test]
fn a_character_style_that_turns_bold_off_leaves_a_bold_paragraph_style_bold() {
    // Word: `w:b w:val="0"` in a character style does not switch off what the paragraph style turned on.
    let s = sheet();
    let got = s.resolve_char_in(Some("PB"), None, &run(Some("CB0"), false));
    assert!(got.bold, "ParaBCharOff: Word draws it bold");
}

#[test]
fn whole_table_and_first_row_bold_are_one_level() {
    // The table style's whole-table rPr and its firstRow part both say bold: still one level (Word: bold),
    // and with a bold paragraph style on top Word shows it not bold. The caller merges the two parts,
    // so the table argument is one CharProps.
    let s = sheet();
    let mut merged = on();
    merged.overlay(&on());
    assert!(s.resolve_char_in(None, Some(&merged), &CharProps::default()).bold, "TwfRow1Normal");
    assert!(!s.resolve_char_in(Some("PB"), Some(&merged), &CharProps::default()).bold, "TwfRow1ParaB");
}

#[test]
fn direct_formatting_off_is_off() {
    let s = sheet();
    let c = CharProps { bold: Some(false), ..Default::default() };
    assert!(!s.resolve_char_in(Some("PB"), Some(&on()), &c).bold);
}

#[test]
fn other_toggle_properties_follow_the_same_rule() {
    // ECMA-376 §17.7.3 lists caps, small caps, strike, double strike, outline, shadow, emboss, imprint
    // and vanish with bold and italic; each flips between levels the same way.
    let mut s = StyleSheet::builtin();
    let all = CharProps {
        caps: Some(true),
        small_caps: Some(true),
        strike: Some(true),
        double_strike: Some(true),
        outline: Some(true),
        shadow: Some(true),
        emboss: Some(true),
        engrave: Some(true),
        hidden: Some(true),
        bold_cs: Some(true),
        italic_cs: Some(true),
        ..Default::default()
    };
    s.styles.push(style("PAll", StyleKind::Paragraph, Some("Normal"), all.clone()));
    let one = s.resolve_char_in(Some("PAll"), None, &CharProps::default());
    let two = s.resolve_char_in(Some("PAll"), Some(&all), &CharProps::default());
    assert!(one.caps && one.small_caps && one.strike && one.double_strike && one.hidden, "one level: on");
    assert!(!two.caps && !two.small_caps && !two.strike && !two.double_strike && !two.hidden, "two levels: off");
    assert!(!two.bold_cs && !two.italic_cs, "complex-script bold and italic toggle too");
}

#[test]
fn the_table_patch_turns_bold_off_over_a_bold_paragraph_style() {
    // `table_char_patch` (what the table style changes once the style chains are applied) must agree
    // with `resolve_char_in`: table bold over a bold paragraph style -> bold off.
    let s = sheet();
    let patch = s.table_char_patch(Some("PB"), None, &on());
    assert_eq!((patch.bold, patch.italic), (Some(false), Some(false)));
    let patch = s.table_char_patch(None, None, &on());
    assert_eq!((patch.bold, patch.italic), (Some(true), Some(true)));
}
