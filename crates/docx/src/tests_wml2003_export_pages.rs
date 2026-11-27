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
fn on(root: &El, name: &str) {
    let nodes: Vec<_> = root.children(name).collect();
    assert_eq!(nodes.len(), 1, "one {name}, got {}", root.to_xml());
    assert!(matches!(nodes[0].attr("w:val"), None | Some("on")));
}
#[test]
fn facing_pages_flags_are_preserved() {
    let mut d = Document::new();
    d.settings.mirror_margins = true;
    d.settings.even_odd_headers = true;
    d.settings.gutter_at_top = true;
    let r = parsed(&d);
    for n in ["w:mirrorMargins", "w:evenAndOddHeaders", "w:gutterAtTop"] {
        on(&r, n);
    }
}
#[test]
fn booklet_and_two_per_sheet_remain_distinct() {
    let mut d = Document::new();
    d.settings.book_fold = true;
    d.settings.book_fold_reverse = true;
    d.settings.book_fold_sheets = 4;
    d.settings.two_per_sheet = true;
    let r = parsed(&d);
    for n in ["w:bookFoldPrinting", "w:bookFoldRevPrinting", "w:printTwoOnOne"] {
        on(&r, n);
    }
    assert_eq!(val(&r, "w:bookFoldPrintingSheets"), "4");
}
#[test]
fn default_document_has_no_page_mode_flags() {
    let r = parsed(&Document::new());
    for n in ["w:mirrorMargins", "w:evenAndOddHeaders", "w:gutterAtTop", "w:bookFoldPrinting", "w:bookFoldRevPrinting", "w:printTwoOnOne"] {
        assert!(r.child(n).is_none());
    }
}
