//! Insert › Quick Parts › Document Property: plain text content controls bound to a document
//! property through `w:dataBinding` (ECMA-376 Part 1 §17.5.2.6), kept in step with it both ways.
//!
//! The binding names a store (the core properties part or the extended properties part) and an
//! XPath to the property's element. A bound control shows the property's value, or its
//! placeholder while the property is empty. Editing a bound control's text sets the property and
//! every other control bound to it; changing the property (File › Info › Properties) changes every
//! bound control; a document opened with a bound control that disagrees with its property shows
//! the property. Bindings are recognised by the store id and the element's local names, so any
//! prefix spelling in the file works.

use serde_json::{Value, json};
use wordcraft_doc::control::{ContentControl, ControlKind, ControlRange};
use wordcraft_doc::{Document, Pos, StoryRef};

use super::{content_base_in, content_props, insert_control, placeholder_props_in};
use crate::{CmdError, CmdResult, Selection, Session, p};

/// The core properties part's store id, as Word writes it.
const CORE_STORE: &str = "{6C3C8BC8-F283-45AE-878A-BAB7291924A1}";
/// The extended (application) properties part's store id, as Word writes it.
const APP_STORE: &str = "{6668398D-A668-4E3E-A5EB-62B293D839F1}";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";
const CP_NS: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";
const APP_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties";
/// The longest value a kept extended property holds (the DOCX reader keeps no longer one).
const MAX_APP_VALUE: usize = 2048;

/// A document property a content control can be bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocProperty {
    Author,
    Category,
    Comments,
    Company,
    Keywords,
    Manager,
    Status,
    Subject,
    Title,
}

impl DocProperty {
    /// Every one, in the Document Property menu's order.
    pub const ALL: [DocProperty; 9] = [
        DocProperty::Author,
        DocProperty::Category,
        DocProperty::Comments,
        DocProperty::Company,
        DocProperty::Keywords,
        DocProperty::Manager,
        DocProperty::Status,
        DocProperty::Subject,
        DocProperty::Title,
    ];

