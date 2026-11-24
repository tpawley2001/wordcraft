//! Office Math in Word's `<!--[if gte msEquation 12]>` comments keeps its letter styles
//! (`m:scr`, `m:sty`, ECMA-376 Part 1 §22.1.2.94 and §22.1.2.112) in the linear format,
//! as Unicode Mathematical Alphanumeric Symbols.

use super::parse;
use crate::model::{FBlock, Inline};

/// The linear format of every equation in `html`, in order.
fn linears(html: &str) -> Vec<String> {
    parse(html)
        .blocks
        .iter()
        .filter_map(|b| match b {
            FBlock::Para(p) => Some(p),
            FBlock::Table(_) => None,
        })
        .flat_map(|p| p.inlines.iter())
        .filter_map(|i| match i {
            Inline::Equation { linear, .. } => Some(linear.clone()),
            _ => None,
        })
        .collect()
}

/// One inline equation holding one run with run properties `rpr` and text `t`.
fn one_run(rpr: &str, t: &str) -> String {
    let html = format!("<p>a <!--[if gte msEquation 12]><m:oMath><m:r><m:rPr>{rpr}</m:rPr><m:t>{t}</m:t></m:r></m:oMath><![endif]--> b</p>");
    let found = linears(&html);
    assert_eq!(found.len(), 1, "{rpr} {t}: {found:?}");
    found[0].clone()
}

#[test]
fn script_double_struck_and_fraktur_letters_keep_their_alphabet() {
    let cases: [(&str, &str, &str); 4] = [
        (r#"<m:scr m:val="double-struck"/><m:sty m:val="p"/>"#, "R", "\u{211D}"),
        (r#"<m:scr m:val="script"/>"#, "L", "\u{2112}"),
        (r#"<m:scr m:val="fraktur"/>"#, "g", "\u{1D524}"),
        (r#"<m:scr m:val="double-struck"/>"#, "1", "\u{1D7D9}"),
    ];
    for (rpr, t, want) in cases {
        assert_eq!(one_run(rpr, t), want, "{rpr} {t}");
    }
}

#[test]
fn bold_and_bold_italic_letters_keep_their_style() {
    assert_eq!(one_run(r#"<m:sty m:val="b"/>"#, "R"), "\u{1D411}");
    assert_eq!(one_run(r#"<m:sty m:val="bi"/>"#, "x"), "\u{1D499}");
}

#[test]
fn plain_letters_and_other_characters_are_unchanged() {
    assert_eq!(one_run(r#"<m:sty m:val="p"/>"#, "d"), "d");
    assert_eq!(one_run(r#"<m:scr m:val="double-struck"/>"#, "R+α"), "\u{211D}+α");
    assert_eq!(one_run("", "x=1"), "x=1");
}
