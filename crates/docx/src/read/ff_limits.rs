//! Word's limits on a legacy form field's definition (`w:ffData`, ECMA-376 §17.16.17).
//!
//! Word opens a file whose form field holds longer values without complaint, keeps only the
//! first characters of each and saves the cut values (Word-measured). Lengths count characters
//! of the decoded value, never bytes or XML escapes.

use crate::xml::{El, Node};

/// Characters Word keeps of a form field's name (`w:name`, §17.16.27).
const NAME: usize = 20;
/// Characters Word keeps of a status-bar text (`w:statusText`, §17.16.31).
const STATUS_TEXT: usize = 138;
/// Characters Word keeps of a help text (`w:helpText`, §17.16.21).
const HELP_TEXT: usize = 255;
/// Characters Word keeps of each drop-down entry (`w:listEntry`, §17.16.22).
const LIST_ENTRY: usize = 255;
/// Characters Word keeps of a text field's format (`w:format`, §17.16.19).
const FORMAT: usize = 64;
/// The largest maximum length Word keeps for a text field (`w:maxLength`, §17.16.25).
const MAX_LENGTH: i64 = 32767;

/// A copy of `ff` with each value cut to Word's limit; everything else is kept as it is.
pub(crate) fn word_ff_limits(ff: &El) -> El {
    let mut out = ff.clone();
    for kid in &mut out.kids {
        let Node::El(e) = kid else { continue };
        match e.name.as_str() {
            "w:name" => cut_val(e, NAME),
            "w:statusText" => cut_val(e, STATUS_TEXT),
            "w:helpText" => cut_val(e, HELP_TEXT),
            "w:ddList" => {
                for entry in &mut e.kids {
                    if let Node::El(le) = entry
                        && le.name == "w:listEntry"
                    {
                        cut_val(le, LIST_ENTRY);
                    }
                }
            }
            "w:textInput" => {
                for part in &mut e.kids {
                    let Node::El(p) = part else { continue };
                    match p.name.as_str() {
                        "w:format" => cut_val(p, FORMAT),
                        "w:maxLength" => clamp_max_length(p),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The `w:val` attribute (or its unprefixed form) of `e`.
fn val_mut(e: &mut El) -> Option<&mut String> {
    let at = e.attrs.iter().position(|(k, _)| k == "w:val").or_else(|| e.attrs.iter().position(|(k, _)| k == "val"))?;
    e.attrs.get_mut(at).map(|(_, v)| v)
}

/// Keeps the first `max` characters of `e`'s value.
fn cut_val(e: &mut El, max: usize) {
    if let Some(v) = val_mut(e)
        && let Some((at, _)) = v.char_indices().nth(max)
    {
        v.truncate(at);
    }
}

/// 0 becomes 1 and anything above [`MAX_LENGTH`] becomes it; a value that does not parse, or a
/// negative one, is left alone.
fn clamp_max_length(e: &mut El) {
    if let Some(v) = val_mut(e) {
        match v.trim().parse::<i64>() {
            Ok(0) => *v = "1".to_string(),
            Ok(n) if n > MAX_LENGTH => *v = MAX_LENGTH.to_string(),
            Err(_) if is_huge(v.trim()) => *v = MAX_LENGTH.to_string(),
            _ => {}
        }
    }
}

/// A run of digits too long for `i64`, which is far above [`MAX_LENGTH`].
fn is_huge(s: &str) -> bool {
    let digits = s.strip_prefix('+').unwrap_or(s);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}
