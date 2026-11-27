//! Word 2003 XML document variables → modern settings children (ECMA-376 §17.15.1.31–32).
use crate::xml::{El, Node};

const MAX_SETTINGS: usize = 256;
// Match read/meta.rs's document-variable limits without changing the reader's defaults.
const MAX_DOC_VARS: usize = 4096;
const MAX_DOC_VAR_NAME: usize = 255;
const MAX_DOC_VAR_VALUE: usize = 65_280;

/// Copy only direct variables and their documented, namespace-qualified attributes.
pub(crate) fn convert(doc_pr: Option<&El>) -> Vec<Node> {
    let mut settings = Vec::new();
    let mut count = 0;
    for source in doc_pr.into_iter().flat_map(El::els).take(MAX_SETTINGS) {
        if source.name != "w:docVars" {
            continue;
        }
        let mut vars = Vec::new();
        for var in source.children("w:docVar") {
            if count >= MAX_DOC_VARS {
                break;
            }
            // El::attr also accepts unqualified aliases; this mapping requires w: attributes.
            let attr = |name: &str| var.attrs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
            let Some(name) = attr("w:name").filter(|name| !name.is_empty() && name.chars().count() <= MAX_DOC_VAR_NAME) else {
                continue;
            };
            let value = attr("w:val").unwrap_or("");
            if value.chars().count() > MAX_DOC_VAR_VALUE {
                continue;
            }
            vars.push(Node::El(El {
                name: "w:docVar".into(),
                attrs: vec![("w:name".into(), name.into()), ("w:val".into(), value.into())],
                kids: Vec::new(),
            }));
            count += 1;
        }
        if !vars.is_empty() {
            settings.push(Node::El(El { name: "w:docVars".into(), attrs: Vec::new(), kids: vars }));
        }
    }
    settings
}
#[cfg(test)]
#[path = "tests_wml2003_import_vars.rs"]
mod tests;
