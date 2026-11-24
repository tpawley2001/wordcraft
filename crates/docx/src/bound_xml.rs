//! Values for content controls bound (`w:dataBinding`, ECMA-376 Part 1 §17.5.2.6) to a custom XML
//! data part the document keeps (§15.2.5), its store id taken from the part's custom XML
//! properties part (§15.2.6, `ds:datastoreItem/@ds:itemID`).
//!
//! The XPath subset Word writes is evaluated: an absolute location path of element steps, each
//! with an optional positional predicate `[n]`, optionally ending in an attribute step `@name`.
//! Names are matched by namespace URI (from `w:prefixMappings`) and local name, so the prefixes
//! in the binding need not be the part's own.

use std::collections::BTreeMap;

use wordcraft_doc::Document;

use crate::package::{CUSTOM_XML_ROOTS, EMBEDDED_PARTS, EmbeddedManifest, rel_is, rt};
use crate::xml::{El, parse_ns};

/// The canonical prefixes a binding's namespaces are read under, one per distinct URI; a
/// binding with more namespaces than these is not evaluated.
const SLOTS: [&str; 8] = ["xbind0", "xbind1", "xbind2", "xbind3", "xbind4", "xbind5", "xbind6", "xbind7"];
/// Longest XPath evaluated, and most steps in one.
const MAX_XPATH: usize = 4096;
const MAX_STEPS: usize = 64;

/// One binding to evaluate: the store id, the prefix mappings and the XPath, as the control's
/// `w:dataBinding` gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XmlBinding {
    pub store: String,
    pub prefix_mappings: String,
    pub xpath: String,
}

/// The custom XML data parts `doc` keeps, as (store id, part name), in package order.
fn stores(doc: &Document) -> Vec<(String, String)> {
    let Some(roots) = doc.passthrough.get(CUSTOM_XML_ROOTS) else { return Vec::new() };
    let manifest = doc.passthrough.get(EMBEDDED_PARTS).map(|b| EmbeddedManifest::parse(b)).unwrap_or_default();
    let mut out = Vec::new();
    for line in String::from_utf8_lossy(roots).lines() {
        let Some(part) = line.split('\t').nth(2) else { continue };
        let Some(entry) = manifest.parts.get(part) else { continue };
        let id = entry
            .rels
            .iter()
            .filter(|r| !r.external && rel_is(&r.kind, rt::CUSTOM_XML_PROPS))
            .find_map(|r| doc.passthrough.get(&r.target).and_then(|b| crate::cover::item_id(b)));
        if let Some(id) = id {
            out.push((id, part.to_string()));
        }
    }
    out
}

/// The `(prefix, URI)` pairs of a `w:prefixMappings` value (`xmlns:p='uri' xmlns:q="uri"`).
fn mappings(s: &str) -> Vec<(&str, &str)> {
    s.split_whitespace()
        .filter_map(|m| {
            let (prefix, uri) = m.strip_prefix("xmlns:")?.split_once('=')?;
            let uri =
                uri.strip_prefix('\'').and_then(|u| u.strip_suffix('\'')).or_else(|| uri.strip_prefix('"').and_then(|u| u.strip_suffix('"')))?;
            (!prefix.is_empty()).then_some((prefix, uri))
        })
        .collect()
}

/// One step of a parsed path: the canonical name to match and its 1-based position.
struct Step {
    name: String,
    pos: usize,
    attr: bool,
}

fn name_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '\u{b7}'))
}

