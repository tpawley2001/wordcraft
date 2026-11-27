//! Word 2003 XML `w:docPr` → `settings.xml`: the font-embedding preferences.
//!
//! `w:embedTrueTypeFonts` and `w:saveSubsetFonts` keep their names (ECMA-376 Part 1, §17.8.3.7
//! and §17.8.3.16); Word 2003's `w:doNotEmbedSystemFonts` becomes `w:embedSystemFonts`
//! (§17.8.3.8) with its value turned round. Only the preference is kept: a Word 2003 XML Document
//! carries no font data.
use crate::xml::{El, Node};

/// Direct settings past this many are not looked at (the Word 2003 reader's settings budget).
const MAX_SETTINGS: usize = 256;

/// Legacy name, modern name, whether the value is turned round; in `CT_Settings` order.
const FONT_SETTINGS: [(&str, &str, bool); 3] = [
    ("w:embedTrueTypeFonts", "w:embedTrueTypeFonts", false),
    ("w:doNotEmbedSystemFonts", "w:embedSystemFonts", true),
    ("w:saveSubsetFonts", "w:saveSubsetFonts", false),
];

/// An on/off setting's value: no `w:val` is on; anything other than the six spellings is invalid.
fn on_off(el: &El) -> Option<bool> {
    match el.attr("w:val") {
        None | Some("on" | "true" | "1") => Some(true),
        Some("off" | "false" | "0") => Some(false),
        Some(_) => None,
    }
}

/// The modern `w:settings` children for `doc_pr`'s font-embedding preferences, in schema order.
pub(crate) fn convert(doc_pr: Option<&El>) -> Vec<Node> {
    let Some(doc_pr) = doc_pr else { return Vec::new() };
    let settings: Vec<&El> = doc_pr.els().take(MAX_SETTINGS).collect();
    FONT_SETTINGS
        .iter()
        .filter_map(|&(old, new, inverted)| {
            let value = settings.iter().find(|e| e.name == old).and_then(|e| on_off(e))?;
            let on = value != inverted;
            Some(Node::El(El { name: new.into(), attrs: vec![("w:val".into(), if on { "1" } else { "0" }.into())], kids: Vec::new() }))
        })
        .collect()
}

#[cfg(test)]
#[path = "tests_wml2003_import_fonts.rs"]
mod tests;
