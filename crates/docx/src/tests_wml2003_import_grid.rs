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
fn grid_numbers_keep_axes_and_units() {
    let r = parsed(
        r#"<q:drawingGridHorizontalSpacing q:val="180"/><q:drawingGridVerticalSpacing q:val="240"/><q:displayHorizontalDrawingGridEvery q:val="2"/><q:displayVerticalDrawingGridEvery q:val="3"/><q:drawingGridHorizontalOrigin q:val="360"/><q:drawingGridVerticalOrigin q:val="480"/>"#,
    );
    for (n, v) in [
        ("w:drawingGridHorizontalSpacing", "180"),
        ("w:drawingGridVerticalSpacing", "240"),
        ("w:displayHorizontalDrawingGridEvery", "2"),
        ("w:displayVerticalDrawingGridEvery", "3"),
        ("w:drawingGridHorizontalOrigin", "360"),
        ("w:drawingGridVerticalOrigin", "480"),
    ] {
        assert_eq!(value(&r, n), v);
    }
}
#[test]
fn margins_flag_is_inverted_and_absence_is_not_an_override() {
    for (old, new) in [("on", false), ("off", true)] {
        let r = parsed(&format!(r#"<q:useMarginsForDrawingGridOrigin q:val="{old}"/>"#));
        flag(&r, "w:doNotUseMarginsForDrawingGridOrigin", new);
        assert!(r.child("w:useMarginsForDrawingGridOrigin").is_none());
    }
    assert!(parsed("").els().next().is_none());
}

#[test]
fn absent_doc_properties_add_nothing() {
    assert!(convert(None).is_empty());
    assert!(parsed("").els().next().is_none());
}
