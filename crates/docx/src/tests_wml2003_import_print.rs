//! Synthetic fixtures authored here; no external document content.
use super::convert;
use crate::xml::{self, El};
fn parsed(body: &str) -> El {
    let input = format!(r#"<q:docPr xmlns:q="{}" xmlns:f="urn:foreign">{body}</q:docPr>"#, crate::flat::W2003_NS);
    let old = xml::parse_ns(input.as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap();
    let modern = El { name: "w:settings".into(), attrs: xml::body_ns(), kids: convert(Some(&old)) };
    xml::parse(modern.to_xml().as_bytes()).unwrap()
}
fn flag(r: &El, name: &str, expected: bool) {
    let children: Vec<_> = r.children(name).collect();
    assert_eq!(children.len(), 1, "exactly one {name}: {}", r.to_xml());
    let got = match children[0].attr("w:val") {
        None | Some("1" | "true" | "on") => true,
        Some("0" | "false" | "off") => false,
        other => panic!("invalid boolean {other:?}"),
    };
    assert_eq!(got, expected, "{name}");
}
#[test]
fn printing_flags_keep_opposite_values() {
    let r = parsed(r#"<q:printFormsData/><q:printPostScriptOverText q:val="off"/>"#);
    flag(&r, "w:printFormsData", true);
    flag(&r, "w:printPostScriptOverText", false);
}
#[test]
fn form_shading_is_not_inverted_or_confused_with_printing() {
    for (v, expected) in [("on", true), ("off", false)] {
        let r = parsed(&format!(r#"<q:doNotShadeFormData q:val="{v}"/><f:printFormsData/>"#));
        flag(&r, "w:doNotShadeFormData", expected);
        assert!(r.child("w:printFormsData").is_none());
    }
}

#[test]
fn absent_doc_properties_add_nothing() {
    assert!(convert(None).is_empty());
    assert!(parsed("").els().next().is_none());
}
