//! Preserve a mail-merge main document (ECMA-376 Part 1 §17.14.20) with its relationships: the
//! external data and header sources (§17.14.9, §17.14.16, §17.14.30) and the internal recipient
//! data part (§17.14.28). Never opens a source or runs its query.
use std::collections::BTreeMap;

use wordcraft_doc::Document;

use super::PartRels;
use crate::DocxError;
use crate::package::{MAIL_MERGE_PART, MAIL_MERGE_RELS, MAX_EMBEDDED_RELS, MAX_EMBEDDED_XML, Rels, SETTINGS_ORIG};
use crate::xml::{self, El, Node, W};

/// The content type of a mail merge's recipient data part when the package names none.
const RECIPIENT_DATA_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.mailMergeRecipientData+xml";

/// A relationship type with this `suffix` in the Transitional or Strict vocabulary.
fn rel_kind_is(kind: &str, suffix: &str) -> bool {
    ["http://schemas.openxmlformats.org/officeDocument/2006/relationships/", "http://purl.oclc.org/ooxml/officeDocument/relationships/"]
        .iter()
        .any(|ns| kind.strip_prefix(ns) == Some(suffix))
}

/// Whether a settings relationship of this type points at an internal part a mail merge keeps
/// (its recipient data, §17.14.28).
pub(crate) fn internal_kind(kind: &str) -> bool {
    rel_kind_is(kind, "recipientData")
}

