//! Hyphenation settings shared by Word 2003 XML and modern WordprocessingML.
use crate::xml::{El, Node};

/// Convert direct settings only; the modern reader retains its own model caps.
pub(crate) fn convert(doc_pr: Option<&El>) -> Vec<Node> {
    doc_pr
        .into_iter()
        .flat_map(El::els)
        .take(256)
        .filter_map(|setting| {
            let value = match setting.name.as_str() {
                "w:autoHyphenation" | "w:doNotHyphenateCaps" => match setting.attr("w:val") {
                    None | Some("on" | "true" | "1") => "1".to_owned(),
                    Some("off" | "false" | "0") => "0".to_owned(),
                    Some(_) => return None,
                },
                "w:consecutiveHyphenLimit" | "w:hyphenationZone" => {
                    setting.attr("w:val")?.parse::<u32>().ok()?.to_string()
                }
                _ => return None,
            };
            Some(Node::El(El {
                name: setting.name.clone(),
                attrs: vec![("w:val".into(), value)],
                kids: Vec::new(),
            }))
        })
        .collect()
}
#[cfg(test)]
#[path = "tests_wml2003_import_hyphen.rs"]
mod tests;
