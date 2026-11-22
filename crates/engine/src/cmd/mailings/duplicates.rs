//! Edit Recipient List › Find duplicates…: records equal in every field, and ticking recipients
//! in and out of the merge by their place in the list as loaded.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::filter::{apply_filter, refresh_shown};
use crate::{CmdError, CmdResult, Session};

/// The most groups one reply lists (more are left out, with `"truncated": true`).
pub const MAX_DUPLICATE_GROUPS: usize = 10_000;

/// A record's fields trimmed and lowercased, or `None` when every field is blank (blank records
/// are never duplicates).
fn record_key(row: &[String]) -> Option<Vec<String>> {
    let key: Vec<String> = row.iter().map(|c| c.trim().to_lowercase()).collect();
    if key.iter().all(String::is_empty) { None } else { Some(key) }
}

/// The groups of duplicate records, as `MergeState::source` indices: each in list order, groups
/// ordered by their first record.
pub(super) fn duplicate_groups(source: &[Vec<String>]) -> Vec<Vec<usize>> {
    let mut first: HashMap<Vec<String>, usize> = HashMap::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, row) in source.iter().enumerate() {
        let Some(key) = record_key(row) else { continue };
        let g = *first.entry(key).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        if let Some(group) = groups.get_mut(g) {
            group.push(i);
        }
    }
    groups.retain(|g| g.len() > 1);
    groups
}

pub(super) fn find_duplicates(s: &mut Session, _v: &Value) -> CmdResult {
    let m = &s.merge;
    if m.headers.is_empty() && m.source.is_empty() {
        return Err(CmdError::Params("select recipients first".into()));
    }
    let mut groups = duplicate_groups(&m.source);
    let truncated = groups.len() > MAX_DUPLICATE_GROUPS;
    groups.truncate(MAX_DUPLICATE_GROUPS);
    let excluded: std::collections::HashSet<usize> = m.excluded.iter().copied().collect();
    let included: Vec<Vec<bool>> = groups.iter().map(|g| g.iter().map(|i| !excluded.contains(i)).collect()).collect();
    let numbers: Vec<Vec<usize>> = groups.iter().map(|g| g.iter().map(|i| i + 1).collect()).collect();
    let mut out = json!({"groups": numbers, "included": included, "fields": m.headers});
    if truncated {
        out["truncated"] = json!(true);
    }
    Ok(out)
}

/// `mailings.excludeRecipient {"source": n, "include"?: bool}`: takes record `n` of the list as
/// loaded (1 = the first) out of the merge, or brings it back.
pub(super) fn exclude_source(s: &mut Session, n: &Value, include: bool) -> CmdResult {
    let src = n
        .as_u64()
        .and_then(|r| usize::try_from(r).ok())
        .and_then(|r| r.checked_sub(1))
        .filter(|&r| r < s.merge.source.len())
        .ok_or_else(|| CmdError::Params(format!("`source` must be a record number from 1 to {}", s.merge.source.len())))?;
    let record = s.merge.record;
    s.merge.excluded.retain(|&i| i != src);
    if !include {
        s.merge.excluded.push(src);
    }
    apply_filter(s);
    s.merge.record = record.min(s.merge.rows.len().saturating_sub(1));
    refresh_shown(s);
    Ok(json!({"records": s.merge.rows.len(), "of": s.merge.source.len(), "record": s.merge.record + 1}))
}
