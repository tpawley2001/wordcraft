//! Content controls bound (`w:dataBinding`, ECMA-376 Part 1 §17.5.2.6) to a custom XML data part
//! the document keeps, kept in step with the part both ways, as in Word.
//!
//! When a document is opened each bound control shows the value at the binding's XPath: a
//! plain-text control the text (without `w:multiLine` a newline in the value is dropped; with it
//! each newline is a line break, measured in Word), a date picker the date in its format, a
//! drop-down list or combo box the item whose value it is (a combo box with no such item the
//! value as typed), a check box checked for `true` or `1` and unchecked for `false` or `0`.
//! Editing a bound control writes its value into the part (only that node's bytes change) and
//! every other control on the same node follows, in the edit's own undo step. A binding whose
//! store isn't kept or whose path selects nothing leaves the control's text as it is and the part
//! untouched. Rich-text controls are not mapped. Bindings to a document property are
//! [`super::bound`]'s.

use wordcraft_doc::control::{ControlKind, ControlRange};
use wordcraft_doc::cover::{data_binding, tag_attr};
use wordcraft_doc::para::LINE_BREAK;
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_docx::{XmlBinding, custom_xml_values, set_custom_xml_value};

use super::bound::{bound_property_in, display, rewrite_shown, shift, stories};
use super::{content_base_in, parse_date};
use crate::Session;

/// The text a plain-text control shows for the store's `value`: one line unless `multi_line`.
fn shown(value: &str, multi_line: bool) -> String {
    let v = value.replace("\r\n", "\n");
    if multi_line { v.replace('\r', "\n").replace('\n', &LINE_BREAK.to_string()) } else { v.replace(['\r', '\n'], "") }
}

/// The custom XML binding of a plain-text, date, list or check box control: not a
/// document-property binding, holding no other control.
fn binding(doc: &Document, r: &ControlRange, ranges: &[ControlRange]) -> Option<XmlBinding> {
    if !matches!(
        r.control.kind,
        ControlKind::Text { .. }
            | ControlKind::Date { .. }
            | ControlKind::DropDown { .. }
            | ControlKind::ComboBox { .. }
            | ControlKind::CheckBox { .. }
    ) {
        return None;
    }
    if bound_property_in(doc, &r.control).is_some() || r.start.path != r.end.path || r.start.story != r.end.story {
        return None;
    }
    let inside =
        |o: &ControlRange| (&r.start.path, r.start.off) < (&o.start.path, o.start.off) && (&o.end.path, o.end.off) < (&r.end.path, r.end.off);
    if ranges.iter().any(inside) {
        return None;
    }
    let xml = data_binding(&r.control.extra)?;
    Some(XmlBinding {
        store: tag_attr(xml, "storeItemID")?,
        prefix_mappings: tag_attr(xml, "prefixMappings").unwrap_or_default(),
        xpath: tag_attr(xml, "xpath")?,
    })
}

/// Every control in `doc` bound to a custom XML store, with its binding.
fn bound_controls(doc: &Document) -> Vec<(ControlRange, XmlBinding)> {
    let mut out = Vec::new();
    for story in stories(doc) {
        let ranges = doc.control_ranges(story);
        for r in &ranges {
            if let Some(b) = binding(doc, r, &ranges) {
                out.push((r.clone(), b));
            }
        }
    }
    out
}

/// The value a bound control gives its node: a plain-text control its text (line breaks as
/// newlines), a date picker showing its date the date as `w:storeMappedDataAs` says (a dateTime
/// unless `date` or `text`), a list the chosen item's value, a check box `true` or `false`.
/// Empty while the placeholder shows.
fn node_value(doc: &Document, r: &ControlRange) -> String {
    if r.control.showing_placeholder {
        return String::new();
    }
    let text = doc.control_text(r);
    match &r.control.kind {
        ControlKind::Text { .. } => text.replace(LINE_BREAK, "\n"),
        ControlKind::Date { full_date, store_as, .. } => match parse_date(full_date) {
            Some((y, m, d)) if store_as != "text" && display(&r.control, full_date) == text => {
                if store_as == "date" {
                    format!("{y:04}-{m:02}-{d:02}")
                } else {
                    format!("{y:04}-{m:02}-{d:02}T00:00:00")
                }
            }
            _ => text,
        },
        ControlKind::DropDown { items, last_value } | ControlKind::ComboBox { items, last_value } => items
            .iter()
            .filter(|i| i.display == text)
            .map(|i| i.value())
            .find(|v| v == last_value)
            .or_else(|| items.iter().find(|i| i.display == text).map(|i| i.value()))
            .map_or(text.clone(), str::to_string),
        ControlKind::CheckBox { checked, .. } => if *checked { "true" } else { "false" }.to_string(),
        _ => text,
    }
}

