//! Word 2003 XML hyphenation settings; activated by the integration task.
use crate::xml::{El, Node};
use wordcraft_doc::Document;

pub(crate) fn export(doc: &Document) -> Vec<Node> {
    let s = &doc.settings;
    let mut nodes = Vec::new();
    if s.auto_hyphenation {
        nodes.push(Node::El(El { name: "w:autoHyphenation".into(), ..El::default() }));
    }
    if s.consecutive_hyphen_limit > 0 {
        nodes.push(Node::El(El {
            name: "w:consecutiveHyphenLimit".into(),
            attrs: vec![("w:val".into(), s.consecutive_hyphen_limit.min(32_767).to_string())],
            ..El::default()
        }));
    }
    if s.hyphenation_zone.is_finite() && (s.hyphenation_zone - wordcraft_doc::DEFAULT_HYPHENATION_ZONE).abs() > 0.01 {
        nodes.push(Node::El(El {
            name: "w:hyphenationZone".into(),
            attrs: vec![("w:val".into(), crate::units::twips(s.hyphenation_zone.clamp(0.0, 1584.0)))],
            ..El::default()
        }));
    }
    if !s.hyphenate_caps {
        nodes.push(Node::El(El { name: "w:doNotHyphenateCaps".into(), ..El::default() }));
    }
    nodes
}

#[cfg(test)]
#[path = "tests_wml2003_export_hyphen.rs"]
mod tests;
