//! Synthetic cases authored for this project; no external fixture content.
use super::export;
use crate::xml::El;
use wordcraft_doc::Document;

fn parsed(doc: &Document) -> El {
    let root = El { name: "w:docPr".into(), attrs: vec![("xmlns:w".into(), crate::flat::W2003_NS.into())], kids: export(doc) };
    crate::xml::parse_ns(root.to_xml().as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap()
}
fn val<'a>(root: &'a El, name: &'a str) -> &'a str {
    let nodes: Vec<_> = root.children(name).collect();
    assert_eq!(nodes.len(), 1, "one {name}, got {}", root.to_xml());
    nodes[0].attr("w:val").unwrap()
}
#[test]
fn view_is_not_always_print() {
    use wordcraft_doc::SavedView as V;
    for (mode, expected) in [(None, "print"), (Some(V::Web), "web"), (Some(V::Outline), "outline"), (Some(V::Draft), "normal")] {
        let mut d = Document::new();
        d.settings.view = mode;
        assert_eq!(val(&parsed(&d), "w:view"), expected);
    }
}
#[test]
fn zoom_retains_percent_and_legacy_fit_names() {
    use wordcraft_doc::{Zoom, ZoomFit as Z};
    for (fit, expected) in
        [(None, None), (Some(Z::OnePage), Some("full-page")), (Some(Z::PageWidth), Some("best-fit")), (Some(Z::TextWidth), Some("text-fit"))]
    {
        let mut d = Document::new();
        d.settings.zoom = Some(Zoom { percent: 175, fit });
        let r = parsed(&d);
        let z = r.child("w:zoom").expect("zoom");
        assert_eq!(r.children("w:zoom").count(), 1);
        assert_eq!(z.attr("w:percent"), Some("175"));
        if let Some(e) = expected {
            assert_eq!(z.attr("w:val"), Some(e));
        } else {
            assert!(matches!(z.attr("w:val"), None | Some("none")));
        }
    }
}
