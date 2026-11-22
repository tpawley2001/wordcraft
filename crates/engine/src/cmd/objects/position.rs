//! Layout dialog › Position (`arrange.positionOptions`): each axis by an alignment or an offset,
//! relative to the page, a margin, the column or the paragraph, and the tab's Options: Move
//! object with text, Lock anchor, Allow overlap and Layout in table cell. One command, so one
//! undo step.

use super::arrange::{MAX_OFFSET, move_with_text, moves_with_text};
use super::select::{selected, with_float};
use super::{CmdError, CmdResult, Float, Session, Value, Wrap, json, p};
use wordcraft_doc::para::{Anchor, FloatAlign};

/// One axis of the Position tab: what it is relative to, and an alignment or an offset (points).
type AxisPosition = (Anchor, Option<FloatAlign>, f32);

/// The `horizontal` (`across`) or `vertical` part of `arrange.positionOptions`; None if left out.
fn axis_position(v: &Value, across: bool) -> Result<Option<AxisPosition>, CmdError> {
    let (key, off) = if across { ("horizontal", "x") } else { ("vertical", "y") };
    let Some(a) = v.get(key).filter(|a| !a.is_null()) else { return Ok(None) };
    if !a.is_object() {
        return Err(CmdError::Params(format!("`{key}` must be an object")));
    }
    let rel = p::str(a, "relativeTo").unwrap_or("margin");
    let anchor = match (rel, across) {
        ("margin", _) => Anchor::Margin,
        ("page", _) => Anchor::Page,
        ("insideMargin", _) => Anchor::InsideMargin,
        ("outsideMargin", _) => Anchor::OutsideMargin,
        ("column", true) => Anchor::Column,
        ("leftMargin", true) => Anchor::LeftMargin,
        ("rightMargin", true) => Anchor::RightMargin,
        ("paragraph", false) => Anchor::Paragraph,
        ("topMargin", false) => Anchor::TopMargin,
        ("bottomMargin", false) => Anchor::BottomMargin,
        _ => return Err(CmdError::Params(format!("`{key}.relativeTo` can't be `{rel}`"))),
    };
    match (a.get("align"), a.get(off)) {
        (Some(_), Some(_)) => Err(CmdError::Params(format!("`{key}`: `align` or `{off}`, not both"))),
        (Some(al), None) => {
            let align = match (al.as_str().unwrap_or(""), across) {
                ("left", true) | ("top", false) => FloatAlign::Start,
                ("center", _) => FloatAlign::Center,
                ("right", true) | ("bottom", false) => FloatAlign::End,
                ("inside", _) => FloatAlign::Inside,
                ("outside", _) => FloatAlign::Outside,
                _ => return Err(CmdError::Params(format!("bad `{key}.align`"))),
            };
            // A paragraph has no height to align in.
            if anchor == Anchor::Paragraph {
                return Err(CmdError::Params("an object can't be aligned relative to its paragraph; give `y`".into()));
            }
            Ok(Some((anchor, Some(align), 0.0)))
        }
        (None, Some(_)) => {
            let at = p::f32(a, off).ok_or_else(|| CmdError::Params(format!("`{key}.{off}` must be a number")))?;
            Ok(Some((anchor, None, at.clamp(-MAX_OFFSET, MAX_OFFSET))))
        }
        (None, None) => Err(CmdError::Params(format!("`{key}` needs `align` or `{off}`"))),
    }
}

/// The Position tab's Options as given: (lockAnchor, allowOverlap, layoutInCell, moveWithText),
/// each None when left out.
type Options = (Option<bool>, Option<bool>, Option<bool>, Option<bool>);

fn options(v: &Value) -> Result<Options, CmdError> {
    let flag = |k: &str| match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(CmdError::Params(format!("`{k}` must be true or false"))),
    };
    Ok((flag("lockAnchor")?, flag("allowOverlap")?, flag("layoutInCell")?, flag("moveWithText")?))
}

/// The Options of a floating object as `arrange.positionOptions` takes them.
pub fn position_state(f: &Float) -> Value {
    json!({
        "lockAnchor": f.lock_anchor,
        "allowOverlap": !f.no_overlap,
        "layoutInCell": !f.outside_cell,
        "moveWithText": moves_with_text(f),
    })
}

/// The selected object and its Options (null for an In Line with Text one, which has none).
fn report(s: &Session) -> CmdResult {
    let (pos, obj) = selected(s).ok_or_else(|| CmdError::Disabled("no picture or shape selected".into()))?;
    let opts = obj.frame().filter(|(_, _, f)| f.wrap != Wrap::Inline).map_or(Value::Null, |(_, _, f)| position_state(f));
    Ok(json!({"object": serde_json::to_value(&obj).unwrap_or(Value::Null), "pos": crate::cmd::pos_json(&pos), "options": opts}))
}

/// Layout dialog › Position: each axis given gets its alignment or offset and what it is relative
/// to, and each Option given is set, in one undo step. `{"query": true}` only reports.
pub(super) fn position_options(s: &mut Session, v: &Value) -> CmdResult {
    if p::bool(v, "query") == Some(true) {
        return report(s);
    }
    let (across, down) = (axis_position(v, true)?, axis_position(v, false)?);
    let (lock, overlap, in_cell, with_text) = options(v)?;
    let has_options = lock.is_some() || overlap.is_some() || in_cell.is_some() || with_text.is_some();
    if across.is_none() && down.is_none() && !has_options {
        return Err(CmdError::Params(
            "`horizontal`, `vertical` or an option (lockAnchor, allowOverlap, layoutInCell, moveWithText) is required".into(),
        ));
    }
    let (_, obj) = selected(s).ok_or_else(|| CmdError::Disabled("no picture or shape selected".into()))?;
    let inline = obj.frame().is_none_or(|(_, _, f)| f.wrap == Wrap::Inline);
    // Word greys the Options out for an object In Line with Text; a position floats it first.
    if inline && across.is_none() && down.is_none() {
        return Err(CmdError::Disabled("the Options are for floating objects: choose a text wrapping or a position first".into()));
    }
    with_float(s, |f| {
        if f.wrap == Wrap::Inline {
            f.wrap = Wrap::Square;
        }
        if let Some((rel, align, x)) = across {
            (f.h_rel, f.h_align, f.x) = (rel, align, x);
        }
        if let Some((rel, align, y)) = down {
            (f.v_rel, f.v_align, f.y) = (rel, align, y);
        }
        if let Some(b) = lock {
            f.lock_anchor = b;
        }
        if let Some(b) = overlap {
            f.no_overlap = !b;
        }
        if let Some(b) = in_cell {
            f.outside_cell = !b;
        }
    })?;
    // Move object with text: down from the paragraph (or the page), staying where it is.
    if let Some(b) = with_text {
        s.touch();
        move_with_text(s, b)?;
    }
    report(s)
}
