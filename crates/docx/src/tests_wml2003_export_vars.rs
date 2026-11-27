//! Synthetic cases authored for this project; no external fixture content.
use super::export;
use crate::xml::El;
use wordcraft_doc::Document;

fn parsed(doc: &Document) -> El {
    let root = El { name: "w:docPr".into(), attrs: vec![("xmlns:w".into(), crate::flat::W2003_NS.into())], kids: export(doc) };
    crate::xml::parse_ns(root.to_xml().as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap()
}
#[test]
fn variables_keep_order_and_escape_without_data_loss() {
    use wordcraft_doc::DocVar;
    let mut d = Document::new();
    d.settings.doc_vars =
        vec![DocVar { name: "A<&\"".into(), value: "first & <second> \"quoted\"".into() }, DocVar { name: "empty".into(), value: String::new() }];
    let r = parsed(&d);
    let vars = r.child("w:docVars").expect("docVars");
    let got: Vec<_> = vars.children("w:docVar").map(|v| (v.attr("w:name").unwrap(), v.attr("w:val").unwrap())).collect();
    assert_eq!(got, vec![("A<&\"", "first & <second> \"quoted\""), ("empty", "")]);
}
#[test]
fn no_variables_means_no_container() {
    assert!(parsed(&Document::new()).child("w:docVars").is_none());
}