/// A check box state written as an XML Schema boolean.
fn boolean(v: &str) -> Option<bool> {
    match v.trim() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// Make the control at `r` show `value`; returns the old and new end of its content when it
/// changed, `None` when it already showed it or can't show it.
fn present(doc: &mut Document, r: &ControlRange, value: &str) -> Option<(Pos, Pos)> {
    let text = if r.control.showing_placeholder { None } else { Some(doc.control_text(r)) };
    match &r.control.kind {
        ControlKind::Text { multi_line } => {
            let want = shown(value, *multi_line);
            if text.as_deref().unwrap_or_default() == want {
                return None;
            }
            // An empty value shows the placeholder.
            rewrite_shown(doc, r, if want.is_empty() { "" } else { value }, want)
        }
        ControlKind::Date { full_date, .. } => {
            let want = if value.trim().is_empty() { String::new() } else { display(&r.control, value) };
            let same_date = parse_date(full_date) == parse_date(value);
            if text.as_deref().unwrap_or_default() == want && same_date {
                return None;
            }
            rewrite_shown(doc, r, if want.is_empty() { "" } else { value }, want)
        }
        ControlKind::DropDown { items, last_value } | ControlKind::ComboBox { items, last_value } => {
            let want = match items.iter().find(|i| i.value() == value) {
                Some(i) => i.display.clone(),
                None if value.is_empty() || matches!(r.control.kind, ControlKind::ComboBox { .. }) => super::bound::one_line(value),
                None => return None,
            };
            if text.as_deref().unwrap_or_default() == want && (last_value == value || want.is_empty()) {
                return None;
            }
            let ends = rewrite_shown(doc, r, if want.is_empty() { "" } else { value }, want);
            if let Some(c) = doc.control_mut(&r.start)
                && let ControlKind::DropDown { last_value, .. } | ControlKind::ComboBox { last_value, .. } = &mut c.kind
            {
                *last_value = value.to_string();
            }
            ends
        }
        ControlKind::CheckBox { checked, checked_char, checked_font, unchecked_char, unchecked_font } => {
            let now = boolean(value)?;
            let (ch, font) = if now { (*checked_char, checked_font) } else { (*unchecked_char, unchecked_font) };
            if *checked == now && text.as_deref() == Some(ch.to_string().as_str()) {
                return None;
            }
            let mut props = content_base_in(doc, r);
            if !font.is_empty() {
                props.font = Some(font.clone());
            }
            let cs = r.content_start();
            if cs != r.end {
                doc.delete_range(&cs, &r.end).ok()?;
            }
            let end = doc.insert_text(&cs, &ch.to_string(), &props).ok()?;
            if let Some(c) = doc.control_mut(&r.start) {
                if let ControlKind::CheckBox { checked, .. } = &mut c.kind {
                    *checked = now;
                }
                c.showing_placeholder = false;
            }
            Some((r.end.clone(), end))
        }
        _ => None,
    }
}

/// Show the store's value in each of `controls` (those whose binding selects something), last
/// first so the ranges still to do stay where they are; positions in `keep` move with the text.
fn show_all(doc: &mut Document, controls: Vec<(ControlRange, XmlBinding)>, keep: &mut [&mut Pos]) {
    if controls.is_empty() {
        return;
    }
    let bindings: Vec<XmlBinding> = controls.iter().map(|(_, b)| b.clone()).collect();
    let values = custom_xml_values(doc, &bindings);
    let mut todo: Vec<(ControlRange, String)> = controls.into_iter().zip(values).filter_map(|((r, _), v)| Some((r, v?))).collect();
    todo.sort_by(|a, b| b.0.start.cmp(&a.0.start));
    for (r, value) in todo {
        let cs = r.content_start();
        if let Some((old, new)) = present(doc, &r, &value) {
            for p in keep.iter_mut() {
                shift(p, &cs, &old, &new);
            }
        }
    }
}

/// When a document is opened: every control bound to a kept custom XML store shows the store's
/// value.
pub fn refresh(doc: &mut Document) {
    let controls = bound_controls(doc);
    show_all(doc, controls, &mut []);
}

/// After a command that changed the document: a bound control whose value it changed writes the
/// value into its node, and every other control on that node shows it. Part of the command's
/// own undo step.
pub fn after_command(s: &mut Session, before: &Document) {
    if before.same_content(&s.doc) {
        return;
    }
    let now = bound_controls(&s.doc);
    if now.is_empty() {
        return;
    }
    let old: Vec<(StoryRef, i64, String)> =
        bound_controls(before).into_iter().filter_map(|(r, _)| Some((r.start.story, r.control.id?, node_value(before, &r)))).collect();
    // The nodes written, and the controls whose edit wrote them.
    let mut written: Vec<(String, String)> = Vec::new();
    let mut edited: Vec<(StoryRef, i64)> = Vec::new();
    for (r, b) in &now {
        let Some(id) = r.control.id else { continue };
        let story = r.start.story;
        let value = node_value(&s.doc, r);
        let changed = old.iter().any(|(st, oid, v)| *st == story && *oid == id && *v != value);
        let key = (b.store.trim().to_ascii_lowercase(), b.xpath.trim().to_string());
        if changed && !written.contains(&key) && set_custom_xml_value(&mut s.doc, b, &value) {
            written.push(key);
            edited.push((story, id));
        }
    }
    if written.is_empty() {
        return;
    }
    let followers: Vec<(ControlRange, XmlBinding)> = now
        .into_iter()
        .filter(|(r, b)| {
            let key = (b.store.trim().to_ascii_lowercase(), b.xpath.trim().to_string());
            written.contains(&key) && !r.control.id.is_some_and(|id| edited.contains(&(r.start.story, id)))
        })
        .collect();
    let mut anchor = s.sel.anchor.clone();
    let mut focus = s.sel.focus.clone();
    show_all(&mut s.doc, followers, &mut [&mut anchor, &mut focus]);
    s.sel.anchor = anchor;
    s.sel.focus = focus;
}
