//! Diagram text: line and paragraph spacing, anchoring and bullets (ECMA-376 Part 1 §21.1.2).

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

/// The text items of a 100 x 100 pt shape (no insets, drawn 1:1) with the given `a:bodyPr`
/// attributes and paragraphs.
fn texts(body_attrs: &str, paras: &str) -> Vec<(String, [f32; 4])> {
    let xml = format!(
        r#"<dsp:drawing {NS}><dsp:spTree><dsp:sp><dsp:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></dsp:spPr><dsp:txBody><a:bodyPr lIns="0" tIns="0" rIns="0" bIns="0" {body_attrs}/>{paras}</dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>"#
    );
    let root = crate::xml::parse(xml.as_bytes()).unwrap();
    diagram_items(&root, &THEME_COLORS, 100.0, 100.0, &mut |_| None)
        .into_iter()
        .filter_map(|i| if let GraphicItem::Text { text, rect, .. } = i { Some((text, rect)) } else { None })
        .collect()
}

/// A paragraph with `pPr` content and one 10 pt run.
fn para(ppr: &str, text: &str) -> String {
    format!(r#"<a:p><a:pPr>{ppr}</a:pPr><a:r><a:rPr sz="1000"/><a:t>{text}</a:t></a:r></a:p>"#)
}

/// Paragraphs "a" and "b" with the same `pPr` content.
fn ab(ppr: &str) -> String {
    para(ppr, "a") + &para(ppr, "b")
}

const WORD: &str =
    r#"<a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPct val="0"/></a:spcBef><a:spcAft><a:spcPct val="35000"/></a:spcAft>"#;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// The (y, height) of each item.
fn ys(out: &[(String, [f32; 4])]) -> Vec<(f32, f32)> {
    out.iter().map(|(_, r)| (r[1], r[3])).collect()
}

fn assert_ys(out: &[(String, [f32; 4])], want: &[(f32, f32)]) {
    let got = ys(out);
    assert!(got.len() == want.len() && got.iter().zip(want).all(|(g, w)| close(g.0, w.0) && close(g.1, w.1)), "{got:?} != {want:?}");
}

#[test]
fn line_spacing_percent_scales_the_line_pitch() {
    assert_ys(&texts(r#"anchor="ctr""#, &ab("")), &[(38.0, 12.0), (50.0, 12.0)]);
    assert_ys(&texts(r#"anchor="ctr" spcFirstLastPara="0""#, &ab(WORD)), &[(37.45, 10.8), (51.75, 10.8)]);
    let pct = WORD.replace(r#"val="90000""#, r#"val="90%""#);
    assert_ys(&texts(r#"anchor="ctr""#, &ab(&pct)), &[(37.45, 10.8), (51.75, 10.8)]);
}

#[test]
fn exact_line_spacing_sets_the_pitch() {
    let ppr = r#"<a:lnSpc><a:spcPts val="1800"/></a:lnSpc><a:spcAft><a:spcPct val="35000"/></a:spcAft>"#;
    assert_ys(&texts(r#"anchor="ctr""#, &ab(ppr)), &[(30.25, 18.0), (51.75, 18.0)]);
}

#[test]
fn space_after_applies_between_paragraphs_not_after_the_last() {
    assert_ys(&texts(r#"anchor="ctr""#, &ab(WORD)), &[(37.45, 10.8), (51.75, 10.8)]);
    assert_ys(&texts(r#"anchor="ctr" spcFirstLastPara="1""#, &ab(WORD)), &[(35.7, 10.8), (50.0, 10.8)]);
}

#[test]
fn space_before_counts_from_the_second_paragraph() {
    let bef = r#"<a:spcBef><a:spcPts val="600"/></a:spcBef>"#;
    assert_ys(&texts(r#"anchor="t""#, &(para("", "a") + &para(bef, "b"))), &[(0.0, 12.0), (18.0, 12.0)]);
    // On the first paragraph it's ignored without `spcFirstLastPara`.
    assert_ys(&texts(r#"anchor="t""#, &(para(bef, "a") + &para("", "b"))), &[(0.0, 12.0), (12.0, 12.0)]);
}

#[test]
fn anchor_top_middle_bottom() {
    assert_ys(&texts(r#"anchor="t""#, &ab(WORD)), &[(0.0, 10.8), (14.3, 10.8)]);
    assert_ys(&texts(r#"anchor="b""#, &ab(WORD)), &[(74.9, 10.8), (89.2, 10.8)]);
    assert_ys(&texts(r#"anchor="ctr""#, &ab(WORD)), &[(37.45, 10.8), (51.75, 10.8)]);
}

#[test]
fn bullet_char_is_drawn_at_the_hanging_indent() {
    let out = texts(r#"anchor="t""#, &para(r#"<a:buChar char="•"/>"#, "a").replace("<a:pPr>", r#"<a:pPr marL="127000" indent="-63500">"#));
    assert_eq!(out.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["•", "a"]);
    assert!(close(out[0].1[0], 5.0) && close(out[1].1[0], 10.0), "{out:?}");
    assert!(close(out[0].1[1], out[1].1[1]) && close(out[1].1[1], 0.0), "{out:?}");
    // The text wraps in what's left of the box.
    assert!(close(out[1].1[2], 90.0), "{out:?}");
    let none = texts(r#"anchor="t""#, &para(r#"<a:buNone/>"#, "a").replace("<a:pPr>", r#"<a:pPr marL="127000" indent="-63500">"#));
    assert_eq!(none.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["a"]);
}

#[test]
fn hostile_spacing_values_are_clamped() {
    for v in ["99999999999999999999999", "-5000", "NaN", "inf", "abc%", "1e999%", "-1e999%", "%", "", "1e400"] {
        for tag in ["spcPct", "spcPts"] {
            let ppr = format!(
                r#"<a:lnSpc><a:{tag} val="{v}"/></a:lnSpc><a:spcBef><a:{tag} val="{v}"/></a:spcBef><a:spcAft><a:{tag} val="{v}"/></a:spcAft><a:buChar char="{v}"/>"#
            );
            let body = ab(&ppr).replace("<a:pPr>", &format!(r#"<a:pPr marL="{v}" indent="{v}">"#));
            for anchor in ["t", "ctr", "b", "zz"] {
                let out = texts(&format!(r#"anchor="{anchor}" spcFirstLastPara="1""#), &body);
                assert!(out.len() >= 2 && out.iter().all(|(_, r)| r.iter().all(|v| v.is_finite())), "{v} {tag}: {out:?}");
            }
        }
    }
}
