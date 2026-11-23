//! Mailings tab: mail merge (recipients from CSV/JSON or an Excel/OpenDocument spreadsheet,
//! filtered and sorted; merge fields, preview, finish), envelopes and labels.

use serde_json::{Value, json};
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::props::{Align, CharProps};
use wordcraft_doc::section::{SectionProps, SectionStart};
use wordcraft_doc::{Block, Blocks, Document, Paragraph, Part, PartKind, Pos, StoryRef, Table, para_block};

use super::references::{field_arg, field_words, quoted};
use super::{delete_selection, sel_result};
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

mod blocks;
mod duplicates;
mod filter;
mod labels;
mod merge;
mod recipients;
mod rules;
mod update_labels;

pub use blocks::{
    ADDRESS_NAME_DEFAULT, ADDRESS_NAME_FORMATS, AddressBlockChoice, COUNTRY_CHOICES, GREETING_INVALID, GREETING_NAME_DEFAULT, GREETING_NAMES,
    GREETING_PUNCTUATION, GREETING_SALUTATIONS, GreetingLineChoice,
};
pub use duplicates::MAX_DUPLICATE_GROUPS;
use duplicates::{exclude_source, find_duplicates};
#[cfg(test)]
use filter::compare_cells;
pub use filter::{FilterOp, FilterRule, SortKey, select_records};
use filter::{apply_filter, filter_result, parse_rules, parse_sort, refresh_shown, rules_json, sort_json};
pub use labels::{ENVELOPE_SIZES, LABEL_PRODUCTS, LabelProduct};
use labels::{envelopes, labels};
use merge::{address_map, finish, go_to, merge_fields, step};
pub use merge::{merge_range, refresh};
#[cfg(test)]
use merge::{mergefield_name, placeholder};
use recipients::recipients;
pub use recipients::{CsvLimits, MAX_CELLS, MAX_FIELDS, MAX_TEXT_BYTES, RECIPIENT_EXTENSIONS, RECIPIENT_LIMITS, is_spreadsheet_name, parse_csv};
pub use rules::RULE_OPS;

/// The mail-merge data source and preview state (lives in the session, not the document).
#[derive(Clone, Debug, Default)]
pub struct MergeState {
    pub kind: String,
    pub headers: Vec<String>,
    /// The records the merge uses: [`MergeState::source`] filtered and sorted.
    pub rows: Vec<Vec<String>>,
    /// Every record of the list, in file order (Edit Recipient List edits these).
    pub source: Vec<Vec<String>>,
    /// Filter Recipients: which records merge (none: all).
    pub filter: Vec<FilterRule>,
    /// Sort Recipients: the order they merge in (none: the list's order).
    pub sort: Vec<SortKey>,
    /// The [`MergeState::source`] index of each of [`MergeState::rows`].
    pub order: Vec<usize>,
    /// Records taken out of the merge one by one (the wizard's Exclude this recipient), as
    /// [`MergeState::source`] indices; loading a list clears them.
    pub excluded: Vec<usize>,
    pub preview: bool,
    pub record: usize,
    pub highlight: bool,
}

fn has_recipients(s: &Session) -> Option<&'static str> {
    if s.merge.rows.is_empty() { Some("select recipients first") } else { None }
}

/// Edit Recipient List needs a list to edit (fields, even with no entries yet).
fn has_list(s: &Session) -> Option<&'static str> {
    if s.merge.headers.is_empty() && s.merge.rows.is_empty() { Some("select recipients first") } else { None }
}

