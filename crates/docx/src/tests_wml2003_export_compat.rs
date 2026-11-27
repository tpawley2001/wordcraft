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
fn flags_are_inside_compat_not_at_docpr_root() {
    let mut d = Document::new();
    d.settings.wrap_trail_spaces = true;
    d.settings.do_not_expand_shift_return = true;
    d.settings.sum_paragraph_spacing = true;
    let r = parsed(&d);
    let c = r.child("w:compat").expect("compat");
    for name in ["w:wrapTrailSpaces", "w:doNotExpandShiftReturn", "w:doNotUseHTMLParagraphAutoSpacing"] {
        on(c, name);
        assert!(r.child(name).is_none());
    }
}
#[test]
fn false_flags_do_not_turn_on_compatibility() {
    let r = parsed(&Document::new());
    if let Some(c) = r.child("w:compat") {
        for name in ["w:wrapTrailSpaces", "w:doNotExpandShiftReturn", "w:doNotUseHTMLParagraphAutoSpacing"] {
            assert!(c.child(name).is_none());
        }
    }
}