    /// The `property` parameter of `insert.documentProperty`.
    pub fn param(self) -> &'static str {
        match self {
            DocProperty::Author => "author",
            DocProperty::Category => "category",
            DocProperty::Comments => "comments",
            DocProperty::Company => "company",
            DocProperty::Keywords => "keywords",
            DocProperty::Manager => "manager",
            DocProperty::Status => "status",
            DocProperty::Subject => "subject",
            DocProperty::Title => "title",
        }
    }

    /// The name in the menu, which is also the control's title.
    pub fn menu_name(self) -> &'static str {
        match self {
            DocProperty::Author => "Author",
            DocProperty::Category => "Category",
            DocProperty::Comments => "Comments",
            DocProperty::Company => "Company",
            DocProperty::Keywords => "Keywords",
            DocProperty::Manager => "Manager",
            DocProperty::Status => "Status",
            DocProperty::Subject => "Subject",
            DocProperty::Title => "Title",
        }
    }

    pub fn from_param(name: &str) -> Option<DocProperty> {
        DocProperty::ALL.into_iter().find(|d| d.param() == name)
    }

    /// The property element's local name and whether it is in the Dublin Core namespace (else
    /// the core-properties one); `None` for an extended property.
    fn core_element(self) -> Option<(&'static str, bool)> {
        Some(match self {
            DocProperty::Author => ("creator", true),
            DocProperty::Comments => ("description", true),
            DocProperty::Subject => ("subject", true),
            DocProperty::Title => ("title", true),
            DocProperty::Category => ("category", false),
            DocProperty::Keywords => ("keywords", false),
            DocProperty::Status => ("contentStatus", false),
            DocProperty::Company | DocProperty::Manager => return None,
        })
    }

    /// The extended property's element name.
    fn app_element(self) -> Option<&'static str> {
        match self {
            DocProperty::Company => Some("Company"),
            DocProperty::Manager => Some("Manager"),
            _ => None,
        }
    }

    /// The `w:dataBinding` element Word writes for a control bound to this property.
    pub fn binding_xml(self) -> String {
        let (mappings, xpath, store) = match (self.core_element(), self.app_element()) {
            (Some((local, dc)), _) => {
                let prefix = if dc { "ns0" } else { "ns1" };
                (format!("xmlns:ns0='{DC_NS}' xmlns:ns1='{CP_NS}'"), format!("/ns1:coreProperties[1]/{prefix}:{local}[1]"), CORE_STORE)
            }
            (None, Some(name)) => (format!("xmlns:ns0='{APP_NS}'"), format!("/ns0:Properties[1]/ns0:{name}[1]"), APP_STORE),
            (None, None) => (String::new(), String::new(), CORE_STORE),
        };
        format!("<w:dataBinding w:prefixMappings=\"{mappings}\" w:xpath=\"{xpath}\" w:storeItemID=\"{store}\"/>")
    }

    /// The property's value in `doc`.
    pub fn get(self, doc: &Document) -> String {
        let c = &doc.core;
        match self {
            DocProperty::Author => c.creator.clone(),
            DocProperty::Category => c.category.clone(),
            DocProperty::Comments => c.description.clone(),
            DocProperty::Keywords => c.keywords.clone(),
            DocProperty::Status => c.content_status.clone(),
            DocProperty::Subject => c.subject.clone(),
            DocProperty::Title => c.title.clone(),
            DocProperty::Company | DocProperty::Manager => kept_app_property(doc, self.app_element().unwrap_or_default()),
        }
    }

    /// Set the property in `doc`; a summary property set this way is in the file from now on.
    pub fn set(self, doc: &mut Document, value: &str) {
        use wordcraft_doc::InFile::Present;
        let c = &mut doc.core;
        let f = &mut c.in_file;
        let v = value.to_string();
        match self {
            DocProperty::Author => (c.creator, f.creator) = (v, Present),
            DocProperty::Comments => (c.description, f.description) = (v, Present),
            DocProperty::Keywords => (c.keywords, f.keywords) = (v, Present),
            DocProperty::Subject => (c.subject, f.subject) = (v, Present),
            DocProperty::Title => (c.title, f.title) = (v, Present),
            DocProperty::Category => c.category = v,
            DocProperty::Status => c.content_status = v,
            DocProperty::Company | DocProperty::Manager => set_kept_app_property(doc, self.app_element().unwrap_or_default(), value),
        }
    }
}

/// An extended property the model keeps as the file had it ([`wordcraft_doc::APP_KEPT`]).
fn kept_app_property(doc: &Document, name: &str) -> String {
    let Some(bytes) = doc.passthrough.get(wordcraft_doc::APP_KEPT) else { return String::new() };
    let text = String::from_utf8_lossy(bytes);
    text.lines().filter_map(|l| l.split_once('\t')).find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()).unwrap_or_default()
}

/// Set a kept extended property (`Company`, `Manager`): tabs and line breaks become spaces and
/// the value is cut to what a file keeps, so a save writes it back as set.
pub(crate) fn set_kept_app_property(doc: &mut Document, name: &str, value: &str) {
    let mut value: String = value.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect();
    if value.len() > MAX_APP_VALUE {
        let mut end = MAX_APP_VALUE;
        while !value.is_char_boundary(end) {
            end -= 1;
        }
        value.truncate(end);
    }
    let old = doc.passthrough.get(wordcraft_doc::APP_KEPT).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    let mut found = false;
    for line in old.lines() {
        match line.split_once('\t') {
            Some((n, _)) if n.eq_ignore_ascii_case(name) => {
                if !found {
                    lines.push(format!("{name}\t{value}"));
                }
                found = true;
            }
            _ => lines.push(line.to_string()),
        }
    }
    if !found {
        if value.is_empty() {
            return;
        }
        lines.push(format!("{name}\t{value}"));
    }
    let mut text = lines.join("\n");
    text.push('\n');
    doc.passthrough.insert(wordcraft_doc::APP_KEPT.into(), std::sync::Arc::new(text.into_bytes()));
}

