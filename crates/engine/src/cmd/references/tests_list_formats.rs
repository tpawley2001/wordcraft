//! Formats in the Table of Contents, Table of Figures, Index and Table of Authorities dialogs:
//! a named format rewrites the list's entry styles when it is inserted (one undo step); From
//! template and updates leave them as they are.

use serde_json::json;
use wordcraft_doc::props::{Align, TabLeader};
use wordcraft_doc::{Document, Style};

use crate::Session;

fn headings() -> Session {
    let mut s = Session::new(Document::from_text("One\nbody\nTwo\nmore\nThree\nend"));
    for (t, st) in [("One", "Heading 1"), ("Two", "Heading 2"), ("Three", "Heading 3")] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("styles.apply", &json!({"style": st})).unwrap();
    }
    s.run("caret.docStart", &json!({})).unwrap();
    s
}

fn style(s: &Session, id: &str) -> Style {
    s.doc.styles.get(id).cloned().unwrap_or_else(|| panic!("no style {id}"))
}

/// The tab leader of the TOC entries' last tab stop.
fn toc_leaders(s: &Session) -> Vec<TabLeader> {
    s.doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .filter(|p| p.props.style.as_deref().is_some_and(|st| st.starts_with("TOC") && st != "TOCHeading"))
        .filter_map(|p| p.props.tabs.as_ref()?.last().map(|t| t.leader))
        .collect()
}

fn texts(s: &Session) -> Vec<String> {
    s.doc.body.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect()
}

#[test]
fn toc_classic_rewrites_toc_styles() {
    let mut s = headings();
    s.run("references.toc", &json!({"levels": 3, "format": "classic"})).unwrap();
    let t1 = style(&s, "TOC1");
    assert_eq!((t1.chr.bold, t1.chr.caps, t1.para.space_before), (Some(true), Some(true), Some(12.0)));
    assert_eq!(style(&s, "TOC2").chr.small_caps, Some(true));
    assert_eq!(style(&s, "TOC3").chr.italic, Some(true));
    let leaders = toc_leaders(&s);
    assert!(!leaders.is_empty() && leaders.iter().all(|l| *l == TabLeader::Dot), "{leaders:?}");
}

#[test]
fn toc_template_leaves_styles() {
    for params in [json!({"levels": 3}), json!({"levels": 3, "format": "template"})] {
        let mut s = headings();
        let before: Vec<Style> = (1..=3).map(|n| style(&s, &format!("TOC{n}"))).collect();
        s.run("references.toc", &params).unwrap();
        let after: Vec<Style> = (1..=3).map(|n| style(&s, &format!("TOC{n}"))).collect();
        assert_eq!(before, after, "{params}");
    }
}

#[test]
fn toc_simple_no_leader() {
    let mut s = headings();
    s.run("references.toc", &json!({"levels": 3, "format": "simple"})).unwrap();
    let leaders = toc_leaders(&s);
    assert!(!leaders.is_empty() && leaders.iter().all(|l| *l == TabLeader::None), "{leaders:?}");
}

#[test]
fn toc_format_one_undo_step() {
    let mut s = headings();
    let (body, toc1) = (texts(&s), style(&s, "TOC1"));
    s.run("references.toc", &json!({"levels": 3, "format": "classic"})).unwrap();
    assert_ne!(style(&s, "TOC1"), toc1);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!((texts(&s), style(&s, "TOC1")), (body, toc1));
}

#[test]
fn tof_centered_centers() {
    let mut s = Session::new(Document::from_text("Kiln\nPress\nEnd"));
    for t in ["Kiln", "Press"] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("caret.end", &json!({})).unwrap();
        s.run("references.caption", &json!({"label": "Figure"})).unwrap();
    }
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("references.tableOfFigures", &json!({"format": "centered"})).unwrap();
    assert_eq!(style(&s, "TableofFigures").para.align, Some(Align::Center));
}

fn marked_index() -> Session {
    let mut s = Session::new(Document::from_text("Alpha here\nBeta there\nEnd"));
    for (t, e) in [("Alpha", "Alpha"), ("Beta", "Beta")] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("references.markEntry", &json!({"entry": e})).unwrap();
    }
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.newParagraph", &json!({})).unwrap();
    s
}

#[test]
fn index_simple_no_headings() {
    let mut with = marked_index();
    with.run("references.index", &json!({"columns": 1})).unwrap();
    assert!(texts(&with).iter().any(|t| t == "A"), "letter headings by default: {:?}", texts(&with));
    let mut s = marked_index();
    s.run("references.index", &json!({"columns": 1, "format": "simple"})).unwrap();
    assert!(!texts(&s).iter().any(|t| t == "A" || t == "B"), "{:?}", texts(&s));
    assert!(!s.doc.body.iter().filter_map(|b| b.as_para()).any(|p| p.props.style.as_deref() == Some("IndexHeading")));
}

#[test]
fn index_fancy_heading_box() {
    let mut s = marked_index();
    s.run("references.index", &json!({"columns": 1, "format": "fancy"})).unwrap();
    let h = style(&s, "IndexHeading");
    let b = h.para.borders.unwrap_or_default();
    assert!(b.top.is_some() && b.bottom.is_some() && b.left.is_some() && b.right.is_some(), "{b:?}");
    assert!(h.para.shading.is_some());
}

#[test]
fn toa_formal_heading_caps() {
    let mut s = Session::new(Document::from_text("Doe v. Roe, 1 So. 2 (Ala. 2020) holds."));
    let text = "Doe v. Roe, 1 So. 2 (Ala. 2020)";
    s.run("select.text", &json!({"text": text})).unwrap();
    s.run("references.markCitation", &json!({"long": text, "short": text, "category": 1})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("references.tableOfAuthorities", &json!({"format": "formal"})).unwrap();
    let h = style(&s, "TOAHeading");
    assert_eq!((h.chr.bold, h.chr.caps), (Some(true), Some(true)));
}

#[test]
fn bad_format_rejected() {
    let mut s = marked_index();
    let (body, styles) = (texts(&s), s.doc.styles.clone());
    assert!(s.run("references.index", &json!({"format": "distinctive"})).is_err());
    assert!(s.run("references.toc", &json!({"format": "centered"})).is_err());
    assert_eq!(texts(&s), body);
    assert_eq!(s.doc.styles, styles);
}

#[test]
fn update_does_not_reapply() {
    let mut s = headings();
    s.run("references.toc", &json!({"levels": 3, "format": "classic"})).unwrap();
    s.run("styles.modify", &json!({"style": "TOC1", "chr": {"bold": false}})).unwrap();
    s.run("references.toc", &json!({})).unwrap();
    s.run("references.updateToc", &json!({})).unwrap();
    assert_eq!(style(&s, "TOC1").chr.bold, Some(false));
}
