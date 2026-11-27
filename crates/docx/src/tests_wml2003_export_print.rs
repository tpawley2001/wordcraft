//! Synthetic cases authored for this project; no external fixture content.
use super::export;
use crate::xml::El;
use wordcraft_doc::Document;

fn parsed(doc: &Document) -> El {
    let root = El { name: "w:docPr".into(), attrs: vec![("xmlns:w".into(), crate::flat::W2003_NS.into())], kids: export(doc) };
    crate::xml::parse_ns(root.to_xml().as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap()
}
fn on(root: &El, name: &str) {
    let nodes: Vec<_> = root.children(name).collect();
    assert_eq!(nodes.len(), 1, "one {name}, got {}", root.to_xml());
    assert!(matches!(nodes[0].attr("w:val"), None | Some("on")));
}
#[test]
fn printing_and_form_shading_are_three_independent_flags() {
    let mut d = Document::new();
    d.settings.print_forms_data = true;
    d.settings.print_postscript_over_text = true;
    d.settings.do_not_shade_form_data = true;
    let r = parsed(&d);
    for n in ["w:printFormsData", "w:printPostScriptOverText", "w:doNotShadeFormData"] {
        on(&r, n);
    }
}
#[test]
fn false_does_not_enable_print_or_form_flags() {
    let r = parsed(&Document::new());
    for n in ["w:printFormsData", "w:printPostScriptOverText", "w:doNotShadeFormData"] {
        assert!(r.child(n).is_none());
    }
}