/// The value of attribute `local` (any prefix) in the start tag `xml`, entities unescaped.
fn attr(xml: &str, local: &str) -> Option<String> {
    let mut rest = xml;
    while let Some(i) = rest.find(local) {
        let before = rest.get(..i).and_then(|b| b.chars().last());
        let after = rest.get(i + local.len()..).unwrap_or("");
        rest = after;
        if !matches!(before, Some(':') | Some(' ') | Some('\t') | Some('\n') | Some('\r')) {
            continue;
        }
        let Some(after_eq) = after.trim_start().strip_prefix('=') else { continue };
        let after_eq = after_eq.trim_start();
        let Some(q) = after_eq.chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
        let body = after_eq.get(1..).unwrap_or("");
        let value = body.split(q).next().unwrap_or("");
        return Some(value.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"));
    }
    None
}

/// The local names of an XPath's steps (`/ns1:coreProperties[1]/ns0:title[1]` → coreProperties,
/// title).
fn xpath_steps(xpath: &str) -> Vec<&str> {
    xpath
        .split('/')
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            let s = s.trim();
            let s = s.split('[').next().unwrap_or(s);
            s.rsplit(':').next().unwrap_or(s)
        })
        .collect()
}

/// The document property a control is bound to: its `w:dataBinding` names the core or
/// extended properties store and one of the properties [`DocProperty`] knows. Matched on the
/// store id and local names, so any prefix numbering is recognised.
pub fn bound_property(c: &ContentControl) -> Option<DocProperty> {
    let xml = c.extra.iter().find(|x| {
        let name = x.trim_start().trim_start_matches('<');
        let name = name.split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>').next().unwrap_or("");
        name.rsplit(':').next() == Some("dataBinding")
    })?;
    let store = attr(xml, "storeItemID")?;
    let xpath = attr(xml, "xpath")?;
    let steps = xpath_steps(&xpath);
    let [root, leaf] = steps.as_slice() else { return None };
    let store = store.trim();
    if store.eq_ignore_ascii_case(CORE_STORE) {
        if *root != "coreProperties" {
            return None;
        }
        DocProperty::ALL.into_iter().find(|d| d.core_element().is_some_and(|(l, _)| l == *leaf))
    } else if store.eq_ignore_ascii_case(APP_STORE) {
        if *root != "Properties" {
            return None;
        }
        DocProperty::ALL.into_iter().find(|d| d.app_element() == Some(*leaf))
    } else {
        None
    }
}

/// A bound control and the text it shows (empty while its placeholder shows).
struct Bound {
    range: ControlRange,
    prop: DocProperty,
    shown: String,
}

fn stories(doc: &Document) -> Vec<StoryRef> {
    std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|k| StoryRef::Part(*k))).collect()
}

/// Every bound control in `doc` that may be kept in step: not inside another bound control, and
/// holding no other control (whose markers a rewrite would remove).
fn bound_controls(doc: &Document) -> Vec<Bound> {
    let mut out = Vec::new();
    for story in stories(doc) {
        let ranges = doc.control_ranges(story);
        if ranges.is_empty() {
            continue;
        }
        for r in &ranges {
            let Some(prop) = bound_property(&r.control) else { continue };
            let inside =
                |o: &ControlRange| (&r.start.path, r.start.off) < (&o.start.path, o.start.off) && (&o.end.path, o.end.off) < (&r.end.path, r.end.off);
            let encloses =
                |o: &ControlRange| (&o.start.path, o.start.off) < (&r.start.path, r.start.off) && (&r.end.path, r.end.off) < (&o.end.path, o.end.off);
            if ranges.iter().any(|o| inside(o) || (encloses(o) && bound_property(&o.control).is_some())) {
                continue;
            }
            let shown = if r.control.showing_placeholder { String::new() } else { doc.control_text(r) };
            out.push(Bound { range: r.clone(), prop, shown });
        }
    }
    out
}

/// A property value as one line of control text.
pub(crate) fn one_line(v: &str) -> String {
    v.replace("\r\n", " ").chars().map(|c| if matches!(c, '\n' | '\r' | '\u{b}') { ' ' } else { c }).collect()
}