/// The steps of `xpath`, names canonical under `slots` (binding prefix → canonical prefix);
/// `None` when the path is outside the supported subset.
fn parse_path(xpath: &str, slots: &[(&str, &'static str)]) -> Option<Vec<Step>> {
    let xpath = xpath.trim();
    if xpath.len() > MAX_XPATH {
        return None;
    }
    let rest = xpath.strip_prefix('/')?;
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() > MAX_STEPS {
        return None;
    }
    let mut steps = Vec::new();
    let last = parts.len().saturating_sub(1);
    for (i, raw) in parts.iter().enumerate() {
        let raw = raw.trim();
        let (raw, attr) = match raw.strip_prefix('@') {
            Some(a) if i == last && i > 0 => (a, true),
            Some(_) => return None,
            None => (raw, false),
        };
        let (qname, pos) = match raw.split_once('[') {
            Some((n, pred)) if !attr => {
                let pos: usize = pred.strip_suffix(']')?.trim().parse().ok()?;
                (n.trim(), pos)
            }
            Some(_) => return None,
            None => (raw, 1),
        };
        if pos == 0 {
            return None;
        }
        let name = match qname.split_once(':') {
            Some((prefix, local)) => {
                let slot = slots.iter().find(|(p, _)| *p == prefix)?.1;
                if !name_ok(local) {
                    return None;
                }
                format!("{slot}:{local}")
            }
            None if name_ok(qname) => qname.to_string(),
            None => return None,
        };
        steps.push(Step { name, pos, attr });
    }
    (!steps.is_empty() && steps.first().is_some_and(|s| !s.attr)).then_some(steps)
}

/// The string value at `steps` in `root`: the element's text content or the attribute's value.
fn evaluate(root: &El, steps: &[Step]) -> Option<String> {
    let (first, rest) = steps.split_first()?;
    if root.name != first.name || first.pos != 1 {
        return None;
    }
    let mut at = root;
    for step in rest {
        if step.attr {
            return at.attrs.iter().find(|(k, _)| *k == step.name).map(|(_, v)| v.clone());
        }
        at = at.els().filter(|e| e.name == step.name).nth(step.pos - 1)?;
    }
    Some(at.deep_text())
}

/// The value each of `bindings` shows, when its store is a custom XML data part `doc` keeps and
/// its path selects something there; `None` otherwise (unknown store, unparseable or
/// unsupported path, nothing selected). Each store is parsed once per namespace set.
pub fn custom_xml_values(doc: &Document, bindings: &[XmlBinding]) -> Vec<Option<String>> {
    let stores = stores(doc);
    if stores.is_empty() {
        return vec![None; bindings.len()];
    }
    let mut parsed: BTreeMap<(String, Vec<String>), Option<El>> = BTreeMap::new();
    bindings
        .iter()
        .map(|b| {
            let store = b.store.trim();
            let (_, part) = stores.iter().find(|(id, _)| id.eq_ignore_ascii_case(store))?;
            let maps = mappings(&b.prefix_mappings);
            let mut uris: Vec<String> = maps.iter().map(|(_, u)| u.to_string()).collect();
            uris.sort();
            uris.dedup();
            if uris.len() > SLOTS.len() {
                return None;
            }
            let slot_of = |uri: &str| uris.iter().position(|u| u == uri).and_then(|i| SLOTS.get(i).copied());
            let slots: Vec<(&str, &'static str)> = maps.iter().filter_map(|(p, u)| Some((*p, slot_of(u)?))).collect();
            let steps = parse_path(&b.xpath, &slots)?;
            let root = parsed
                .entry((part.clone(), uris.clone()))
                .or_insert_with(|| {
                    let extra: Vec<(&'static str, &str)> = uris.iter().filter_map(|u| Some((slot_of(u)?, u.as_str()))).collect();
                    doc.passthrough.get(part.as_str()).and_then(|bytes| parse_ns(bytes, &extra).ok())
                })
                .as_ref()?;
            evaluate(root, &steps)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(xml: &str, maps: &str, xpath: &str) -> Option<String> {
        let root = parse_ns(xml.as_bytes(), &[("xbind0", "urn:t")]).ok()?;
        let m = mappings(maps);
        let slots: Vec<(&str, &'static str)> = m.iter().map(|(p, _)| (*p, "xbind0")).collect();
        evaluate(&root, &parse_path(xpath, &slots)?)
    }

    #[test]
    fn the_supported_subset_selects_and_the_rest_does_not() {
        let xml = r#"<r xmlns="urn:t" a="top"><v>one</v><v k="2">tw<i>o</i></v><x:v xmlns:x="urn:other">no</x:v></r>"#;
        let m = "xmlns:p='urn:t'";
        assert_eq!(value(xml, m, "/p:r[1]/p:v[2]").as_deref(), Some("two"));
        assert_eq!(value(xml, m, "/p:r/p:v").as_deref(), Some("one"));
        assert_eq!(value(xml, m, "/p:r[1]/p:v[2]/@k").as_deref(), Some("2"));
        assert_eq!(value(xml, m, "/p:r[1]/@a").as_deref(), Some("top"));
        for bad in ["/p:r[1]/p:v[3]", "/p:r[2]", "//p:v", "/p:r[1]/p:v[last()]", "/q:r[1]", "/r[1]", "p:r[1]", "/@a", "/p:r[1]/@a/p:v", "/p:r[0]", ""]
        {
            assert_eq!(value(xml, m, bad), None, "{bad}");
        }
    }

    #[test]
    fn prefix_mappings_take_either_quote() {
        assert_eq!(mappings(r#"xmlns:a='u1' xmlns:b="u2" junk xmlns='u3'"#), [("a", "u1"), ("b", "u2")]);
    }
}
