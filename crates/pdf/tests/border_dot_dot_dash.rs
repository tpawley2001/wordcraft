//! A dash-dot-dot border (`w:val="dotDotDash"`, RTF `\brdrdashdd`, .doc brcType 9) is drawn
//! with its own pattern, as Word draws it: one dash three widths long, then two dots one width
//! long, each followed by a one-width gap ([3, 1, 1, 1, 1, 1] in line widths), starting at the
//! line's start. Measured in Microsoft 365 Word's PDF of an RTF paragraph border (2026-11-23).
//! The other border patterns don't change.

use wordcraft_doc::props::{Border, BorderStyle, Borders};
use wordcraft_doc::{CharProps, Document, Paragraph, para_block};
use wordcraft_pdf::{PdfOptions, export};

fn raw_pdf(body: Vec<(BorderStyle, f32)>) -> String {
    let mut d = Document::new();
    d.body = body
        .into_iter()
        .map(|(style, width)| {
            let mut p = Paragraph::with_text("Rule", CharProps::default());
            p.props.borders = Some(Borders { bottom: Some(Border { style, width, ..Default::default() }), ..Default::default() });
            para_block(p)
        })
        .collect();
    String::from_utf8_lossy(&export(&d, &PdfOptions { compress: false, tagged: false, ..Default::default() }).unwrap()).into_owned()
}

fn has_dash(raw: &str, array: &str) -> bool {
    raw.contains(&format!("[{array}]0 d")) || raw.contains(&format!("[{array}] 0 d"))
}

#[test]
fn dot_dot_dash_border_draws_dash_dot_dot() {
    let raw = raw_pdf(vec![(BorderStyle::DotDotDash, 1.0)]);
    assert!(has_dash(&raw, "3 1 1 1 1 1"), "a 1 pt dash-dot-dot border: dash 3, gap 1, dot 1, gap 1, dot 1, gap 1");
    assert!(!has_dash(&raw, "3 1 1 1"), "not the dash-dot pattern");
}

#[test]
fn dot_dot_dash_pattern_scales_with_the_border_width() {
    let raw = raw_pdf(vec![(BorderStyle::DotDotDash, 2.0)]);
    assert!(has_dash(&raw, "6 2 2 2 2 2"), "a 2 pt dash-dot-dot border");
}

#[test]
fn other_dashed_borders_keep_their_patterns() {
    let raw = raw_pdf(vec![(BorderStyle::Dotted, 1.0), (BorderStyle::Dashed, 1.0), (BorderStyle::DotDash, 1.0)]);
    assert!(has_dash(&raw, "1 1"), "dotted");
    assert!(has_dash(&raw, "3 1"), "dashed");
    assert!(has_dash(&raw, "3 1 1 1"), "dash-dot");
    assert!(!has_dash(&raw, "3 1 1 1 1 1"), "no dash-dot-dot without one");
}