/// Replace a bound control's content with `value`, or its placeholder when `value` is empty.
/// Returns the old and new end of the content (same paragraph), or `None` when nothing changed.
fn rewrite(doc: &mut Document, r: &ControlRange, value: &str) -> Option<(Pos, Pos)> {
    if r.start.path != r.end.path || r.start.story != r.end.story {
        return None;
    }
    let cs = r.content_start();
    let base = content_base_in(doc, r);
    let (text, props, placeholder) = if value.is_empty() {
        let text = r.control.placeholder_shown().to_string();
        (text, placeholder_props_in(doc, &base), true)
    } else {
        let props = match (&r.control.run_props, r.control.showing_placeholder) {
            (Some(rp), true) => content_props(doc, rp),
            _ => base,
        };
        (one_line(value), props, false)
    };
    if cs != r.end {
        doc.delete_range(&cs, &r.end).ok()?;
    }
    let end = if text.is_empty() { cs.clone() } else { doc.insert_text(&cs, &text, &props).ok()? };
    if let Some(c) = doc.control_mut(&r.start) {
        c.showing_placeholder = placeholder;
    }
    Some((r.end.clone(), end))
}

/// Move `p` for a rewrite of the content ending at `old` (now ending at `new`) that started at
/// `cs`.
fn shift(p: &mut Pos, cs: &Pos, old: &Pos, new: &Pos) {
    if p.story != old.story || p.path != old.path || p.off <= cs.off {
        return;
    }
    if p.off >= old.off {
        p.off = p.off - old.off + new.off;
    } else {
        p.off = p.off.min(new.off);
    }
}

/// Bring every bound control in `doc` in step: each property's value is `values`' entry for it
/// when there is one (setting the property), else the property's own. Positions in `keep` move
/// with the rewritten text.
fn apply(doc: &mut Document, bound: Vec<Bound>, values: &[(DocProperty, String)], keep: &mut [&mut Pos]) {
    for (prop, v) in values {
        if prop.get(doc) != *v {
            prop.set(doc, v);
        }
    }
    let mut todo: Vec<(ControlRange, String)> = bound
        .into_iter()
        .filter_map(|b| {
            let value = values.iter().find(|(p, _)| *p == b.prop).map(|(_, v)| v.clone()).unwrap_or_else(|| b.prop.get(doc));
            (one_line(&value) != b.shown).then_some((b.range, value))
        })
        .collect();
    // Last first, so the ranges still to do stay where they are.
    todo.sort_by(|a, b| b.0.start.cmp(&a.0.start));
    for (r, value) in todo {
        let cs = r.content_start();
        if let Some((old, new)) = rewrite(doc, &r, &value) {
            for p in keep.iter_mut() {
                shift(p, &cs, &old, &new);
            }
        }
    }
}

/// When a document is opened: every bound control shows its property's value (empty: its
/// placeholder), as Word refreshes bound controls from the data.
pub fn refresh(doc: &mut Document) {
    let bound = bound_controls(doc);
    if bound.is_empty() {
        return;
    }
    apply(doc, bound, &[], &mut []);
}

/// After a command that changed the document: a property it changed goes to every control
/// bound to it; else a bound control whose text it changed sets the property and the other
/// controls bound to it. Part of the command's own undo step.
pub fn after_command(s: &mut Session, before: &Document) {
    if before.same_content(&s.doc) {
        return;
    }
    let bound = bound_controls(&s.doc);
    if bound.is_empty() {
        return;
    }
    let old: Vec<(StoryRef, i64, String)> =
        bound_controls(before).into_iter().filter_map(|b| b.range.control.id.map(|id| (b.range.start.story, id, b.shown))).collect();
    let mut values: Vec<(DocProperty, String)> = Vec::new();
    for prop in DocProperty::ALL {
        if !bound.iter().any(|b| b.prop == prop) {
            continue;
        }
        let now = prop.get(&s.doc);
        if now != prop.get(before) {
            values.push((prop, now));
            continue;
        }
        let edited = bound.iter().filter(|b| b.prop == prop).find(|b| {
            b.range.control.id.is_some_and(|id| old.iter().any(|(st, oid, shown)| *st == b.range.start.story && *oid == id && *shown != b.shown))
        });
        if let Some(b) = edited {
            values.push((prop, b.shown.clone()));
        }
    }
    let mut anchor = s.sel.anchor.clone();
    let mut focus = s.sel.focus.clone();
    apply(&mut s.doc, bound, &values, &mut [&mut anchor, &mut focus]);
    s.sel.anchor = anchor;
    s.sel.focus = focus;
}

