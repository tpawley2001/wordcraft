//! Mailings › Rules: the Word fields a merge document uses to ask, decide and skip. The field
//! syntax is ECMA-376 Part 1 §17.16.5: ASK (§17.16.5.4), FILLIN (§17.16.5.20), IF, MERGEREC,
//! MERGESEQ (§17.16.5.36), NEXT, NEXTIF (§17.16.5.43), SET (§17.16.5.59) and SKIPIF
//! (§17.16.5.62).

use serde_json::Value;

use super::super::insert::bookmark_name_ok;
use super::super::references::{field_arg, quoted};
use crate::{CmdError, p};

/// The comparisons Word's Rules dialogs offer (Equal to, Not equal to, Less than, Greater than,
/// Less than or equal, Greater than or equal, Is blank, Is not blank), as `op` names them.
pub const RULE_OPS: [&str; 8] = ["=", "<>", "<", ">", "<=", ">=", "isBlank", "isNotBlank"];

/// The field code `mailings.rules` inserts for its parameters `v`.
pub(super) fn rule_code(v: &Value) -> Result<String, CmdError> {
    let rule = p::str(v, "rule").unwrap_or("NEXT").to_ascii_uppercase();
    Ok(match rule.as_str() {
        "IF" => format!("IF {} {} {}", condition(v)?, quoted(p::str(v, "then").unwrap_or("")), quoted(p::str(v, "else").unwrap_or(""))),
        "SKIPIF" | "NEXTIF" => format!("{rule} {}", condition(v)?),
        "FILLIN" => format!("FILLIN {}{}", quoted(p::str(v, "prompt").unwrap_or("")), prompt_switches(v)),
        "ASK" => format!("ASK {} {}{}", bookmark(v, "Ask")?, quoted(p::str(v, "prompt").unwrap_or("")), prompt_switches(v)),
        "SET" => format!("SET {} {}", bookmark(v, "Set Bookmark")?, quoted(p::str(v, "value").unwrap_or(""))),
        "MERGEREC" => "MERGEREC".into(),
        "MERGESEQ" => "MERGESEQ".into(),
        _ => "NEXT".into(),
    })
}

/// `{ MERGEFIELD field } op "value"`: Is blank and Is not blank compare with empty text.
fn condition(v: &Value) -> Result<String, CmdError> {
    let field = field_arg(p::str(v, "field").unwrap_or("Field"));
    let value = p::str(v, "value").unwrap_or("");
    let (op, value) = match p::str(v, "op").unwrap_or("=") {
        "isBlank" => ("=", ""),
        "isNotBlank" => ("<>", ""),
        op if RULE_OPS.contains(&op) => (op, value),
        op => return Err(CmdError::Params(format!("`op` must be one of {}, not {op:?}", RULE_OPS.join(", ")))),
    };
    Ok(format!("{{ MERGEFIELD {field} }} {op} {}", quoted(value)))
}

/// FILLIN's and ASK's ` \d "default"` (when there is one) and ` \o` (with `once`).
fn prompt_switches(v: &Value) -> String {
    let mut out = String::new();
    if let Some(d) = p::str(v, "default").filter(|d| !d.is_empty()) {
        out.push_str(&format!(" \\d {}", quoted(d)));
    }
    if p::bool(v, "once").unwrap_or(false) {
        out.push_str(" \\o");
    }
    out
}

/// The bookmark ASK or SET gives a value: Word's bookmark-name rule (a letter first, then
/// letters, digits and underscores, at most 40 characters).
fn bookmark<'a>(v: &'a Value, rule: &str) -> Result<&'a str, CmdError> {
    let name = p::str(v, "bookmark").unwrap_or("").trim();
    if name.is_empty() {
        return Err(CmdError::Params(format!("{rule}: type a bookmark name")));
    }
    if !(name.chars().next().is_some_and(char::is_alphabetic) && bookmark_name_ok(name)) {
        return Err(CmdError::Params(format!(
            "{rule}: {name:?} is not a valid bookmark name: start with a letter and use only letters, numbers and underscores, at most 40 characters"
        )));
    }
    Ok(name)
}
