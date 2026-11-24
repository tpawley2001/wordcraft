//! Values for content controls bound (`w:dataBinding`, ECMA-376 Part 1 §17.5.2.6) to a custom XML
//! data part the document keeps (§15.2.5), its store id taken from the part's custom XML
//! properties part (§15.2.6, `ds:datastoreItem/@ds:itemID`).
//!
//! The XPath subset Word writes is evaluated: an absolute location path of element steps, each
//! with an optional positional predicate `[n]`, optionally ending in an attribute step `@name`.
//! Names are matched by namespace URI (from `w:prefixMappings`) and local name, so the prefixes
//! in the binding need not be the part's own.
//!
//! [`set_custom_xml_value`] writes a control's value back: only the selected element's text or
//! attribute value changes in the part's bytes, so its declarations, prefixes, whitespace and
//! comments stay as they were.

use std::collections::BTreeMap;
use std::sync::Arc;

use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;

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

/// The longest value written back into a part.
const MAX_VALUE: usize = 1 << 20;

/// One step of a path to write at: the namespace URI (`None`: no namespace), local name and
/// 1-based position, or the final attribute.
struct Target {
    uri: Option<String>,
    local: String,
    pos: usize,
    attr: bool,
}

/// The part a binding's store names and its path, resolved to namespace URIs; `None` when the
/// store isn't kept or the path is outside the subset.
fn resolve(doc: &Document, b: &XmlBinding) -> Option<(String, Vec<Target>)> {
    let store = b.store.trim();
    let (_, part) = stores(doc).into_iter().find(|(id, _)| id.eq_ignore_ascii_case(store))?;
    let maps = mappings(&b.prefix_mappings);
    let mut uris: Vec<&str> = maps.iter().map(|(_, u)| *u).collect();
    uris.sort();
    uris.dedup();
    if uris.len() > SLOTS.len() {
        return None;
    }
    let slots: Vec<(&str, &'static str)> = maps.iter().filter_map(|(p, u)| Some((*p, *SLOTS.get(uris.iter().position(|x| x == u)?)?))).collect();
    let steps = parse_path(&b.xpath, &slots)?;
    let targets = steps
        .into_iter()
        .map(|s| {
            let (uri, local) = match s.name.split_once(':') {
                Some((slot, local)) => (Some(uris.get(SLOTS.iter().position(|x| *x == slot)?)?.to_string()), local.to_string()),
                None => (None, s.name),
            };
            Some(Target { uri, local, pos: s.pos, attr: s.attr })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((part, targets))
}

/// Where a value goes in a part's bytes.
#[derive(Debug, PartialEq, Eq)]
enum Span {
    /// An element's content (text only), or an attribute's value between its quotes.
    Replace(usize, usize, bool),
    /// An empty-element tag whose `/>` starts at the offset; the element's raw name.
    Empty(usize, String),
}

/// Whether a resolved element or attribute name is the step's.
fn matches(ns: &Option<Vec<u8>>, local: &[u8], t: &Target) -> bool {
    local == t.local.as_bytes() && ns.as_deref() == t.uri.as_deref().map(str::as_bytes)
}

/// The value span of the attribute whose raw name is `key` in the start tag `tag`.
fn attr_span(tag: &[u8], key: &[u8]) -> Option<(usize, usize)> {
    let mut i = tag.iter().position(|c| c.is_ascii_whitespace())?;
    loop {
        while tag.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
            i += 1;
        }
        let start = i;
        while tag.get(i).is_some_and(|c| !c.is_ascii_whitespace() && !matches!(c, b'=' | b'/' | b'>')) {
            i += 1;
        }
        let name = tag.get(start..i)?;
        if name.is_empty() {
            return None;
        }
        while tag.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
            i += 1;
        }
        if tag.get(i) != Some(&b'=') {
            return None;
        }
        i += 1;
        while tag.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
            i += 1;
        }
        let quote = *tag.get(i).filter(|q| matches!(q, b'"' | b'\''))?;
        let vs = i + 1;
        let ve = vs + tag.get(vs..)?.iter().position(|c| *c == quote)?;
        if name == key {
            return Some((vs, ve));
        }
        i = ve + 1;
    }
}

