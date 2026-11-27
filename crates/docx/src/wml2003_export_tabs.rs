//! Word 2003 XML tab and Asian spacing settings; activated by the integration task.
use crate::xml::{El, Node};
use wordcraft_doc::{CharSpacing, Document};

pub(crate) fn export(doc: &Document) -> Vec<Node> {
    let spacing = match doc.settings.char_spacing {
        CharSpacing::DoNotCompress => "DontCompress",
        CharSpacing::CompressPunctuation => "CompressPunctuation",
        CharSpacing::CompressPunctuationAndJapaneseKana => "CompressPunctuationAndJapaneseKana",
    };
    [("w:defaultTabStop", crate::units::twips(doc.settings.default_tab.clamp(1.0, 1584.0))), ("w:characterSpacingControl", spacing.to_owned())]
        .into_iter()
        .map(|(name, value)| Node::El(El { name: name.into(), attrs: vec![("w:val".into(), value)], kids: Vec::new() }))
        .collect()
}

#[cfg(test)]
#[path = "tests_wml2003_export_tabs.rs"]
mod tests;