/// The kinds of document Start Mail Merge makes. `normal` is an ordinary document again; only
/// `directory` changes how Finish & Merge joins the records (no page break between them).
pub const MERGE_KINDS: [&str; 6] = ["letters", "emails", "envelopes", "labels", "directory", "normal"];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("mailings.start", "Start Mail Merge", "Mailings › Start Mail Merge", |s, v| {
            let kind = p::str(v, "kind").unwrap_or("letters").trim().to_ascii_lowercase();
            if !MERGE_KINDS.contains(&kind.as_str()) {
                return Err(CmdError::Params(format!("`kind` must be one of {}", MERGE_KINDS.join(", "))));
            }
            s.merge.kind = kind;
            Ok(json!({"kind": s.merge.kind}))
        })
        .params(r#"{"kind": "letters|emails|envelopes|labels|directory|normal"}"#)
        .pure(),
        CommandSpec::new("mailings.recipients", "Select Recipients", "Mailings › Start Mail Merge", recipients)
            .params(r#"{"csv"?: string, "path"?: string (.csv/.tsv/.txt, or a .xlsx/.xlsm/.xls/.ods workbook), "data"?: base64 (a file's bytes, as for path), "encoding"?: string (a text list's encoding, e.g. "gbk", "big5", "shift_jis", "utf-16le"; default: detected), "sheet"?: name | number (1 = first; a workbook with several sheets and no sheet answers {"sheets": [...], "chooseSheet": true} and loads nothing), "headers"?: bool (default true: the first non-blank row names the fields; false: fields are Column 1…N), "rows"?: [{field: value}] | [[value]], "fields"?: [string] (column order; required with array rows)}"#)
            .pure(),
        CommandSpec::new("mailings.editRecipients", "Edit Recipient List", "Mailings › Start Mail Merge", |s, v| {
            if v.get("rows").and_then(Value::as_array).is_some() {
                // Edited records keep the list's filter and sort (rules on removed fields drop).
                // Copies, so a list that fails to load leaves the filter and sort as they were.
                let (filter, sort) = (s.merge.filter.clone(), s.merge.sort.clone());
                let r = recipients(s, &json!({"rows": v.get("rows"), "fields": v.get("fields")}))?;
                s.merge.filter = filter;
                s.merge.sort = sort;
                apply_filter(s);
                return Ok(json!({"fields": r.get("fields"), "records": s.merge.rows.len(), "of": s.merge.source.len()}));
            }
            Ok(json!({
                "headers": s.merge.headers,
                "rows": s.merge.source,
                "records": s.merge.rows.len(),
                "rules": rules_json(&s.merge),
                "sort": sort_json(&s.merge),
            }))
        })
        .params(r#"{"rows"?: [{field: value}] | [[value]], "fields"?: [string]} (no params: the list as {headers, rows (every record), records (how many merge), rules, sort})"#)
        .key(super::non_mac("Alt+Shift+E"))
        .when(has_list)
        .pure(),
        CommandSpec::new("mailings.filterRecipients", "Filter Recipients", "Mailings › Start Mail Merge › Edit Recipient List", |s, v| {
            let filter = parse_rules(&s.merge.headers, v.get("rules"))?;
            let sort = match v.get("sort") {
                Some(x) => parse_sort(&s.merge.headers, Some(x))?,
                None if v.get("rules").is_none() => Vec::new(),
                None => s.merge.sort.clone(),
            };
            s.merge.filter = filter;
            s.merge.sort = sort;
            apply_filter(s);
            filter_result(s)
        })
        .params(r#"{"rules"?: [{"field": string, "op": "equal|notEqual|less|greater|lessOrEqual|greaterOrEqual|blank|notBlank|contains|notContains", "value"?: string, "join"?: "and|or" (with the rule before; And binds tighter)}], "sort"?: [{"field": string, "descending"?: bool}]} (replaces the filter; `sort` too when given; `sort` also accepts a field name, one key object or null; array entries may also be field names; {} clears both). Preview, Finish & Merge and labels use only the matching records, in sort order"#)
        .when(has_list)
        .pure(),
        CommandSpec::new("mailings.sortRecipients", "Sort Recipients", "Mailings › Start Mail Merge › Edit Recipient List", |s, v| {
            s.merge.sort = parse_sort(&s.merge.headers, v.get("sort").or_else(|| v.get("field").map(|_| v)))?;
            apply_filter(s);
            filter_result(s)
        })
        .params(r#"{"sort"?: [{"field": string, "descending"?: bool}]} | {"field": string, "descending"?: bool} (`sort` also accepts a field name, one key object or null; array entries may also be field names; no params: the list's own order)"#)
        .when(has_list)
        .pure(),
        CommandSpec::new("mailings.findDuplicates", "Find Duplicates", "Mailings › Start Mail Merge › Edit Recipient List", find_duplicates)
            .params(r#"{} (records equal in every field, ignoring case and surrounding spaces; blank records never count: {"groups": [[n, ...]] (source record numbers, 1 = the first record of the list as loaded, whatever the filter, sort or exclusions), "included": [[bool, ...]] (false: left out of the merge), "fields": [string], "truncated"?: true (more than 10000 groups)})"#)
            .when(has_list)
            .pure(),
        CommandSpec::new("mailings.excludeRecipient", "Exclude Recipient", "Mailings › Start Mail Merge › Edit Recipient List", |s, v| {
            if let Some(src) = v.get("source").filter(|x| !x.is_null()) {
                return exclude_source(s, src, v.get("include").and_then(Value::as_bool).unwrap_or(false));
            }
            if s.merge.rows.is_empty() {
                return Err(CmdError::Params("select recipients first".into()));
            }
            let n = match v.get("record") {
                None | Some(Value::Null) => s.merge.record,
                Some(r) => r
                    .as_u64()
                    .and_then(|r| usize::try_from(r).ok())
                    .and_then(|r| r.checked_sub(1))
                    .ok_or_else(|| CmdError::Params("`record` must be a record number (1 = the first)".into()))?,
            };
            let src = *s.merge.order.get(n).ok_or_else(|| CmdError::Params(format!("no record {} in the merge", n.saturating_add(1))))?;
            if !s.merge.excluded.contains(&src) {
                s.merge.excluded.push(src);
            }
            apply_filter(s);
            // The record after it takes its place, or the one before when it was the last.
            s.merge.record = n.min(s.merge.rows.len().saturating_sub(1));
            refresh_shown(s);
            Ok(json!({"records": s.merge.rows.len(), "of": s.merge.source.len(), "record": s.merge.record + 1}))
        })
        .params(r#"{"record"?: n (1 = the first; default: the previewed record)} | {"source": n (1 = the first record of the list as loaded, whatever the filter or sort), "include"?: bool (true: brings it back into the merge)} (takes that record out of the merge; loading or editing the list brings it back)"#)
        .when(has_list)
        .pure(),
        CommandSpec::new("mailings.insertField", "Insert Merge Field", "Mailings › Write & Insert Fields", |s, v| {
            let f = p::req_str(v, "field")?.to_string();
            insert_field(s, &format!("MERGEFIELD {}", field_arg(&f)), &format!("«{f}»"))
        })
        .params(r#"{"field": string}"#)
        .key(super::non_mac("Alt+Shift+F")),
        CommandSpec::new("mailings.addressBlock", "Address Block", "Mailings › Write & Insert Fields", |s, v| {
            let country = match v.get("country") {
                Some(c) => Some(c.as_u64().filter(|c| *c <= 2).ok_or_else(|| CmdError::Params("`country` must be 0, 1 or 2".into()))?),
                None => None,
            };
            let destination = v.get("destination").and_then(Value::as_bool).unwrap_or(false);
            let instr = address_block_code(p::str(v, "format"), country, p::str(v, "exclude"), destination);
            insert_field(s, &instr, "«AddressBlock»")
        })
        .params(r#"{"format"?: string, "country"?: 0|1|2, "exclude"?: string, "destination"?: bool (\d: format the address by the destination country/region)}"#),
        CommandSpec::new("mailings.greetingLine", "Greeting Line", "Mailings › Write & Insert Fields", |s, v| {
            let instr = greeting_line_code(p::str(v, "format"), p::str(v, "alt"));
            insert_field(s, &instr, "«GreetingLine»")
        })
        .params(r#"{"format"?: string, "alt"?: string}"#),
        CommandSpec::new("mailings.previewField", "Preview Address Block or Greeting Line", "Mailings › Write & Insert Fields", |s, v| {
            let code = p::req_str(v, "code")?;
            let record = match v.get("record") {
                Some(r) => Some(r.as_u64().filter(|r| *r >= 1).ok_or_else(|| CmdError::Params("`record` must be a record number (1 = the first)".into()))?),
                None => None,
            };
            let text = merge::preview_field(s, code, record)?;
            Ok(json!({"text": text}))
        })
        .params(r#"{"code": string (an ADDRESSBLOCK or GREETINGLINE field code), "record"?: n (1 = the first; default: the previewed record)} (the text the field shows for that recipient; "" without a recipient list)"#)
        .pure(),
        CommandSpec::new("mailings.rules", "Rules", "Mailings › Write & Insert Fields", |s, v| {
            let instr = rules::rule_code(v)?;
            insert_field(s, &instr, "")
        })
        .params(r#"{"rule": "ASK|FILLIN|IF|MERGEREC|MERGESEQ|NEXT|NEXTIF|SET|SKIPIF", "field"? (IF, NEXTIF, SKIPIF: the merge field compared), "op"?: "=|<>|<|>|<=|>=|isBlank|isNotBlank" (default =; the blank tests ignore `value`), "value"? (the text compared to; SET: the bookmark's value), "then"?, "else"? (IF), "bookmark"? (ASK, SET: required, a valid bookmark name), "prompt"?, "default"?, "once"?: bool (ASK, FILLIN: the prompt, the \d default and \o)}"#),
        CommandSpec::new("mailings.matchFields", "Match Fields", "Mailings › Write & Insert Fields", |s, _| {
            Ok(json!({"fields": s.merge.headers, "address": address_map(&s.merge.headers)}))
        })
        .pure(),
        CommandSpec::new("mailings.updateLabels", "Update Labels", "Mailings › Write & Insert Fields", update_labels::update_labels)
            .when(update_labels::labels_merge),
        CommandSpec::new("mailings.highlightFields", "Highlight Merge Fields", "Mailings › Write & Insert Fields", |s, v| {
            s.merge.highlight = p::toggle(v, s.merge.highlight)?;
            Ok(json!({"value": s.merge.highlight}))
        })
        .pure(),
        CommandSpec::new("mailings.preview", "Preview Results", "Mailings › Preview Results", |s, v| {
            s.merge.preview = p::toggle(v, s.merge.preview)?;
            refresh(s);
            Ok(json!({"preview": s.merge.preview, "record": s.merge.record + 1}))
        })
        .key(super::non_mac("Alt+Shift+K"))
        .when(has_recipients),
        CommandSpec::new("mailings.next", "Next Record", "Mailings › Preview Results", |s, _| step(s, 1)).when(has_recipients),
        CommandSpec::new("mailings.previous", "Previous Record", "Mailings › Preview Results", |s, _| step(s, -1)).when(has_recipients),
        CommandSpec::new("mailings.first", "First Record", "Mailings › Preview Results", |s, _| go_to(s, 0)).when(has_recipients),
        CommandSpec::new("mailings.last", "Last Record", "Mailings › Preview Results", |s, _| go_to(s, i64::MAX)).when(has_recipients),
        CommandSpec::new("mailings.goToRecord", "Go to Record", "Mailings › Preview Results", |s, v| {
            let n = v.get("record").and_then(|r| r.as_i64().or_else(|| r.as_str().and_then(|t| t.trim().parse().ok())));
            let n = n.ok_or_else(|| CmdError::Params("`record` must be a record number (1 = the first)".into()))?;
            go_to(s, n.saturating_sub(1))
        })
        .params(r#"{"record": n (1 = the first; past either end goes to the first or last record)}"#)
        .when(has_recipients),
        CommandSpec::new("mailings.findRecipient", "Find Recipient", "Mailings › Preview Results", |s, v| {
            let q = p::req_str(v, "text")?.to_lowercase();
            let idx = s
                .merge
                .rows
                .iter()
                .position(|r| r.iter().any(|c| c.to_lowercase().contains(&q)))
                .ok_or_else(|| CmdError::Failed("no matching recipient".into()))?;
            s.merge.record = idx;
            s.merge.preview = true;
            refresh(s);
            Ok(json!({"record": idx + 1}))
        })
        .params(r#"{"text": string}"#)
        .when(has_recipients),
        CommandSpec::new("mailings.checkErrors", "Check for Errors", "Mailings › Finish", |s, _| {
            let mut missing = Vec::new();
            for f in merge_fields(&s.doc) {
                if !s.merge.headers.iter().any(|h| h.eq_ignore_ascii_case(&f)) {
                    missing.push(f);
                }
            }
            Ok(json!({"ok": missing.is_empty(), "unknownFields": missing, "records": s.merge.rows.len()}))
        })
        .pure(),
        CommandSpec::new("mailings.finish", "Finish & Merge", "Mailings › Finish", finish)
            .params(r#"{"path"?: string (save the merged document), "records"?: "all|current" (current: the previewed record; default all, or from/to), "from"?: n, "to"?: n (record numbers, 1 = the first)}"#)
            .key(super::non_mac("Alt+Shift+N"))
            .when(has_recipients),
        CommandSpec::new("mailings.printDocuments", "Print Documents", "Mailings › Finish › Finish & Merge", |s, v| {
            let mut v = v.clone();
            if let Some(o) = v.as_object_mut() {
                o.remove("path");
            }
            let r = finish(s, &v)?;
            s.push_ui_request(json!({"open": "print"}));
            Ok(r)
        })
        .params(r#"{"records"?: "all|current", "from"?: n, "to"?: n} (merges into a new document, as Finish & Merge does, and opens Print for it)"#)
        .key(super::non_mac("Alt+Shift+M"))
        .when(has_recipients),
        CommandSpec::new("mailings.envelopes", "Envelopes", "Mailings › Create", envelopes).params(
            r#"{"delivery": string, "return"?: string, "omitReturn"?: bool, "deliveryLeft"?: pt, "deliveryTop"?: pt, "returnLeft"?: pt, "returnTop"?: pt, "deliveryFont"?: {"name"?: string, "size"?: pt}, "returnFont"?: {"name"?: string, "size"?: pt}, "size"?: "Envelope #10|#9|Monarch|DL|C4|C5|C6|B5", "width"?: pt, "height"?: pt, "add"?: bool (add to this document instead of a new one)}"#,
        ),
        CommandSpec::new("mailings.labels", "Labels", "Mailings › Create", labels).params(
            r#"{"text"?: string, "product"?: "letter-3x10|letter-2x10|letter-2x7|letter-2x5|letter-4x20|a4-3x7|a4-2x7|a4-3x8|a4-2x4", "custom"?: {"name"?: string, "top": pt, "side": pt, "width": pt, "height": pt, "hPitch"?: pt (default width), "vPitch"?: pt (default height), "cols": integer (1..10), "rows": integer (1..40), "pageWidth"?: pt (default 612), "pageHeight"?: pt (default 792)} (overrides product and top-level rows/cols; labels must fit the page; pitches must be at least label size), "rows"?: n, "cols"?: n, "fromRecipients"?: bool (one label per selected recipient, continuing across sheets), "single"?: {"row": n, "col": n}}"#,
        ),
    ]
}

/// The greeting Word inserts when none is chosen: salutation, courtesy title and last name.
pub const DEFAULT_GREETING_FORMAT: &str = "<<_BEFORE_ Dear >><<_TITLE0_ >><<_LAST0_>><<_AFTER_ ,>>";
/// The greeting for a recipient whose name can't be used, when none is chosen.
pub const DEFAULT_GREETING_ALT: &str = "Dear Sir or Madam,";

/// The ADDRESSBLOCK field code for a name and address `format` (`\f`), country/region rule
/// (`\c` 0 never, 1 always, 2 unless it is `exclude`, `\e`) and `destination` (`\d`: format the
/// address the way the destination country/region does). Insert Address Block's preview and its
/// OK build the same code here.
pub(crate) fn address_block_code(format: Option<&str>, country: Option<u64>, exclude: Option<&str>, destination: bool) -> String {
    let mut instr = "ADDRESSBLOCK".to_string();
    if let Some(format) = format {
        instr.push_str(&format!(" \\f {}", quoted(format)));
    }
    if let Some(country) = country {
        instr.push_str(&format!(" \\c {country}"));
    }
    if let Some(exclude) = exclude {
        instr.push_str(&format!(" \\e {}", quoted(exclude)));
    }
    if destination {
        instr.push_str(" \\d");
    }
    instr
}

/// The GREETINGLINE field code for a greeting `format` and the greeting `alt` for recipients whose
/// name can't be used (Word's defaults when either is missing).
pub(crate) fn greeting_line_code(format: Option<&str>, alt: Option<&str>) -> String {
    let format = format.unwrap_or(DEFAULT_GREETING_FORMAT);
    let alt = alt.unwrap_or(DEFAULT_GREETING_ALT);
    format!("GREETINGLINE \\f {} \\l 1033 \\e {}", quoted(format), quoted(alt))
}

/// The simple field the Write & Insert Fields commands insert: `instr`, showing `placeholder`.
fn field_object(instr: &str, placeholder: &str) -> InlineObject {
    InlineObject::Field {
        instr: instr.to_string(),
        result: placeholder.to_string(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    }
}

fn insert_field(s: &mut Session, instr: &str, placeholder: &str) -> CmdResult {
    let props = s.typing_props();
    let at = delete_selection(s)?;
    let end = s.doc.insert_object(&at, field_object(instr, placeholder), &props)?;
    s.sel = Selection::caret(end);
    refresh(s);
    sel_result(s)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_dialog_codes;
#[cfg(test)]
mod tests_field_pictures;
#[cfg(test)]
mod tests_rules_more;
#[cfg(test)]
mod tests_update_labels;
