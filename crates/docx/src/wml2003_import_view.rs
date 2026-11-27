//! Saved view and zoom conversion from Word 2003 XML to OOXML settings.
use crate::xml::{El, Node};

/// Convert only direct, owned settings within the legacy settings budget.
pub(crate) fn convert(doc_pr: Option<&El>) -> Vec<Node> {
    doc_pr
        .into_iter()
        .flat_map(El::els)
        .take(256)
        .filter_map(|setting| {
            let attr = |name: &str| setting.attrs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
            let mut attrs = Vec::new();
            match setting.name.as_str() {
                "w:view" => {
                    let view = attr("w:val").filter(|value| matches!(*value, "normal" | "print" | "web" | "outline"))?;
                    attrs.push(("w:val".into(), view.into()));
                }
                "w:zoom" => {
                    if let Some(fit) = attr("w:val").and_then(|value| match value {
                        "none" => Some("none"),
                        "full-page" => Some("fullPage"),
                        "best-fit" => Some("bestFit"),
                        "text-fit" => Some("textFit"),
                        _ => None,
                    }) {
                        attrs.push(("w:val".into(), fit.into()));
                    }
                    if let Some(percent) = attr("w:percent").filter(|value| {
                        !value.is_empty()
                            && value.bytes().all(|byte| byte.is_ascii_digit())
                            && value.parse::<u16>().is_ok_and(|percent| (10..=500).contains(&percent))
                    }) {
                        attrs.push(("w:percent".into(), percent.into()));
                    }
                    if attrs.is_empty() {
                        return None;
                    }
                }
                _ => return None,
            }
            Some(Node::El(El { name: setting.name.clone(), attrs, kids: Vec::new() }))
        })
        .collect()
}
#[cfg(test)]
#[path = "tests_wml2003_import_view.rs"]
mod tests;
