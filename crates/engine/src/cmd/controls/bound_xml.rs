//! Plain-text content controls bound (`w:dataBinding`, ECMA-376 Part 1 §17.5.2.6) to a custom XML
//! data part the document keeps show the value at the binding's XPath when the document is
//! opened, as Word refreshes them from the data. Without `w:multiLine` a newline in the value is
//! dropped; with it each newline is a line break (measured in Word). A binding whose store isn't
//! kept or whose path selects nothing leaves the control's text as it is. Bindings to a document
//! property are [`super::bound`]'s.

use wordcraft_doc::Document;
use wordcraft_doc::control::{ControlKind, ControlRange};
use wordcraft_doc::cover::{data_binding, tag_attr};
use wordcraft_doc::para::LINE_BREAK;
use wordcraft_docx::{XmlBinding, custom_xml_values};

use super::bound::{bound_property_in, rewrite_shown, stories};

/// The text a plain-text control shows for the store's `value`: one line unless `multi_line`.
fn shown(value: &str, multi_line: bool) -> String {
    let v = value.replace("\r\n", "\n");
    if multi_line { v.replace('\r', "\n").replace('\n', &LINE_BREAK.to_string()) } else { v.replace(['\r', '\n'], "") }
}

/// The custom XML binding of a plain-text control: not a document-property binding, holding no
/// other control.
fn binding(doc: &Document, r: &ControlRange, ranges: &[ControlRange]) -> Option<(XmlBinding, bool)> {
    let ControlKind::Text { multi_line } = r.control.kind else { return None };
    if bound_property_in(doc, &r.control).is_some() || r.start.path != r.end.path || r.start.story != r.end.story {
        return None;
    }
    let inside =
        |o: &ControlRange| (&r.start.path, r.start.off) < (&o.start.path, o.start.off) && (&o.end.path, o.end.off) < (&r.end.path, r.end.off);
    if ranges.iter().any(inside) {
        return None;
    }
    let xml = data_binding(&r.control.extra)?;
    let b = XmlBinding {
        store: tag_attr(xml, "storeItemID")?,
        prefix_mappings: tag_attr(xml, "prefixMappings").unwrap_or_default(),
        xpath: tag_attr(xml, "xpath")?,
    };
    Some((b, multi_line))
}

/// When a document is opened: every plain-text control bound to a kept custom XML store shows
/// the store's value.
pub fn refresh(doc: &mut Document) {
    let mut found: Vec<(ControlRange, XmlBinding, bool)> = Vec::new();
    for story in stories(doc) {
        let ranges = doc.control_ranges(story);
        for r in &ranges {
            if let Some((b, multi)) = binding(doc, r, &ranges) {
                found.push((r.clone(), b, multi));
            }
        }
    }
    if found.is_empty() {
        return;
    }
    let bindings: Vec<XmlBinding> = found.iter().map(|(_, b, _)| b.clone()).collect();
    let values = custom_xml_values(doc, &bindings);
    let mut todo: Vec<(ControlRange, String, String)> = found
        .into_iter()
        .zip(values)
        .filter_map(|((r, _, multi), v)| {
            let v = v?;
            let text = shown(&v, multi);
            let same = !r.control.showing_placeholder && doc.control_text(&r) == text;
            (!same).then_some((r, v, text))
        })
        .collect();
    // Last first, so the ranges still to do stay where they are.
    todo.sort_by(|a, b| b.0.start.cmp(&a.0.start));
    for (r, value, text) in todo {
        // An empty value shows the placeholder.
        let value = if text.is_empty() { String::new() } else { value };
        rewrite_shown(doc, &r, &value, text);
    }
}
