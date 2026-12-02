//! Insert › Quick Parts › Document Property: content controls bound to a document property
//! through `w:dataBinding` (ECMA-376 Part 1 §17.5.2.6), kept in step with it both ways.
//!
//! The binding names a store (the core properties part, the extended properties part or the
//! cover-page properties custom XML store) and an XPath to the property's element. Publish Date
//! is a date picker: its property holds `YYYY-MM-DD` and the control shows it in its own format. A bound control shows the property's value, or its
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
    Abstract,
    Author,
    Category,
    Comments,
    Company,
    CompanyAddress,
    CompanyEmail,
    CompanyFax,
    CompanyPhone,
    Keywords,
    Manager,
    PublishDate,
    Status,
    Subject,
    Title,
}

impl DocProperty {
    /// Every one, in the Document Property menu's order.
    pub const ALL: [DocProperty; 15] = [
        DocProperty::Abstract,
        DocProperty::Author,
        DocProperty::Category,
        DocProperty::Comments,
        DocProperty::Company,
        DocProperty::CompanyAddress,
        DocProperty::CompanyEmail,
        DocProperty::CompanyFax,
        DocProperty::CompanyPhone,
        DocProperty::Keywords,
        DocProperty::Manager,
        DocProperty::PublishDate,
        DocProperty::Status,
        DocProperty::Subject,
        DocProperty::Title,
    ];

    /// The `property` parameter of `insert.documentProperty`.
    pub fn param(self) -> &'static str {
        match self {
            DocProperty::Abstract => "abstract",
            DocProperty::CompanyAddress => "companyAddress",
            DocProperty::CompanyEmail => "companyEmail",
            DocProperty::CompanyFax => "companyFax",
            DocProperty::CompanyPhone => "companyPhone",
            DocProperty::PublishDate => "publishDate",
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
            DocProperty::Abstract => "Abstract",
            DocProperty::CompanyAddress => "Company Address",
            DocProperty::CompanyEmail => "Company E-mail",
            DocProperty::CompanyFax => "Company Fax",
            DocProperty::CompanyPhone => "Company Phone",
            DocProperty::PublishDate => "Publish Date",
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
            _ => return None,
        })
    }

    /// The cover-page properties store's element for the property, if it is kept there.
    pub fn cover_element(self) -> Option<&'static str> {
        match self {
            DocProperty::Abstract => Some("Abstract"),
            DocProperty::CompanyAddress => Some("CompanyAddress"),
            DocProperty::CompanyEmail => Some("CompanyEmail"),
            DocProperty::CompanyFax => Some("CompanyFax"),
            DocProperty::CompanyPhone => Some("CompanyPhone"),
            DocProperty::PublishDate => Some("PublishDate"),
            _ => None,
        }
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
        self.binding_xml_for(wordcraft_doc::cover::DEFAULT_ITEM_ID)
    }

    /// [`DocProperty::binding_xml`], with `cover_store` as the cover-page store's item id.
    pub fn binding_xml_for(self, cover_store: &str) -> String {
        let (mappings, xpath, store) = match (self.core_element(), self.app_element(), self.cover_element()) {
            (Some((local, dc)), _, _) => {
                let prefix = if dc { "ns0" } else { "ns1" };
                (format!("xmlns:ns0='{DC_NS}' xmlns:ns1='{CP_NS}'"), format!("/ns1:coreProperties[1]/{prefix}:{local}[1]"), CORE_STORE.to_string())
            }
            (None, Some(name), _) => (format!("xmlns:ns0='{APP_NS}'"), format!("/ns0:Properties[1]/ns0:{name}[1]"), APP_STORE.to_string()),
            (None, None, Some(name)) => (
                format!("xmlns:ns0='{}'", wordcraft_doc::cover::NS),
                format!("/ns0:{}[1]/ns0:{name}[1]", wordcraft_doc::cover::ROOT),
                xml_attr(cover_store),
            ),
            (None, None, None) => (String::new(), String::new(), CORE_STORE.to_string()),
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
            _ => self.cover_element().and_then(|e| doc.cover.get(e)).unwrap_or_default().to_string(),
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
            _ => {
                if let Some(e) = self.cover_element() {
                    doc.cover.set(e, value);
                }
            }
        }
    }
}

