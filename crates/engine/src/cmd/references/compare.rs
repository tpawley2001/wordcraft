//! COMPARE fields (ECMA-376 Part 1 §17.16.5.11): 1 when the comparison holds, else 0.
use std::cmp::Ordering;

use wordcraft_doc::para::{CodeParas, NestedCode};

use super::properties::text_result;

/// The result Update Field gives a COMPARE field; `None` keeps the stored result.
pub(super) fn result(instr: &str, code: Option<&CodeParas>) -> Option<String> {
    // Bound token copies and wildcard compilation for imported instructions.
    if instr.len() > 65_536 || instr.contains(['{', '}']) {
        return None;
    }
    // As IF: an empty nested operand or operator, or a page-number field in the comparison,
    // keeps the stored result.
    if let Some(code) = code.filter(|c| c.code == wordcraft_doc::para::code_hash(instr)) {
        for (k, nested) in code.nested.iter().enumerate() {
            let prefix = instr.get(..nested.at)?;
            let index = super::field_words(&format!("{prefix}x")).len().saturating_sub(1);
            let empty = code.nested_len.get(k).is_some_and(|len| *len == 0);
            let page = matches!(wordcraft_layout::fields::field_name(&nested.instr).as_str(), "PAGE" | "NUMPAGES" | "SECTIONPAGES");
            if (1..=3).contains(&index) && (empty || page) {
                return None;
            }
        }
    }
    let words = super::field_words(instr);
    let args: Vec<_> = words.iter().skip(1).take_while(|(w, q)| *q || !w.starts_with('\\')).collect();
    let is_op = |w: &str| matches!(w, "=" | "<>" | "<" | ">" | "<=" | ">=");
    let holds = match args.as_slice() {
        [] => return Some("Error! Missing test condition.".into()),
        // One operand alone holds, and so does an operator followed by one word.
        [_] => true,
        [(first, false), _] if is_op(first) => true,
        [_, (op, _), ..] if !is_op(op) => return Some("Error! Unknown op code for conditional.".into()),
        [_, _] => return Some("Error! Missing second part of test condition.".into()),
        [(left, lq), (op, _), (right, _), ..] => compare(left, *lq, op, right),
    };
    // The 1 or 0 takes the field's number format (`\* roman`) and case switches, as a number field does.
    let n = u32::from(holds);
    Some(match wordcraft_layout::fields::format_switch(instr) {
        Some(fmt) if crate::cmd::table_formula::number_format_covers(fmt, f64::from(n)) => wordcraft_layout::fields::field_number(instr, fmt, n),
        _ => text_result(instr, n.to_string()),
    })
}

/// [`result`] with the nested fields in the comparison showing the text `fresh` gives for them,
/// as Update Field does (see [`super::conditional::result_with`]).
pub(super) fn result_with(instr: &str, code: Option<&CodeParas>, fresh: &mut dyn FnMut(&NestedCode) -> Option<String>) -> Option<String> {
    match code.and_then(|code| super::conditional::fresh_condition(instr, code, false, fresh)) {
        Some((instr, code)) => result(&instr, Some(&code)),
        None => result(instr, code),
    }
}

/// Whether `left op right` holds: as numbers when an unquoted left operand and the right operand
/// both read as numbers, else as text.
fn compare(left: &str, left_quoted: bool, op: &str, right: &str) -> bool {
    let numbers = if left_quoted { None } else { number(left).zip(number(right)) };
    let ord = match numbers {
        Some((a, b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
        None => text_order(left, right),
    };
    let equal = || numbers.map_or_else(|| super::conditional::wildcard(left, right), |(a, b)| a == b);
    match op {
        "=" => equal(),
        "<>" => !equal(),
        "<" => ord == Ordering::Less,
        ">" => ord == Ordering::Greater,
        "<=" => ord != Ordering::Greater,
        ">=" => ord != Ordering::Less,
        _ => false,
    }
}

/// A number with optional leading `-` and `$` and `,` thousands separators; no exponent.
fn number(s: &str) -> Option<f64> {
    let (negative, rest) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let rest = rest.strip_prefix('$').unwrap_or(rest);
    let (negative, rest) = match rest.strip_prefix('-') {
        Some(r) if !negative => (true, r),
        _ => (negative, rest),
    };
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '.') || !rest.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = rest.replace(',', "").parse::<f64>().ok().filter(|n| n.is_finite())?;
    Some(if negative { -n } else { n })
}

/// Alphabetical order ignoring case and accents first; then a lowercase letter before its capital.
fn text_order(a: &str, b: &str) -> Ordering {
    wordcraft_doc::collate::collate(a, b, None).then_with(|| {
        a.chars().zip(b.chars()).find(|(x, y)| x != y).map_or_else(|| a.cmp(b), |(x, y)| x.is_uppercase().cmp(&y.is_uppercase()).then(x.cmp(&y)))
    })
}
