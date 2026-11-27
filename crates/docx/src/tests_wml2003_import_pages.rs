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
fn facing_page_flags_keep_explicit_false() {
    let r = parsed(r#"<q:mirrorMargins/><q:evenAndOddHeaders q:val="off"/><q:gutterAtTop/>"#);
    flag(&r, "w:mirrorMargins", true);
    flag(&r, "w:evenAndOddHeaders", false);
    flag(&r, "w:gutterAtTop", true);
}
#[test]
fn booklet_direction_and_count_are_not_lost() {
    let r = parsed(r#"<q:bookFoldPrinting q:val="off"/><q:bookFoldRevPrinting/><q:bookFoldPrintingSheets q:val="4"/><q:printTwoOnOne/>"#);
    flag(&r, "w:bookFoldPrinting", false);
    flag(&r, "w:bookFoldRevPrinting", true);
    flag(&r, "w:printTwoOnOne", true);
    assert_eq!(value(&r, "w:bookFoldPrintingSheets"), "4");
}

#[test]
fn absent_doc_properties_add_nothing() {
    assert!(convert(None).is_empty());
    assert!(parsed("").els().next().is_none());
}
