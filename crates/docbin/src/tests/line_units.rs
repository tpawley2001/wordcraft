//! Paragraph spacing in lines ([MS-DOC] §2.6.2 sprmPDylBefore 0x4458, sprmPDylAfter 0x4459: a
//! signed 16-bit count of hundredths of a line): the .doc form of `w:beforeLines` /
//! `w:afterLines`. Read into the paragraph's and style's own properties next to the twips
//! sprmPDyaBefore/After; a non-zero value wins over them in layout (12 pt a line without a line
//! grid), as Word lays out the same values from RTF (`\lisb`, Word-measured).

use super::{RichSpec, grpprl, read, rich_doc};
use wordcraft_doc::Document;
use wordcraft_doc::props::ParaProps;

const P_DYA_BEFORE: u16 = 0xA413;
const P_DYL_BEFORE: u16 = 0x4458;
const P_DYL_AFTER: u16 = 0x4459;

/// Normal (istd 0) and "Line Gap" (istd 1, based on Normal, half a line before and a line after).
fn doc(text: &'static str, paras: Vec<(u32, u16, Vec<u8>)>) -> Document {
    let gap = grpprl(&[(P_DYL_BEFORE, &50i16.to_le_bytes()), (P_DYL_AFTER, &100i16.to_le_bytes())]);
    let spec = RichSpec {
        text,
        styles: vec![(1, 0x0FFF, "Normal", Vec::new(), Vec::new()), (1, 0, "Line Gap", gap, Vec::new())],
        fonts: vec!["Times New Roman"],
        chpx_runs: vec![(0, Vec::new())],
        papx_entries: paras,
    };
    read(&rich_doc(&spec)).expect("opens")
}

fn para(doc: &Document, i: usize) -> ParaProps {
    doc.body.iter().filter_map(|b| b.as_para()).nth(i).expect("paragraph").props.clone()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn spacing_in_lines_is_read() {
    let d = doc("a\r", vec![(0, 0, grpprl(&[(P_DYL_BEFORE, &100i16.to_le_bytes()), (P_DYL_AFTER, &150i16.to_le_bytes())]))]);
    let p = para(&d, 0);
    assert_eq!((p.space_before_lines, p.space_after_lines), (Some(1.0), Some(1.5)));
    let rp = d.styles.resolve_para(&p);
    assert!(close(rp.space_before, 12.0) && close(rp.space_after, 18.0), "{} {}", rp.space_before, rp.space_after);
}

#[test]
fn lines_win_over_twips_and_zero_lines_leave_the_twips() {
    let d = doc(
        "a\rb\r",
        vec![
            (0, 0, grpprl(&[(P_DYA_BEFORE, &120i16.to_le_bytes()), (P_DYL_BEFORE, &200i16.to_le_bytes())])),
            (2, 0, grpprl(&[(P_DYA_BEFORE, &240i16.to_le_bytes()), (P_DYL_BEFORE, &0i16.to_le_bytes())])),
        ],
    );
    let (a, b) = (para(&d, 0), para(&d, 1));
    assert_eq!((a.space_before, a.space_before_lines), (Some(6.0), Some(2.0)));
    assert_eq!((b.space_before, b.space_before_lines), (Some(12.0), Some(0.0)));
    assert!(close(d.styles.resolve_para(&a).space_before, 24.0));
    assert!(close(d.styles.resolve_para(&b).space_before, 12.0));
}

#[test]
fn a_style_keeps_its_spacing_in_lines() {
    let d = doc("a\r", vec![(0, 1, Vec::new())]);
    let s = d.styles.styles.iter().find(|s| s.name == "Line Gap").expect("style").para.clone();
    assert_eq!((s.space_before_lines, s.space_after_lines), (Some(0.5), Some(1.0)));
    let rp = d.styles.resolve_para(&para(&d, 0));
    assert!(close(rp.space_before, 6.0) && close(rp.space_after, 12.0), "{} {}", rp.space_before, rp.space_after);
}

#[test]
fn out_of_range_values_are_clamped() {
    // [MS-DOC] allows -20 to 31680; stored like `w:beforeLines`, 0 to 132 lines.
    let d = doc("a\r", vec![(0, 0, grpprl(&[(P_DYL_BEFORE, &(-20i16).to_le_bytes()), (P_DYL_AFTER, &31680i16.to_le_bytes())]))]);
    let p = para(&d, 0);
    assert_eq!((p.space_before_lines, p.space_after_lines), (Some(0.0), Some(132.0)));
}