/// Where `targets` puts a value in `bytes` (UTF-8 XML): `None` when nothing is selected, the
/// part doesn't parse, or the element holds anything but text (child elements, comments).
fn locate(bytes: &[u8], targets: &[Target]) -> Option<Span> {
    std::str::from_utf8(bytes).ok()?;
    let attr = targets.last().filter(|t| t.attr);
    let elems = targets.get(..targets.len() - usize::from(attr.is_some()))?;
    let mut r = NsReader::from_reader(bytes);
    {
        let c = r.config_mut();
        c.trim_text_start = false;
        c.trim_text_end = false;
        c.expand_empty_elements = false;
        c.check_end_names = false;
    }
    // Open elements, how many of them (from the root) are the path's, and the matching siblings
    // seen at each level under the matched parent.
    let (mut depth, mut matched) = (0usize, 0usize);
    let mut counts = vec![0usize; elems.len()];
    let mut content: Option<usize> = None;
    loop {
        let before = usize::try_from(r.buffer_position()).ok()?;
        let (ns, ev) = {
            let (res, ev) = r.read_resolved_event().ok()?;
            let ns = match res {
                ResolveResult::Bound(n) => Some(n.as_ref().to_vec()),
                ResolveResult::Unbound => None,
                ResolveResult::Unknown(_) => Some(Vec::new()),
            };
            (ns, ev)
        };
        let after = usize::try_from(r.buffer_position()).ok()?;
        match ev {
            Event::Start(e) | Event::Empty(e) if content.is_none() => {
                let empty = after >= 2 && bytes.get(after - 2..after) == Some(b"/>");
                let mut hit = false;
                if depth == matched
                    && let Some(t) = elems.get(matched)
                    && matches(&ns, e.local_name().as_ref(), t)
                    && let Some(n) = counts.get_mut(matched)
                {
                    *n += 1;
                    hit = *n == t.pos;
                }
                if hit {
                    matched += 1;
                    if let Some(n) = counts.get_mut(matched) {
                        *n = 0;
                    }
                    if matched == elems.len() {
                        if let Some(a) = attr {
                            let key = e.attributes().with_checks(false).flatten().find_map(|x| {
                                let raw = x.key.as_ref();
                                if raw == b"xmlns" || raw.starts_with(b"xmlns:") {
                                    return None;
                                }
                                let (res, local) = r.resolver().resolve_attribute(x.key);
                                let ns = match res {
                                    ResolveResult::Bound(n) => Some(n.as_ref().to_vec()),
                                    ResolveResult::Unbound => None,
                                    ResolveResult::Unknown(_) => Some(Vec::new()),
                                };
                                matches(&ns, local.as_ref(), a).then(|| raw.to_vec())
                            })?;
                            let (vs, ve) = attr_span(bytes.get(before..after)?, &key)?;
                            return Some(Span::Replace(before + vs, before + ve, true));
                        }
                        if empty {
                            let name = String::from_utf8(e.name().as_ref().to_vec()).ok()?;
                            return Some(Span::Empty(after - 2, name));
                        }
                        content = Some(after);
                    }
                }
                if !empty {
                    depth += 1;
                } else if hit {
                    matched -= 1;
                }
            }
            Event::End(_) => {
                if let Some(cs) = content {
                    return Some(Span::Replace(cs, before, false));
                }
                if depth == 0 {
                    return None;
                }
                if matched == depth {
                    matched -= 1;
                }
                depth -= 1;
            }
            Event::Eof => return None,
            Event::Text(_) | Event::GeneralRef(_) | Event::CData(_) => {}
            _ if content.is_some() => return None,
            _ => {}
        }
    }
}

/// `v` as XML text (`attr`: as an attribute value), without the characters XML can't hold.
fn escape(v: &str, attr: bool) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\'' if attr => out.push_str("&apos;"),
            '\t' if attr => out.push_str("&#x9;"),
            '\n' if attr => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\t' | '\n' => out.push(c),
            c if (c as u32) < 0x20 || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// The part's bytes with `value` at `targets`; `None` when it can't go there.
fn with_value(bytes: &[u8], targets: &[Target], value: &str) -> Option<Vec<u8>> {
    let (start, end, insert) = match locate(bytes, targets)? {
        Span::Replace(s, e, attr) => (s, e, escape(value, attr)),
        Span::Empty(_, _) if value.is_empty() => return Some(bytes.to_vec()),
        Span::Empty(at, name) => (at, at + 2, format!(">{}</{name}>", escape(value, false))),
    };
    let mut out = Vec::with_capacity(bytes.len() + insert.len());
    out.extend_from_slice(bytes.get(..start)?);
    out.extend_from_slice(insert.as_bytes());
    out.extend_from_slice(bytes.get(end..)?);
    Some(out)
}

