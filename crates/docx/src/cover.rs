//! The cover-page properties store: a custom XML data storage part (ECMA-376 Part 1 §15.2.5)
//! whose root is `CoverPageProperties` in [`wordcraft_doc::cover::NS`], with its properties part
//! (§15.2.6) naming the store's item id. Read into [`wordcraft_doc::CoverProps`]; written back
//! when a value is set or a content control binds to it.

use wordcraft_doc::cover::{ELEMENTS, NS, ROOT};
use wordcraft_doc::{CoverProps, Document};

use crate::xml::{El, W, parse_ns};

/// The custom XML properties namespace (`ds:`).
const DS_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/customXml";
/// Canonical prefix the store's namespace is read under.
const PREFIX: &str = "cpp";

/// The store's root in `bytes`, if the part is a cover-page properties store (any prefix).
pub(crate) fn store_root(bytes: &[u8]) -> Option<El> {
    let root = parse_ns(bytes, &[(PREFIX, NS)]).ok()?;
    (root.name == format!("{PREFIX}:{ROOT}")).then_some(root)
}

/// The values in a store's root; unknown children are ignored, each value is capped.
pub(crate) fn read_values(root: &El, cover: &mut CoverProps) {
    for e in root.els() {
        let Some(local) = e.name.strip_prefix(PREFIX).and_then(|n| n.strip_prefix(':')) else { continue };
        if ELEMENTS.contains(&local) {
            cover.set(local, &e.text());
        }
    }
}

/// The `ds:itemID` of a custom XML properties part, if it has one that looks like a GUID.
pub(crate) fn item_id(bytes: &[u8]) -> Option<String> {
    let root = parse_ns(bytes, &[("ds", DS_NS)]).ok()?;
    let id = root.attr("ds:itemID")?.trim();
    let ok = id.len() <= 64 && !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, '{' | '}' | '-'));
    ok.then(|| id.to_string())
}

/// Whether the document needs the store written: a value is set or a control binds to it.
pub(crate) fn needed(doc: &Document) -> bool {
    doc.cover.any_set() || doc.binds_cover_store()
}

/// The store part.
pub(crate) fn store_xml(cover: &CoverProps) -> Vec<u8> {
    let mut w = W::new();
    w.open(ROOT, &[("xmlns", NS)]);
    for e in ELEMENTS {
        w.leaf(e, &[], cover.get(e).unwrap_or(""));
    }
    w.close(ROOT);
    w.into_bytes()
}

/// The store's properties part.
pub(crate) fn props_xml(cover: &CoverProps) -> Vec<u8> {
    let mut w = W::new();
    w.open("ds:datastoreItem", &[("ds:itemID", cover.item_id()), ("xmlns:ds", DS_NS)]);
    w.open("ds:schemaRefs", &[]);
    w.empty("ds:schemaRef", &[("ds:uri", NS)]);
    w.close("ds:schemaRefs");
    w.close("ds:datastoreItem");
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::Package;

    const ID: &str = "{0A1B2C3D-4E5F-6071-8293-A4B5C6D7E8F9}";

    fn parts(bytes: &[u8]) -> Vec<String> {
        Package::open(bytes).map(|p| p.names().map(str::to_string).collect()).unwrap_or_default()
    }

    fn cover_parts(bytes: &[u8]) -> usize {
        let Ok(pkg) = Package::open(bytes) else { return 0 };
        pkg.names().filter(|n| pkg.get(n).is_some_and(|b| store_root(b).is_some())).count()
    }

    /// A package with a cover-page store (root prefixed `p:`) and an unrelated custom XML part.
    fn with_store() -> Vec<u8> {
        let mut doc = Document::from_text("Body");
        doc.cover.abstract_text = "seed".into();
        let bytes = crate::write(&doc).unwrap_or_default();
        let Ok(pkg) = Package::open(&bytes) else { return bytes };
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for name in pkg.names() {
            let mut b = pkg.get(name).map(|b| b.to_vec()).unwrap_or_default();
            if store_root(&b).is_some() {
                b = format!("<p:CoverPageProperties xmlns:p=\"{NS}\"><p:PublishDate>2026-11-21T00:00:00</p:PublishDate><p:Abstract>An abstract</p:Abstract><p:Unknown>x</p:Unknown><p:CompanyFax>555-0199</p:CompanyFax></p:CoverPageProperties>").into_bytes();
            } else if item_id(&b).is_some() {
                b = String::from_utf8_lossy(&b).replace(wordcraft_doc::cover::DEFAULT_ITEM_ID, ID).into_bytes();
            }
            entries.push((name.to_string(), b));
        }
        crate::package::zip_entries(&entries).unwrap_or_default()
    }

    #[test]
    fn a_store_with_a_prefixed_root_is_read_with_its_item_id() {
        let doc = crate::read(&with_store()).unwrap();
        assert_eq!(doc.cover.abstract_text, "An abstract");
        assert_eq!(doc.cover.company_fax, "555-0199");
        assert_eq!(doc.cover.publish_date, "2026-11-21T00:00:00");
        assert_eq!(doc.cover.item_id(), ID);
    }

    #[test]
    fn the_read_item_id_is_written_back_and_the_store_is_not_doubled() {
        let doc = crate::read(&with_store()).unwrap_or_default();
        let bytes = crate::write(&doc).unwrap_or_default();
        assert_eq!(cover_parts(&bytes), 1, "{:?}", parts(&bytes));
        let back = crate::read(&bytes).unwrap_or_default();
        assert_eq!(back.cover.item_id(), ID);
        assert_eq!(back.cover.abstract_text, "An abstract");
    }

    #[test]
    fn a_document_without_cover_values_or_bindings_has_no_store() {
        let bytes = crate::write(&Document::from_text("Plain")).unwrap_or_default();
        assert_eq!(cover_parts(&bytes), 0);
        assert!(!parts(&bytes).iter().any(|n| n.to_ascii_lowercase().starts_with("customxml/")), "{:?}", parts(&bytes));
    }

    #[test]
    fn an_unrelated_custom_xml_part_round_trips_once_beside_the_store() {
        let mut doc = Document::from_text("Body");
        doc.cover.company_phone = "555-0100".into();
        let bytes = crate::write(&doc).unwrap_or_default();
        let Ok(pkg) = Package::open(&bytes) else { panic!("package") };
        // Add a user's custom XML item related from the main document.
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for name in pkg.names() {
            let mut b = pkg.get(name).map(|b| b.to_vec()).unwrap_or_default();
            if name == "word/_rels/document.xml.rels" {
                b = String::from_utf8_lossy(&b)
                    .replace(
                        "</Relationships>",
                        "<Relationship Id=\"rIdUser\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml\" Target=\"../customXml/item9.xml\"/></Relationships>",
                    )
                    .into_bytes();
            }
            entries.push((name.to_string(), b));
        }
        entries.push(("customXml/item9.xml".into(), b"<mine xmlns=\"urn:example:mine\"><v>1</v></mine>".to_vec()));
        let back = crate::read(&crate::package::zip_entries(&entries).unwrap()).unwrap();
        assert_eq!(back.cover.company_phone, "555-0100");
        let again = crate::write(&back).unwrap_or_default();
        let Ok(pkg) = Package::open(&again) else { panic!("package") };
        let mine = pkg.names().filter(|n| pkg.get(n).is_some_and(|b| String::from_utf8_lossy(b).contains("urn:example:mine"))).count();
        assert_eq!(mine, 1, "{:?}", parts(&again));
        assert_eq!(cover_parts(&again), 1, "{:?}", parts(&again));
    }
}
