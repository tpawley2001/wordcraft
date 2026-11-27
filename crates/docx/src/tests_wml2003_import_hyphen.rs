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
fn flags_keep_explicit_on_and_off() {
    let r = parsed(r#"<q:autoHyphenation/><q:doNotHyphenateCaps q:val="off"/>"#);
    flag(&r, "w:autoHyphenation", true);
    flag(&r, "w:doNotHyphenateCaps", false);
}
#[test]
fn numeric_values_keep_twips_not_points() {
    let r = parsed(r#"<q:consecutiveHyphenLimit q:val="3"/><q:hyphenationZone q:val="250"/>"#);
    assert_eq!(value(&r, "w:consecutiveHyphenLimit"), "3");
    assert_eq!(value(&r, "w:hyphenationZone"), "250");
    assert!(parsed(r#"<q:hyphenationZone q:val="NaN"/><q:consecutiveHyphenLimit q:val="-2"/>"#).els().next().is_none());
}

#[test]
fn absent_doc_properties_add_nothing() {
    assert!(convert(None).is_empty());
    assert!(parsed("").els().next().is_none());
}
