//! Word 2003 XML paragraph compatibility export; activated by the integration task.
use crate::xml::{El, Node};
use wordcraft_doc::Document;

pub(crate) fn export(doc: &Document) -> Vec<Node> {
    let mut kids = Vec::new();
    for (enabled, name) in [
        (doc.settings.wrap_trail_spaces, "w:wrapTrailSpaces"),
        (doc.settings.do_not_expand_shift_return, "w:doNotExpandShiftReturn"),
        (doc.settings.sum_paragraph_spacing, "w:doNotUseHTMLParagraphAutoSpacing"),
    ] {
        if enabled {
            kids.push(Node::El(El { name: name.into(), attrs: Vec::new(), kids: Vec::new() }));
        }
    }
    if kids.is_empty() { Vec::new() } else { vec![Node::El(El { name: "w:compat".into(), attrs: Vec::new(), kids })] }
}

#[cfg(test)]
#[path = "tests_wml2003_export_compat.rs"]
mod tests;