/// Write `value` at a binding's node: the selected element's text (an element holding child
/// elements or comments is refused rather than flattened) or attribute value, escaped; every
/// other byte of the part stays. Returns whether the value was written (`false`: unknown store,
/// path outside the subset or selecting nothing, value over 1 MiB, part not UTF-8 XML).
pub fn set_custom_xml_value(doc: &mut Document, b: &XmlBinding, value: &str) -> bool {
    if value.len() > MAX_VALUE {
        return false;
    }
    let Some((part, targets)) = resolve(doc, b) else { return false };
    let Some(bytes) = doc.passthrough.get(part.as_str()) else { return false };
    let Some(new) = with_value(bytes, &targets, value) else { return false };
    if new != **bytes {
        doc.passthrough.insert(part, Arc::new(new));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(xml: &str, xpath: &str, v: &str) -> Option<String> {
        let maps = mappings("xmlns:p='urn:t'");
        let slots: Vec<(&str, &'static str)> = maps.iter().map(|(p, _)| (*p, "xbind0")).collect();
        let targets: Vec<Target> = parse_path(xpath, &slots)?
            .into_iter()
            .map(|s| match s.name.split_once(':') {
                Some((_, l)) => Target { uri: Some("urn:t".into()), local: l.into(), pos: s.pos, attr: s.attr },
                None => Target { uri: None, local: s.name, pos: s.pos, attr: s.attr },
            })
            .collect();
        String::from_utf8(with_value(xml.as_bytes(), &targets, v)?).ok()
    }

    #[test]
    fn a_value_replaces_only_its_span_escaped() {
        let xml = "<?xml version=\"1.0\"?>\n<!-- c --><r xmlns=\"urn:t\" a='x'>\n <v>one</v>\n <v k=\"2\">two</v><e/><e2 k='1' /><m>t<i/>u</m></r>";
        assert_eq!(write(xml, "/p:r[1]/p:v[2]", "a & <b>").unwrap(), xml.replace(">two<", ">a &amp; &lt;b&gt;<"));
        assert_eq!(write(xml, "/p:r[1]/p:v[2]/@k", "q\"'&").unwrap(), xml.replace("k=\"2\"", "k=\"q&quot;&apos;&amp;\""));
        assert_eq!(write(xml, "/p:r[1]/@a", "y").unwrap(), xml.replace("a='x'", "a='y'"));
        assert_eq!(write(xml, "/p:r[1]/p:e[1]", "z").unwrap(), xml.replace("<e/>", "<e>z</e>"));
        assert_eq!(write(xml, "/p:r[1]/p:e2[1]", "z").unwrap(), xml.replace("<e2 k='1' />", "<e2 k='1' >z</e2>"));
        assert_eq!(write(xml, "/p:r[1]/p:e[1]", "").unwrap(), xml);
        assert_eq!(write(xml, "/p:r[1]/p:v[1]", "").unwrap(), xml.replace(">one<", "><"));
        // Mixed content is refused, not flattened; nothing selected writes nothing.
        for (path, why) in [("/p:r[1]/p:m[1]", "mixed"), ("/p:r[1]/p:v[3]", "absent"), ("/p:r[1]/p:v[1]/@k", "no attribute"), ("/r[1]", "namespace")]
        {
            assert_eq!(write(xml, path, "x"), None, "{why}");
        }
        // A written value reads back as written.
        let new = write(xml, "/p:r[1]/p:v[2]", "1 < 2 & \"3\"\nfour").unwrap();
        assert_eq!(value(&new, "xmlns:p='urn:t'", "/p:r[1]/p:v[2]").as_deref(), Some("1 < 2 & \"3\"\nfour"));
        let new = write(xml, "/p:r[1]/p:v[2]/@k", "a\tb\nc").unwrap();
        assert_eq!(value(&new, "xmlns:p='urn:t'", "/p:r[1]/p:v[2]/@k").as_deref(), Some("a\tb\nc"));
    }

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
