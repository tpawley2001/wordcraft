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
fn embedding_and_subset_preferences_are_kept() {
    let r = parsed(r#"<q:embedTrueTypeFonts/><q:saveSubsetFonts q:val="off"/>"#);
    flag(&r, "w:embedTrueTypeFonts", true);
    flag(&r, "w:saveSubsetFonts", false);
}
#[test]
fn system_font_exclusion_becomes_positive_inclusion() {
    for (old, new) in [("on", false), ("off", true)] {
        let r = parsed(&format!(r#"<q:doNotEmbedSystemFonts q:val="{old}"/>"#));
        flag(&r, "w:embedSystemFonts", new);
        assert!(r.child("w:doNotEmbedSystemFonts").is_none());
    }
    assert!(parsed("").els().next().is_none());
}

#[test]
fn absent_doc_properties_add_nothing() {
    assert!(convert(None).is_empty());
    assert!(parsed("").els().next().is_none());
}
