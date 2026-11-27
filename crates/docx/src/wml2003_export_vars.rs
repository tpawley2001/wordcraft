//! Word 2003 XML (`w:docPr`) export of document variables: one `w:docVars` holding a `w:docVar`
//! (`w:name`, `w:val`) per variable, in document order (Office 2003 XML Reference Schemas,
//! `docVarsElt`/`docVarElt`; same semantics as ECMA-376 Part 1 §17.15.1.31–32). Values are
//! escaped by the XML tree writer. Activated by the integration task.
use crate::xml::{El, Node};
use wordcraft_doc::Document;

pub(crate) fn export(doc: &Document) -> Vec<Node> {
    if doc.settings.doc_vars.is_empty() {
        return Vec::new();
    }
    let kids = doc
        .settings
        .doc_vars
        .iter()
        .map(|v| {
            Node::El(El {
                name: "w:docVar".into(),
                attrs: vec![("w:name".into(), v.name.clone()), ("w:val".into(), v.value.clone())],
                kids: Vec::new(),
            })
        })
        .collect();
    vec![Node::El(El { name: "w:docVars".into(), attrs: Vec::new(), kids })]
}

#[cfg(test)]
#[path = "tests_wml2003_export_vars.rs"]
mod tests;
