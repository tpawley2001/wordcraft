//! Same-meaning print and form-shading flags for the preparatory Word 2003 XML importer.
use crate::xml::{El, Node};

// Match the legacy settings converter's direct-child budget.
const MAX_SETTINGS: usize = 256;

pub(crate) fn convert(doc_pr: Option<&El>) -> Vec<Node> {
    let Some(doc_pr) = doc_pr else {
        return Vec::new();
    };
    doc_pr
        .els()
        .take(MAX_SETTINGS)
        .filter_map(|setting| {
            let name = match setting.name.as_str() {
                "w:printFormsData" => "w:printFormsData",
                "w:printPostScriptOverText" => "w:printPostScriptOverText",
                "w:doNotShadeFormData" => "w:doNotShadeFormData",
                _ => return None,
            };
            let value = match setting.attr("w:val") {
                None | Some("on" | "true" | "1") => "1",
                Some("off" | "false" | "0") => "0",
                _ => return None,
            };
            Some(Node::El(El { name: name.into(), attrs: vec![("w:val".into(), value.into())], kids: Vec::new() }))
        })
        .collect()
}
#[cfg(test)]
#[path = "tests_wml2003_import_print.rs"]
mod tests;
