//! Synthetic fixtures authored here; no external document content.
use super::convert;
use crate::xml::{self, El};
fn parsed(body: &str) -> El {
    let input = format!(r#"<q:docPr xmlns:q="{}" xmlns:f="urn:foreign">{body}</q:docPr>"#, crate::flat::W2003_NS);
    let old = xml::parse_ns(input.as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap();
    let modern = El { name: "w:settings".into(), attrs: xml::body_ns(), kids: convert(Some(&old)) };
    xml::parse(modern.to_xml().as_bytes()).unwrap()
}
fn value<'a>(r: &'a El, name: &'a str) -> &'a str {
    let children: Vec<_> = r.children(name).collect();
    assert_eq!(children.len(), 1, "exactly one {name}: {}", r.to_xml());
    children[0].attr("w:val").unwrap()
}
#[test]
fn views_and_fit_modes_use_modern_spelling() {
    for (old, new) in [("normal", "normal"), ("print", "print"), ("web", "web"), ("outline", "outline")] {
        let r = parsed(&format!(r#"<q:view q:val="{old}"/>"#));
        assert_eq!(value(&r, "w:view"), new);
    }
    for (old, new) in [("none", "none"), ("full-page", "fullPage"), ("best-fit", "bestFit"), ("text-fit", "textFit")] {
        let r = parsed(&format!(r#"<q:zoom q:percent="175" q:val="{old}"/>"#));
        assert_eq!(value(&r, "w:zoom"), new);
        assert_eq!(r.child("w:zoom").unwrap().attr("w:percent"), Some("175"));
    }
}
#[test]
fn percentage_without_fit_and_foreign_controls() {
    let r = parsed(r#"<q:zoom q:percent="85"/><f:view q:val="web"/><q:unknown><q:view q:val="outline"/></q:unknown>"#);
    assert_eq!(r.child("w:zoom").unwrap().attr("w:percent"), Some("85"));
    assert!(r.child("w:view").is_none());
    assert!(parsed(r#"<q:view q:val="garbage"/><q:zoom q:percent="NaN"/>"#).els().next().is_none());
}

#[test]
fn absent_doc_properties_add_nothing() {
    assert!(convert(None).is_empty());
    assert!(parsed("").els().next().is_none());
}
