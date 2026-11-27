//! Word 2003 XML `w:docPr` children for print and form display flags.
//!
//! Office 2003 XML Reference Schemas (wordnet.xsd) define `printFormsData`,
//! `printPostScriptOverText` and `doNotShadeFormData` as on/off elements; an
//! empty element means on, and an absent one means off. Activated by the
//! integration task that connects all docPr exporters.
use crate::xml::{El, Node};
use wordcraft_doc::Document;

pub(crate) fn export(doc: &Document) -> Vec<Node> {
    let s = &doc.settings;
    [
        ("w:printFormsData", s.print_forms_data),
        ("w:printPostScriptOverText", s.print_postscript_over_text),
        ("w:doNotShadeFormData", s.do_not_shade_form_data),
    ]
    .into_iter()
    .filter(|&(_, on)| on)
    .map(|(name, _)| Node::El(El { name: name.into(), attrs: Vec::new(), kids: Vec::new() }))
    .collect()
}

#[cfg(test)]
#[path = "tests_wml2003_export_print.rs"]
mod tests;