/// An extended property the model keeps as the file had it ([`wordcraft_doc::APP_KEPT`]).
pub(crate) fn kept_app_property(doc: &Document, name: &str) -> String {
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

use wordcraft_doc::cover::{tag_attr as attr, xpath_steps};

/// `v` with the characters an attribute value can't hold as they are escaped.
fn xml_attr(v: &str) -> String {
    v.replace('&', "&amp;").replace('"', "&quot;").replace('\'', "&apos;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The document property a control is bound to: its `w:dataBinding` names the core or
/// extended properties store, or the cover-page store under Word's item id, and one of the
/// properties [`DocProperty`] knows. Matched on the store id and local names, so any prefix
/// numbering is recognised.
pub fn bound_property(c: &ContentControl) -> Option<DocProperty> {
    bound_property_with(&wordcraft_doc::CoverProps::default(), c)
}

/// [`bound_property`] in `doc`, whose cover-page store may have its own item id.
pub fn bound_property_in(doc: &Document, c: &ContentControl) -> Option<DocProperty> {
    bound_property_with(&doc.cover, c)
}

fn bound_property_with(cover: &wordcraft_doc::CoverProps, c: &ContentControl) -> Option<DocProperty> {
    if let Some(e) = wordcraft_doc::cover::bound_element(cover, &c.extra) {
        return DocProperty::ALL.into_iter().find(|d| d.cover_element() == Some(e));
    }
    let xml = wordcraft_doc::cover::data_binding(&c.extra)?;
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

pub(super) fn stories(doc: &Document) -> Vec<StoryRef> {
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
            let Some(prop) = bound_property_in(doc, &r.control) else { continue };
            let inside =
                |o: &ControlRange| (&r.start.path, r.start.off) < (&o.start.path, o.start.off) && (&o.end.path, o.end.off) < (&r.end.path, r.end.off);
            let encloses =
                |o: &ControlRange| (&o.start.path, o.start.off) < (&r.start.path, r.start.off) && (&r.end.path, r.end.off) < (&o.end.path, o.end.off);
            if ranges.iter().any(|o| inside(o) || (encloses(o) && bound_property_in(doc, &o.control).is_some())) {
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

/// What a control bound to a property holding `value` shows: a date picker shows a date in its
/// format (a dateTime by its date), anything else as is; one line.
pub(super) fn display(c: &ContentControl, value: &str) -> String {
    if let ControlKind::Date { format, .. } = &c.kind
        && let Some((y, m, d)) = super::parse_date(value.trim())
    {
        let format = if format.trim().is_empty() { DATE_FORMAT } else { format.as_str() };
        return super::format_date_value(format, y, m, d);
    }
    one_line(value)
}

/// The property value a bound control's shown text gives: a date picker showing its picked date
/// gives that date (`YYYY-MM-DD`), anything else its text.
fn control_value(b: &Bound) -> String {
    if let ControlKind::Date { full_date, .. } = &b.range.control.kind
        && let Some((y, m, d)) = super::parse_date(full_date)
        && display(&b.range.control, full_date) == b.shown
    {
        return format!("{y:04}-{m:02}-{d:02}");
    }
    b.shown.clone()
}

/// Replace a bound control's content with `value`, or its placeholder when `value` is empty.
/// Returns the old and new end of the content (same paragraph), or `None` when nothing changed.
fn rewrite(doc: &mut Document, r: &ControlRange, value: &str) -> Option<(Pos, Pos)> {
    rewrite_shown(doc, r, value, display(&r.control, value))
}

/// [`rewrite`], showing `shown` for a non-empty `value`.
pub(super) fn rewrite_shown(doc: &mut Document, r: &ControlRange, value: &str, shown: String) -> Option<(Pos, Pos)> {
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
        (shown, props, false)
    };
    if cs != r.end {
        doc.delete_range(&cs, &r.end).ok()?;
    }
    let end = if text.is_empty() { cs.clone() } else { doc.insert_text(&cs, &text, &props).ok()? };
    if let Some(c) = doc.control_mut(&r.start) {
        c.showing_placeholder = placeholder;
        // A date picker's date is the property's, when it is a date.
        if let ControlKind::Date { full_date, .. } = &mut c.kind {
            *full_date = super::parse_date(value.trim()).map(|(y, m, d)| format!("{y:04}-{m:02}-{d:02}T00:00:00Z")).unwrap_or_default();
        }
    }
    Some((r.end.clone(), end))
}

/// Move `p` for a rewrite of the content ending at `old` (now ending at `new`) that started at
/// `cs`.
pub(super) fn shift(p: &mut Pos, cs: &Pos, old: &Pos, new: &Pos) {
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
            (display(&b.range.control, &value) != b.shown).then_some((b.range, value))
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
            values.push((prop, control_value(b)));
        }
    }
    let mut anchor = s.sel.anchor.clone();
    let mut focus = s.sel.focus.clone();
    apply(&mut s.doc, bound, &values, &mut [&mut anchor, &mut focus]);
    s.sel.anchor = anchor;
    s.sel.focus = focus;
}

/// The date format of a Publish Date control, as Word's.
const DATE_FORMAT: &str = "M/d/yyyy";

/// A one-line plain text control (for Publish Date, a date picker) titled with the property's
/// name, bound to it, showing `placeholder` while the property is empty.
pub(crate) fn bound_control(prop: DocProperty, placeholder: &str) -> ContentControl {
    let kind = if prop == DocProperty::PublishDate {
        ControlKind::Date {
            full_date: String::new(),
            format: DATE_FORMAT.into(),
            lid: "en-US".into(),
            calendar: "gregorian".into(),
            store_as: "date".into(),
        }
    } else {
        ControlKind::Text { multi_line: false }
    };
    let mut ctl = ContentControl::new(kind);
    ctl.title = prop.menu_name().to_string();
    ctl.placeholder_text = placeholder.to_string();
    ctl.extra.push(prop.binding_xml());
    ctl
}

/// `insert.documentProperty`: a plain text content control (Publish Date: a date picker) titled
/// with the property's name and bound to it, showing its value (or `[Name]` while it is empty), in
/// place of the selection.
pub fn insert_document_property(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::str(v, "property").ok_or_else(|| CmdError::Params("`property` is required".into()))?;
    let prop = DocProperty::from_param(name).ok_or_else(|| {
        let names: Vec<&str> = DocProperty::ALL.iter().map(|d| d.param()).collect();
        CmdError::Params(format!("`property` is one of {}", names.join(", ")))
    })?;
    let mut ctl = bound_control(prop, &format!("[{}]", prop.menu_name()));
    // A cover-page property binds to the document's own store id.
    if prop.cover_element().is_some() {
        ctl.extra.retain(|x| wordcraft_doc::cover::data_binding(std::slice::from_ref(x)).is_none());
        ctl.extra.push(prop.binding_xml_for(s.doc.cover.item_id()));
    }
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
        // The cover-page store, as Word's files bind to it, is the Abstract property.
        c.extra.push(
            "<w:dataBinding w:prefixMappings=\"xmlns:ns0='http://schemas.microsoft.com/office/2006/coverPageProps'\" w:xpath=\"/ns0:CoverPageProperties[1]/ns0:Abstract[1]\" w:storeItemID=\"{55AF091B-3C7A-41E3-B477-F2FDAA23CFDA}\"/>".into(),
        );
        assert_eq!(bound_property(&c), Some(DocProperty::Abstract));
        // Another custom XML store is not one of these.
        let mut c = ContentControl::new(ControlKind::Text { multi_line: false });
        c.extra.push(
            "<w:dataBinding w:xpath=\"/ns0:CoverPageProperties[1]/ns0:Abstract[1]\" w:storeItemID=\"{00000000-0000-0000-0000-000000000001}\"/>"
                .into(),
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