/// Keep the settings part's relationship map with the original settings. Both survive native
/// saves/recovery through the existing passthrough store; unrelated relationships are not emitted.
/// An internal recipient-data relationship also records its part's content type (`content_type`).
pub(crate) fn keep_rels(rels: &Rels, content_type: &dyn Fn(&str) -> Option<String>) -> Result<Vec<u8>, DocxError> {
    if rels.list.len() > MAX_EMBEDDED_RELS {
        return Err(DocxError::Limit("too many mail merge settings relationships".into()));
    }
    let mut w = W::new();
    w.open("Relationships", &[("xmlns", "http://schemas.openxmlformats.org/package/2006/relationships")]);
    // Budget escaped attributes before allocating the serialized relationship map.
    let too_large = || DocxError::Limit("mail merge settings relationships exceed 1 MiB".into());
    let mut remaining = MAX_EMBEDDED_XML.saturating_sub(w.s.len()).saturating_sub("</Relationships>".len());
    let types: Vec<Option<String>> =
        rels.list.iter().map(|r| if !r.external && internal_kind(&r.kind) { content_type(&r.target) } else { None }).collect();
    for (r, ct) in rels.list.iter().zip(&types) {
        remaining = remaining.checked_sub(br#"<Relationship Id="" Type="" Target=""/>"#.len()).ok_or_else(too_large)?;
        if r.external {
            remaining = remaining.checked_sub(br#" TargetMode="External""#.len()).ok_or_else(too_large)?;
        }
        if ct.is_some() {
            remaining = remaining.checked_sub(br#" ContentType="""#.len()).ok_or_else(too_large)?;
        }
        for value in [Some(&r.id), Some(&r.kind), Some(&r.target), ct.as_ref()].into_iter().flatten() {
            for byte in value.bytes() {
                let size = match byte {
                    b'&' => 5,
                    b'<' | b'>' | b'\t' => 4,
                    b'"' | b'\'' => 6,
                    b'\n' | b'\r' => 5,
                    _ => 1,
                };
                remaining = remaining.checked_sub(size).ok_or_else(too_large)?;
            }
        }
    }
    for (r, ct) in rels.list.iter().zip(&types) {
        let mut attrs = vec![("Id", r.id.as_str()), ("Type", r.kind.as_str()), ("Target", r.target.as_str())];
        if r.external {
            attrs.push(("TargetMode", "External"));
        }
        if let Some(ct) = ct {
            attrs.push(("ContentType", ct.as_str()));
        }
        w.empty("Relationship", &attrs);
    }
    w.close("Relationships");
    let bytes = w.into_bytes();
    if bytes.len() > MAX_EMBEDDED_XML {
        return Err(DocxError::Limit("mail merge settings relationships exceed 1 MiB".into()));
    }
    Ok(bytes)
}

/// Part names WordCraft writes itself that a kept part must not take.
const GENERATED: &[&str] = &[
    "word/document.xml",
    "word/styles.xml",
    "word/settings.xml",
    "word/numbering.xml",
    "word/fontTable.xml",
    "word/webSettings.xml",
    "word/footnotes.xml",
    "word/endnotes.xml",
    "word/comments.xml",
    "word/theme/theme1.xml",
];

/// `want`, or `word/recipientData<n>.xml` when that name is taken by a part already written
/// (`entries`), a part WordCraft generates, or a part kept here (`kept`).
fn free_name(want: &str, entries: &[(String, Vec<u8>)], kept: &[KeptPart]) -> String {
    let taken = |n: &str| {
        let generated = GENERATED.iter().any(|g| g.eq_ignore_ascii_case(n))
            || ["word/header", "word/footer", "word/media/", "word/embeddings/", "word/glossary/"]
                .iter()
                .any(|p| n.to_ascii_lowercase().starts_with(p));
        generated || entries.iter().any(|(e, _)| e.eq_ignore_ascii_case(n)) || kept.iter().any(|k| k.name.eq_ignore_ascii_case(n))
    };
    if !want.is_empty() && !want.ends_with('/') && !taken(want) {
        return want.to_string();
    }
    (1..)
        .map(|n| if n == 1 { "word/recipientData.xml".to_string() } else { format!("word/recipientData{n}.xml") })
        .find(|n| !taken(n))
        .unwrap_or_default()
}

/// An internal part a kept mail merge refers to: its name in the saved package, bytes and content type.
pub(super) struct KeptPart {
    pub name: String,
    pub bytes: Vec<u8>,
    pub content_type: String,
}

/// Why a relationship id in the mail merge yields no relationship to write.
enum Unresolved {
    /// Not in the original relationships, or its part wasn't kept: the merge is dropped.
    Missing,
    /// Present but unusable: the save is refused.
    Refused(DocxError),
}

/// The new id for original relationship `rel` of `element` (`source_type`: the relationship
/// type a source element needs): external sources and an internal recipient data part.
fn rebind(
    doc: &Document,
    element: &str,
    source_type: Option<&str>,
    rel: &El,
    out: &mut PartRels,
    entries: &[(String, Vec<u8>)],
    parts: &mut Vec<KeptPart>,
) -> Result<String, Unresolved> {
    let id = rel.attr("Id").unwrap_or("");
    let kind = rel.attr("Type").unwrap_or("");
    let target = rel.attr("Target").unwrap_or("");
    let external = rel.attr("TargetMode").is_some_and(|v| v.eq_ignore_ascii_case("External"));
    if !external && element == "w:recipientData" && internal_kind(kind) {
        let Some(bytes) = doc.passthrough.get(&format!("{MAIL_MERGE_PART}{target}")) else { return Err(Unresolved::Missing) };
        let name = free_name(target, entries, parts);
        let content_type = rel.attr("ContentType").map(str::trim).filter(|c| !c.is_empty()).unwrap_or(RECIPIENT_DATA_CT).to_string();
        let new = out.add(kind, &crate::package::relative("word/settings.xml", &name), false);
        parts.push(KeptPart { name, bytes: bytes.to_vec(), content_type });
        return Ok(new);
    }
    let source = ["mailMergeSource", "mailMergeHeaderSource"]
        .iter()
        .any(|suffix| source_type.is_none_or(|expected| expected == *suffix) && rel_kind_is(kind, suffix));
    if !external || !source || target.trim().is_empty() {
        return Err(Unresolved::Refused(DocxError::MailMerge(format!(
            "unsupported or empty source relationship {id}; only external mail merge sources and recipient data are preserved"
        ))));
    }
    Ok(out.add(kind, target, true))
}

/// The kept `w:mailMerge` (with its relationships rebound to new ids in `out`) and the internal
/// parts it refers to. A reference missing from the original relationships drops the merge, as
/// for any kept settings child whose relationship isn't there; ambiguous or unsupported
/// references refuse the save rather than silently turning a template into a letter.
pub(super) fn write(doc: &Document, out: &mut PartRels, entries: &[(String, Vec<u8>)]) -> Result<Option<(String, Vec<KeptPart>)>, DocxError> {
    let missing_settings = || {
        if doc.passthrough.contains_key(MAIL_MERGE_RELS) {
            Err(DocxError::MailMerge("retained mail merge settings are missing".into()))
        } else {
            Ok(None)
        }
    };
    let Some(orig) = doc.passthrough.get(SETTINGS_ORIG) else { return missing_settings() };
    let settings = xml::parse(orig)?;
    let Some(original) = settings.child("w:mailMerge") else { return missing_settings() };
    if settings.children("w:mailMerge").count() != 1 {
        return Err(DocxError::MailMerge("multiple mailMerge elements".into()));
    }
    let rels = doc.passthrough.get(MAIL_MERGE_RELS).map(|bytes| xml::parse(bytes)).transpose()?;
    let mut merge = original.clone();
    let mut ids = BTreeMap::<String, String>::new();
    let mut rels_out = out.clone();
    let mut parts = Vec::new();
    let mut pending = vec![&mut merge];
    while let Some(e) = pending.pop() {
        if e.name.starts_with("?:") || e.attrs.iter().any(|(k, _)| k.starts_with("?:")) {
            return Err(DocxError::MailMerge("unrecognised namespace in mailMerge".into()));
        }
        let source_type = match e.name.as_str() {
            "w:dataSource" | "w:src" => Some("mailMergeSource"),
            "w:headerSource" => Some("mailMergeHeaderSource"),
            _ => None,
        };
        if source_type.is_some()
            && (e.attrs.iter().filter(|(name, _)| name == "r:id").count() != 1 || e.attr("r:id").is_none_or(|id| id.trim().is_empty()))
        {
            return Err(DocxError::MailMerge("expected one nonempty source relationship ID".into()));
        }
        let element = e.name.clone();
        for (name, id) in &mut e.attrs {
            if name != "r:id" {
                continue;
            }
            let Some(rels) = &rels else { return Err(DocxError::MailMerge(format!("missing source relationship {id}"))) };
            let mut matches = rels.els().filter(|r| r.attr("Id") == Some(id.as_str()));
            let Some(rel) = matches.next() else {
                log::warn!("docx: dropping the mail merge: relationship {id} is not in the settings relationships");
                return Ok(None);
            };
            if matches.next().is_some() {
                return Err(DocxError::MailMerge(format!("ambiguous source relationship {id}")));
            }
            let new = match ids.get(id) {
                // A reused id still needs the type its element asks for.
                Some(new) => rebind(doc, &element, source_type, rel, &mut PartRels::default(), entries, &mut Vec::new()).map(|_| new.clone()),
                None => rebind(doc, &element, source_type, rel, &mut rels_out, entries, &mut parts),
            };
            let new = match new {
                Ok(new) => new,
                Err(Unresolved::Missing) => {
                    log::warn!("docx: dropping the mail merge: the part of relationship {id} wasn't kept");
                    return Ok(None);
                }
                Err(Unresolved::Refused(e)) => return Err(e),
            };
            ids.insert(id.clone(), new.clone());
            *id = new;
        }
        pending.extend(e.kids.iter_mut().filter_map(|n| match n {
            Node::El(e) => Some(e),
            Node::Text(_) => None,
        }));
    }
    *out = rels_out;
    // Original producers may use other prefixes; the subtree is written with the canonical `w:`
    // and `r:` ones, which `settings_merge` requires the settings root to declare.
    merge.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
    Ok(Some((merge.to_xml(), parts)))
}

/// Match source relationship types to the settings vocabulary actually emitted after merging.
pub(super) fn source_relationships(settings: &[u8], rels: PartRels) -> Result<PartRels, DocxError> {
    const TRANSITIONAL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";
    let mut reader = quick_xml::NsReader::from_reader(settings);
    let namespace = loop {
        let (namespace, event) = reader.read_resolved_event().map_err(|e| DocxError::Xml(e.to_string()))?;
        match event {
            quick_xml::events::Event::Start(_) => {
                break match namespace {
                    quick_xml::name::ResolveResult::Bound(ns) if ns.as_ref() == b"http://purl.oclc.org/ooxml/wordprocessingml/main" => STRICT,
                    quick_xml::name::ResolveResult::Bound(ns) if ns.as_ref() == b"http://schemas.openxmlformats.org/wordprocessingml/2006/main" => {
                        TRANSITIONAL
                    }
                    _ => return Err(DocxError::MailMerge("unsupported settings namespace".into())),
                };
            }
            quick_xml::events::Event::Eof => return Err(DocxError::MailMerge("missing settings root".into())),
            _ => {}
        }
    };
    let mut out = PartRels::default();
    for (id, kind, target, external) in rels.list {
        let kind = match kind.rsplit_once('/') {
            Some((prefix, suffix)) if [TRANSITIONAL, STRICT].contains(&prefix) && matches!(suffix, "mailMergeSource" | "mailMergeHeaderSource") => {
                format!("{namespace}/{suffix}")
            }
            _ => kind,
        };
        out.add_with_id(&id, &kind, &target, external);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::Rel;

    #[test]
    fn relationship_byte_budget_accounts_for_escaped_attributes() {
        let mut rels = Rels::default();
        rels.list.push(Rel { id: "source&".into(), kind: "mailMergeSource".into(), target: "é<&>\"'\t\n\r".into(), external: true });
        let size = keep_rels(&rels, &|_| None).unwrap().len();
        rels.list[0].target.push_str(&"x".repeat(MAX_EMBEDDED_XML - size));
        assert_eq!(keep_rels(&rels, &|_| None).unwrap().len(), MAX_EMBEDDED_XML, "the exact encoded byte budget remains usable");
        rels.list[0].target.push('x');
        assert!(matches!(keep_rels(&rels, &|_| None), Err(DocxError::Limit(_))), "one encoded byte over the budget is refused");
    }
}