/// A one-line plain text control titled with the property's name, bound to it, showing
/// `placeholder` while the property is empty.
pub(crate) fn bound_control(prop: DocProperty, placeholder: &str) -> ContentControl {
    let mut ctl = ContentControl::new(ControlKind::Text { multi_line: false });
    ctl.title = prop.menu_name().to_string();
    ctl.placeholder_text = placeholder.to_string();
    ctl.extra.push(prop.binding_xml());
    ctl
}

/// `insert.documentProperty`: a plain text content control titled with the property's name and
/// bound to it, showing its value (or `[Name]` while it is empty), in place of the selection.
pub fn insert_document_property(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::str(v, "property").ok_or_else(|| CmdError::Params("`property` is required".into()))?;
    let prop = DocProperty::from_param(name).ok_or_else(|| {
        let names: Vec<&str> = DocProperty::ALL.iter().map(|d| d.param()).collect();
        CmdError::Params(format!("`property` is one of {}", names.join(", ")))
    })?;
    let ctl = bound_control(prop, &format!("[{}]", prop.menu_name()));
    let mut at = super::delete_selection(s)?;
    // A plain text control holds no other control: the new one goes just after it (repeatedly,
    // for one inside another).
    for _ in 0..wordcraft_doc::control::MAX_CONTROL_NESTING {
        match s.doc.control_at(&at) {
            Some(r) if matches!(r.control.kind, ControlKind::Text { .. }) => at = super::after(&r.end),
            _ => break,
        }
    }
    s.sel = Selection::caret(at);
    insert_control(s, &json!({}), ctl)?;
    let value = prop.get(&s.doc);
    if !value.is_empty()
        && let Some(r) = s.doc.control_at(&s.sel.focus)
    {
        rewrite(&mut s.doc, &r, &value);
        s.sel = Selection::caret(r.content_start());
    }
    super::sel_result(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binding_reads_back_and_others_are_not_bindings() {
        for d in DocProperty::ALL {
            let mut c = ContentControl::new(ControlKind::Text { multi_line: false });
            c.extra.push(d.binding_xml());
            assert_eq!(bound_property(&c), Some(d));
        }
        let mut c = ContentControl::new(ControlKind::Text { multi_line: false });
        // A custom XML store (a cover-page property) is not one of these.
        c.extra.push(
            "<w:dataBinding w:prefixMappings=\"xmlns:ns0='http://schemas.microsoft.com/office/2006/coverPageProps'\" w:xpath=\"/ns0:CoverPageProperties[1]/ns0:Abstract[1]\" w:storeItemID=\"{55AF091B-3C7A-41E3-B477-F2FDAA23CFDA}\"/>".into(),
        );
        assert_eq!(bound_property(&c), None);
        // Company is in the extended store, not the core one.
        let mut c = ContentControl::new(ControlKind::Text { multi_line: false });
        c.extra.push(format!("<w:dataBinding w:xpath='/ns1:coreProperties[1]/ns0:Company[1]' w:storeItemID='{CORE_STORE}'/>"));
        assert_eq!(bound_property(&c), None);
    }

    #[test]
    fn a_kept_extended_property_is_replaced_not_repeated() {
        let mut doc = Document::new();
        set_kept_app_property(&mut doc, "Company", "A");
        set_kept_app_property(&mut doc, "Manager", "B\tC");
        set_kept_app_property(&mut doc, "Company", "D");
        assert_eq!((kept_app_property(&doc, "Company"), kept_app_property(&doc, "Manager")), ("D".to_string(), "B C".to_string()));
    }
}
