//! Paste › Merge Formatting keeps bold and italic exactly where the source draws them (#8536,
//! #8537): a run whose text is all complex script shows its complex-script values only, and a
//! `w:cs` or `w:rtl` mark from the source paragraph's style decides which value is drawn.

use std::sync::Arc;

use serde_json::json;
use wordcraft_doc::CharProps;
use wordcraft_doc::styles::{Style, StyleKind};

use crate::Session;

fn target() -> Session {
    let mut s = super::s();
    s.run("document.setText", &json!({"text": "x"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    let sheet = Arc::make_mut(&mut s.doc.styles);
    for (id, chr) in [
        ("CsPara", CharProps { cs: Some(true), ..Default::default() }),
        ("RtlPara", CharProps { rtl: Some(true), ..Default::default() }),
        ("BoldPara", CharProps { bold: Some(true), italic: Some(true), ..Default::default() }),
    ] {
        sheet.upsert(Style { id: id.into(), name: id.into(), kind: StyleKind::Paragraph, chr, ..Default::default() });
    }
    s
}

/// The pasted runs' (bold, bold_cs, italic, italic_cs) as set on the run after Merge Formatting of
/// `text` with run props `props` in a source paragraph of style `para_style`.
fn pasted(text: &str, para_style: Option<&str>, props: CharProps) -> Vec<(bool, bool, bool, bool)> {
    let s = target();
    let mut frag = wordcraft_doc::edit::Fragment::from_text(text);
    for b in &mut frag.blocks {
        crate::cmd::paste::each_para(b, 0, &mut |p| {
            p.props.style = para_style.map(str::to_string);
            p.runs.iter_mut().for_each(|r| r.props = props.clone());
        });
    }
    crate::cmd::paste::merge_formatting(&s, &mut frag);
    let mut out = Vec::new();
    for b in &mut frag.blocks {
        crate::cmd::paste::each_para(b, 0, &mut |p| {
            out.extend(p.runs.iter().filter(|r| r.len > 0).map(|r| {
                let on = |v: Option<bool>| v == Some(true);
                (on(r.props.bold), on(r.props.bold_cs), on(r.props.italic), on(r.props.italic_cs))
            }));
        });
    }
    assert!(!out.is_empty(), "pasted runs");
    out
}

const PLAIN: (bool, bool, bool, bool) = (false, false, false, false);
const BOLD: (bool, bool, bool, bool) = (true, true, false, false);
const ITALIC: (bool, bool, bool, bool) = (false, false, true, true);

/// #8536 rows 1-3: Latin bold on, complex-script bold off. All-Thai text is drawn plain and pastes
/// plain; text with a Latin letter shows the bold and keeps it; with `w:bCs` unset it borrows `w:b`.
#[test]
fn an_all_complex_script_run_keeps_only_its_complex_script_emphasis() {
    let bold_not_cs = CharProps { bold: Some(true), bold_cs: Some(false), ..Default::default() };
    assert_eq!(pasted("สวัสดี", None, bold_not_cs.clone()), vec![PLAIN], "row 1");
    assert!(pasted("Hello สวัสดี", None, bold_not_cs).iter().all(|r| *r == BOLD), "row 2");
    assert_eq!(pasted("สวัสดี", None, CharProps { bold: Some(true), ..Default::default() }), vec![BOLD], "row 3");
}

/// The same rows with italic.
#[test]
fn an_all_complex_script_run_keeps_only_its_complex_script_italic() {
    let italic_not_cs = CharProps { italic: Some(true), italic_cs: Some(false), ..Default::default() };
    assert_eq!(pasted("สวัสดี", None, italic_not_cs.clone()), vec![PLAIN], "row 1 italic");
    assert!(pasted("Hello สวัสดี", None, italic_not_cs).iter().all(|r| *r == ITALIC), "row 2 italic");
    assert_eq!(pasted("สวัสดี", None, CharProps { italic: Some(true), ..Default::default() }), vec![ITALIC], "row 3 italic");
}

/// #8537 rows 4, 5 and 7: `w:cs` or `w:rtl` from the source paragraph's style makes the run draw
/// its complex-script values, so only those count.
#[test]
fn a_paragraph_styles_complex_script_mark_decides_what_is_drawn() {
    let b = |bold_cs: Option<bool>| CharProps { bold: Some(true), bold_cs, ..Default::default() };
    assert_eq!(pasted("Hello", Some("CsPara"), b(None)), vec![PLAIN], "row 4");
    assert_eq!(pasted("Hello", Some("CsPara"), b(Some(true))), vec![BOLD], "row 5");
    assert_eq!(pasted("Hello", Some("RtlPara"), b(Some(false))), vec![PLAIN], "rtl bold");
    let i = |italic_cs: Option<bool>| CharProps { italic: Some(true), italic_cs, ..Default::default() };
    assert_eq!(pasted("Hello", Some("RtlPara"), i(Some(false))), vec![PLAIN], "row 7");
    assert_eq!(pasted("Hello", Some("CsPara"), i(None)), vec![PLAIN], "row 4 italic");
    assert_eq!(pasted("Hello", Some("CsPara"), i(Some(true))), vec![ITALIC], "row 5 italic");
}

/// Row 6 and the unchanged rule: a paragraph style's bold and italic values are not kept; a run
/// with no marks keeps its own bold.
#[test]
fn a_paragraph_styles_emphasis_values_are_still_dropped() {
    assert_eq!(pasted("Hello", Some("BoldPara"), CharProps::default()), vec![PLAIN], "row 6");
    assert_eq!(pasted("Hello", None, CharProps { bold: Some(true), ..Default::default() }), vec![BOLD]);
}
