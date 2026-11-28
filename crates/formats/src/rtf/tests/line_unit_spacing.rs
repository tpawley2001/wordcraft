//! Paragraph spacing in lines (`\lisbN`, `\lisaN`, RTF 1.9.1; hundredths of a line, like OOXML
//! `w:beforeLines` / `w:afterLines`): read into the paragraph's own properties next to the twips
//! `\sb` / `\sa`, reset by `\pard`, read in stylesheet entries and written back. A non-zero value
//! wins over the twips value (one line = 12 pt without a line grid), as measured in Microsoft 365
//! Word 16.0 on synthetic RTF files: `\lisb100` = 12 pt, `\sb120\lisb200` = 24 pt,
//! `\lisa150` = 18 pt, `\sb240\lisb0` = 12 pt.

use super::*;
use wordcraft_doc::Document;

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap()
}

fn open_styled(stylesheet: &str, body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{{\stylesheet{{\s0 Normal;}}{stylesheet}}}{body}}}").as_bytes()).unwrap()
}

/// (before, after) in lines, per paragraph.
fn lines(d: &Document) -> Vec<(Option<f32>, Option<f32>)> {
    d.body.iter().filter_map(|b| b.as_para()).map(|p| (p.props.space_before_lines, p.props.space_after_lines)).collect()
}

/// (before, after) in points as layout sees them (resolved, lines converted at 12 pt a line).
fn resolved(d: &Document) -> Vec<(f32, f32)> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .map(|p| {
            let rp = d.styles.resolve_para(&p.props);
            (rp.space_before, rp.space_after)
        })
        .collect()
}

fn close(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
}

#[test]
fn spacing_in_lines_is_read() {
    let d = open(r"\pard\lisb100\lisa150 a\par");
    assert_eq!(lines(&d), [(Some(1.0), Some(1.5))]);
    let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
    assert_eq!((p.props.space_before, p.props.space_after), (None, None));
}

#[test]
fn twips_spacing_is_kept_beside_the_lines() {
    let d = open(r"\pard\sb120\lisb200 a\par");
    let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
    assert_eq!(p.props.space_before, Some(6.0));
    assert_eq!(p.props.space_before_lines, Some(2.0));
}

#[test]
fn lines_win_over_twips_and_zero_lines_leave_the_twips() {
    // Word-measured gaps (see the module comment).
    let d = open(r"\pard\lisb100 a\par\pard\sb120\lisb200 b\par\pard\lisa150 c\par\pard\sb240\lisb0 d\par");
    assert_eq!(lines(&d), [(Some(1.0), None), (Some(2.0), None), (None, Some(1.5)), (Some(0.0), None)]);
    let got = resolved(&d);
    let want = [(12.0, 0.0), (24.0, 0.0), (0.0, 18.0), (12.0, 0.0)];
    assert!(got.iter().zip(want).all(|(g, w)| close(*g, w)) && got.len() == want.len(), "{got:?}");
}

#[test]
fn pard_resets_and_later_paragraphs_carry_them() {
    let d = open(r"\pard\lisb50 a\par b\par\pard c\par");
    assert_eq!(lines(&d), [(Some(0.5), None), (Some(0.5), None), (None, None)]);
}

#[test]
fn out_of_range_values_are_clamped() {
    // Hundredths of a line, 0 to 13200 (132 lines, Word's 1584 pt limit at 12 pt a line).
    let d = open(r"\pard\lisb-20\lisa99999 a\par");
    assert_eq!(lines(&d), [(Some(0.0), Some(132.0))]);
}

#[test]
fn spacing_in_lines_round_trips() {
    let d = open(r"\pard\lisb100\lisa150 a\par\pard plain\par\pard\sb240\lisb0 zero\par");
    let want = [(Some(1.0), Some(1.5)), (None, None), (Some(0.0), None)];
    assert_eq!(lines(&d), want);
    let rtf = export(&d);
    assert!(rtf.contains(r"\lisb100") && rtf.contains(r"\lisa150") && rtf.contains(r"\lisb0"), "{rtf}");
    let back = import(rtf.as_bytes()).unwrap();
    assert_eq!(lines(&back), want);
    assert_eq!(back.body.iter().filter_map(|b| b.as_para()).nth(2).unwrap().props.space_before, Some(12.0));
}

#[test]
fn a_style_entry_keeps_its_spacing_in_lines_and_paragraphs_inherit_it() {
    let d = open_styled(r"{\s16\sbasedon0\snext16\lisb50\lisa100 Line Gap;}", r"\pard\s16 a\par");
    let s = &d.styles.get("LineGap").expect("style LineGap").para;
    assert_eq!((s.space_before_lines, s.space_after_lines), (Some(0.5), Some(1.0)));
    assert!(close(resolved(&d)[0], (6.0, 12.0)), "{:?}", resolved(&d));
    let rtf = export(&d);
    let sheet = rtf.find(r"\stylesheet").map(|i| &rtf[i..]).unwrap_or("");
    let entry = sheet.find("Line Gap").map(|i| &sheet[..i]).unwrap_or("");
    assert!(entry.contains(r"\lisb50") && entry.contains(r"\lisa100"), "{rtf}");
    let back = import(rtf.as_bytes()).unwrap();
    let s = &back.styles.get("LineGap").expect("style LineGap after the round trip").para;
    assert_eq!((s.space_before_lines, s.space_after_lines), (Some(0.5), Some(1.0)));
}
