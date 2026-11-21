//! AUTOTEXT / GLOSSARY (ECMA-376 Part 1 §17.16.5.5; [MS-DOC] gives GLOSSARY the same field type)
//! and AUTOTEXTLIST (§17.16.5.6) on Update Field.
//!
//! AUTOTEXT shows the AutoText entry it names, found as F3 finds entries but by exact name only
//! (ignoring case). The result is plain text: a field result can't hold a paragraph mark, so the
//! entry's paragraphs are joined with line breaks. AUTOTEXTLIST shows its first argument; its
//! `\s` and `\t` switches only drive a shortcut menu.

use super::FieldCode;
use super::properties::text_result;
use crate::Session;

/// Word's result for an AUTOTEXT field whose entry is not there.
const NOT_DEFINED: &str = "Error! AutoText entry not defined.";

/// The new result of the AUTOTEXT (or GLOSSARY) field `instr` in `s`.
pub(super) fn autotext_result(s: &Session, instr: &str) -> String {
    let f = FieldCode::parse(instr);
    let Some(name) = f.args.first().map(|n| n.trim()).filter(|n| !n.is_empty()) else { return NOT_DEFINED.into() };
    let Some(frag) = crate::cmd::tools::find_auto_text(s, name) else { return NOT_DEFINED.into() };
    let paras: Vec<String> = frag.blocks.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect();
    text_result(instr, paras.join("\u{b}"))
}

/// The new result of the AUTOTEXTLIST field `instr`: its text, or nothing.
pub(super) fn autotext_list_result(instr: &str) -> String {
    FieldCode::parse(instr).args.into_iter().next().unwrap_or_default()
}
