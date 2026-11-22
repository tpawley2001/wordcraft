//! The cover-page properties (Abstract, Company Address, Company E-mail, Company Fax, Company
//! Phone, Publish Date): Insert › Quick Parts › Document Property lists them beside the core and
//! extended properties. A DOCX keeps them in a custom XML data store (ECMA-376 Part 1 §15.2.5)
//! whose root is `CoverPageProperties` in [`NS`]; content controls bind to it by its item id.

use serde::{Deserialize, Serialize};

use crate::{Document, StoryRef};

/// The store's namespace.
pub const NS: &str = "http://schemas.microsoft.com/office/2006/coverPageProps";
/// The store's root element (local name).
pub const ROOT: &str = "CoverPageProperties";
/// The item id Word gives the store, used when a document has none of its own.
pub const DEFAULT_ITEM_ID: &str = "{55AF091B-3C7A-41E3-B477-F2FDAA23CFDA}";
/// The longest value kept (characters).
pub const MAX_VALUE: usize = 4096;

/// The six values (empty: not set) and the store's item id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CoverProps {
    /// `PublishDate`: an xsd:date (`YYYY-MM-DD`) when set here; a file may hold a dateTime or any text.
    pub publish_date: String,
    pub abstract_text: String,
    pub company_address: String,
    pub company_phone: String,
    pub company_fax: String,
    pub company_email: String,
    /// The store's `ds:itemID`, as read (else [`DEFAULT_ITEM_ID`]).
    pub item_id: String,
}

impl Default for CoverProps {
    fn default() -> Self {
        CoverProps {
            publish_date: String::new(),
            abstract_text: String::new(),
            company_address: String::new(),
            company_phone: String::new(),
            company_fax: String::new(),
            company_email: String::new(),
            item_id: DEFAULT_ITEM_ID.to_string(),
        }
    }
}

/// The store's children, in the order they are written.
pub const ELEMENTS: [&str; 6] = ["PublishDate", "Abstract", "CompanyAddress", "CompanyPhone", "CompanyFax", "CompanyEmail"];

impl CoverProps {
    /// The value of the store element `local`, if it is one.
    pub fn get(&self, local: &str) -> Option<&str> {
        Some(match local {
            "PublishDate" => &self.publish_date,
            "Abstract" => &self.abstract_text,
            "CompanyAddress" => &self.company_address,
            "CompanyPhone" => &self.company_phone,
            "CompanyFax" => &self.company_fax,
            "CompanyEmail" => &self.company_email,
            _ => return None,
        })
    }

    /// Set the store element `local` (cut to [`MAX_VALUE`] characters); `false` if it is not one.
    pub fn set(&mut self, local: &str, value: &str) -> bool {
        let dst = match local {
            "PublishDate" => &mut self.publish_date,
            "Abstract" => &mut self.abstract_text,
            "CompanyAddress" => &mut self.company_address,
            "CompanyPhone" => &mut self.company_phone,
            "CompanyFax" => &mut self.company_fax,
            "CompanyEmail" => &mut self.company_email,
            _ => return false,
        };
        *dst = value.chars().take(MAX_VALUE).collect();
        true
    }

    /// Whether any value is set.
    pub fn any_set(&self) -> bool {
        ELEMENTS.iter().any(|e| self.get(e).is_some_and(|v| !v.is_empty()))
    }

    /// The store's item id: the one read, else Word's.
    pub fn item_id(&self) -> &str {
        let id = self.item_id.trim();
        if id.is_empty() { DEFAULT_ITEM_ID } else { id }
    }

    /// Whether `store` (a `w:storeItemID`) names this store: its own id or Word's.
    pub fn is_store(&self, store: &str) -> bool {
        let store = store.trim();
        store.eq_ignore_ascii_case(self.item_id()) || store.eq_ignore_ascii_case(DEFAULT_ITEM_ID)
    }
}

/// The value of attribute `local` (any prefix) in the start tag `xml`, the common entities
/// unescaped.
pub fn tag_attr(xml: &str, local: &str) -> Option<String> {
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

/// The `w:dataBinding` element among a control's kept markup, if it has one.
pub fn data_binding(extra: &[String]) -> Option<&String> {
    extra.iter().find(|x| {
        let name = x.trim_start().trim_start_matches('<');
        let name = name.split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>').next().unwrap_or("");
        name.rsplit(':').next() == Some("dataBinding")
    })
}

/// The local names of an XPath's steps (`/ns0:CoverPageProperties[1]/ns0:Abstract[1]` →
/// CoverPageProperties, Abstract).
pub fn xpath_steps(xpath: &str) -> Vec<&str> {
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

/// The store element a control's `w:dataBinding` names, when it binds to `cover`'s store (its
/// id or Word's) at `/CoverPageProperties/<element>` (any prefixes).
pub fn bound_element(cover: &CoverProps, extra: &[String]) -> Option<&'static str> {
    let xml = data_binding(extra)?;
    let store = tag_attr(xml, "storeItemID")?;
    if !cover.is_store(&store) {
        return None;
    }
    let xpath = tag_attr(xml, "xpath")?;
    let steps = xpath_steps(&xpath);
    let [root, leaf] = steps.as_slice() else { return None };
    if *root != ROOT {
        return None;
    }
    ELEMENTS.into_iter().find(|e| e == leaf)
}

impl Document {
    /// Whether a content control anywhere in the document binds to the cover-page store.
    pub fn binds_cover_store(&self) -> bool {
        std::iter::once(StoryRef::Body)
            .chain(self.parts.keys().map(|k| StoryRef::Part(*k)))
            .any(|story| self.control_ranges(story).iter().any(|r| bound_element(&self.cover, &r.control.extra).is_some()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binding_names_its_element_with_any_prefix_and_either_id() {
        let mut cover = CoverProps { item_id: "{11111111-2222-3333-4444-555555555555}".into(), ..Default::default() };
        let b = |store: &str, xpath: &str| vec![format!("<w:dataBinding w:xpath=\"{xpath}\" w:storeItemID=\"{store}\"/>")];
        assert_eq!(bound_element(&cover, &b(DEFAULT_ITEM_ID, "/ns0:CoverPageProperties[1]/ns0:Abstract[1]")), Some("Abstract"));
        assert_eq!(bound_element(&cover, &b("{11111111-2222-3333-4444-555555555555}", "/x:CoverPageProperties/x:CompanyFax")), Some("CompanyFax"));
        assert_eq!(bound_element(&cover, &b("{00000000-0000-0000-0000-000000000000}", "/ns0:CoverPageProperties[1]/ns0:Abstract[1]")), None);
        assert_eq!(bound_element(&cover, &b(DEFAULT_ITEM_ID, "/ns0:Other[1]/ns0:Abstract[1]")), None);
        assert!(cover.set("Abstract", &"x".repeat(MAX_VALUE + 10)));
        assert!(cover.abstract_text.chars().count() <= MAX_VALUE);
        assert!(!cover.set("Nope", "x"));
    }
}
