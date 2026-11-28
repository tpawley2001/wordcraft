//! Text frames (`w:framePr`, ECMA-376 §17.3.1.11): Developer › Legacy Tools › Insert Frame, the
//! Format Frame dialog and its Remove Frame button.
//!
//! A frame is the longest run of consecutive paragraphs in one block list whose direct
//! `props.frame` are equal: Word treats adjacent paragraphs with identical `w:framePr` as one
//! frame. Paragraphs with a drop cap are not text frames here.

use serde_json::{Value, json};
use wordcraft_doc::props::TextFrame;
use wordcraft_doc::{Block, PartKind, Path, StoryRef};

use crate::{CmdError, CmdResult, CommandSpec, Session};

/// The largest length the dialog takes, in points (22 inches, Word's page size limit).
const MAX_LEN: f32 = 1584.0;
const X_NAMES: [&str; 5] = ["left", "right", "center", "inside", "outside"];
const Y_NAMES: [&str; 5] = ["top", "bottom", "center", "inside", "outside"];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("insert.frame", "Insert Frame", "Developer › Controls › Legacy Tools", insert_frame),
        CommandSpec::new("format.frame", "Format Frame", "Developer › Controls › Legacy Tools", format_frame).params(
            r#"{"wrap"?: "none"|"around", "width"?: null|pt, "height"?: null|{"rule": "atLeast"|"exactly", "value": pt}, "horizontal"?: {"position"?: "left"|"right"|"center"|"inside"|"outside"|pt, "relativeTo"?: "margin"|"page"|"column", "distance"?: pt}, "vertical"?: {"position"?: "top"|"bottom"|"center"|"inside"|"outside"|pt, "relativeTo"?: "margin"|"page"|"paragraph", "distance"?: pt}, "moveWithText"?: bool, "lockAnchor"?: bool}"#,
        ),
        CommandSpec::new("format.removeFrame", "Remove Frame", "Developer › Controls › Legacy Tools", remove_frame),
        CommandSpec::new("format.frameInfo", "Frame Settings", "Developer › Controls › Legacy Tools", |s, _| {
            Ok(frame_info(s).unwrap_or(Value::Null))
        })
        .pure(),
    ]
}

/// The Format Frame dialog's view of the frame at the selection start (`format.frameInfo`);
/// `None` when the selection start isn't in a frame.
pub fn frame_info(s: &Session) -> Option<Value> {
    frame_at(s).map(|(_, _, paths)| info(s, &paths))
}

/// The frame a paragraph belongs to, if it is one (a drop cap is not).
fn para_frame(b: &Block) -> Option<&TextFrame> {
    b.as_para().filter(|p| p.props.drop_cap.is_none()).and_then(|p| p.props.frame.as_ref())
}

/// The frame at the selection start: its story, its settings and the paths of all its paragraphs.
fn frame_at(s: &Session) -> Option<(StoryRef, TextFrame, Vec<Path>)> {
    let a = s.sel.ordered().0;
    let blocks = s.doc.container(a.story, &a.path)?;
    let i = a.path.last();
    let f = blocks.get(i).and_then(|b| para_frame(b))?.clone();
    let same = |j: usize| blocks.get(j).and_then(|b| para_frame(b)) == Some(&f);
    let mut first = i;
    while first > 0 && same(first - 1) {
        first -= 1;
    }
    let mut last = i;
    while same(last + 1) {
        last += 1;
    }
    let paths = (first..=last).map(|j| a.path.with_last(j)).collect();
    Some((a.story, f, paths))
}

fn set_all(s: &mut Session, story: StoryRef, paths: &[Path], f: Option<TextFrame>) -> Result<(), CmdError> {
    for path in paths {
        let para = s.doc.para_mut(story, path)?;
        para.props.frame = f.clone();
        para.touch();
    }
    Ok(())
}

fn insert_frame(s: &mut Session, _: &Value) -> CmdResult {
    let (a, b) = s.sel.ordered();
    if a.story != b.story {
        return Err(CmdError::Failed("the selection spans two stories".into()));
    }
    if let StoryRef::Part(id) = a.story
        && !matches!(s.doc.parts.get(&id).map(|p| p.kind), Some(PartKind::Header | PartKind::Footer))
    {
        return Err(CmdError::Failed("a frame can't be inserted in a note, comment or text box".into()));
    }
    let paths = crate::cmd::selected_paths(s);
    let Some(parent) = paths.first().map(|p| p.parent().to_vec()) else {
        return Err(CmdError::Failed("no paragraph selected".into()));
    };
    if paths.iter().any(|p| p.parent() != parent.as_slice()) {
        return Err(CmdError::Failed("the selection spans more than one table cell or a table".into()));
    }
    for path in &paths {
        let Some(para) = s.doc.para(a.story, path) else {
            return Err(CmdError::Failed("the selection is not in a paragraph".into()));
        };
        if para.props.frame.is_some() || para.props.drop_cap.is_some() {
            return Err(CmdError::Failed("the selection is already in a frame".into()));
        }
    }
    let f = TextFrame { wrap: "around".into(), h_anchor: "text".into(), v_anchor: "text".into(), h_space: 9.0, ..Default::default() };
    set_all(s, a.story, &paths, Some(f))?;
    Ok(json!({"paragraphs": paths.len()}))
}

fn remove_frame(s: &mut Session, _: &Value) -> CmdResult {
    let (story, _, paths) = frame_at(s).ok_or_else(not_in_frame)?;
    set_all(s, story, &paths, None)?;
    Ok(json!({"paragraphs": paths.len()}))
}

fn not_in_frame() -> CmdError {
    CmdError::Failed("the selection is not in a frame".into())
}

fn bad(msg: impl Into<String>) -> CmdError {
    CmdError::Params(msg.into())
}

/// A finite length in `lo..=hi` points.
fn length(v: &Value, what: &str, lo: f32, hi: f32) -> Result<f32, CmdError> {
    let x = v.as_f64().ok_or_else(|| bad(format!("`{what}` must be a number of points")))? as f32;
    if !x.is_finite() || x < lo || x > hi {
        return Err(bad(format!("`{what}` must be between {lo} and {hi} points")));
    }
    Ok(x)
}

/// A position: one of `names`, or a distance in points.
enum Position {
    Named(&'static str),
    At(f32),
}

fn position(v: &Value, what: &str, names: &[&'static str]) -> Result<Position, CmdError> {
    if let Some(name) = v.as_str() {
        return names.iter().find(|n| **n == name).map(|n| Position::Named(n)).ok_or_else(|| bad(format!("unknown {what} `{name}`")));
    }
    length(v, what, -MAX_LEN, MAX_LEN).map(Position::At)
}

/// One axis of the dialog, checked.
#[derive(Default)]
struct Axis {
    position: Option<Position>,
    anchor: Option<&'static str>,
    distance: Option<f32>,
}

fn axis(v: Option<&Value>, what: &str, names: &[&'static str], anchors: &[(&str, &'static str)]) -> Result<Axis, CmdError> {
    let Some(v) = v else { return Ok(Axis::default()) };
    if !v.is_object() {
        return Err(bad(format!("`{what}` must be an object")));
    }
    let position = v.get("position").map(|p| position(p, &format!("{what} position"), names)).transpose()?;
    let anchor = match v.get("relativeTo") {
        None => None,
        Some(r) => {
            let name = r.as_str().unwrap_or_default();
            let found = anchors.iter().find(|(k, _)| *k == name).map(|(_, m)| *m);
            Some(found.ok_or_else(|| bad(format!("unknown {what} relativeTo `{r}`")))?)
        }
    };
    let distance = v.get("distance").map(|d| length(d, &format!("{what} distance"), 0.0, MAX_LEN)).transpose()?;
    Ok(Axis { position, anchor, distance })
}

fn format_frame(s: &mut Session, v: &Value) -> CmdResult {
    if !v.is_object() {
        return Err(bad("parameters must be an object"));
    }
    let wrap = match v.get("wrap") {
        None => None,
        Some(w) => Some(match w.as_str() {
            Some("none") => "notBeside",
            Some("around") => "around",
            _ => return Err(bad(format!("unknown wrap `{w}`"))),
        }),
    };
    let width = match v.get("width") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(w) => Some(Some(length(w, "width", 1.0, MAX_LEN)?)),
    };
    let height = match v.get("height") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(h) => {
            let exact = match h.get("rule").and_then(Value::as_str) {
                Some("atLeast") => false,
                Some("exactly") => true,
                _ => return Err(bad("height `rule` must be atLeast or exactly")),
            };
            let value = length(h.get("value").unwrap_or(&Value::Null), "height value", 1.0, MAX_LEN)?;
            Some(Some((value, exact)))
        }
    };
    let h = axis(v.get("horizontal"), "horizontal", &X_NAMES, &[("margin", "margin"), ("page", "page"), ("column", "text")])?;
    let vert = axis(v.get("vertical"), "vertical", &Y_NAMES, &[("margin", "margin"), ("page", "page"), ("paragraph", "text")])?;
    let flag = |k: &str| match v.get(k) {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(bad(format!("`{k}` must be true or false"))),
    };
    let (move_with_text, lock) = (flag("moveWithText")?, flag("lockAnchor")?);

    let (story, mut f, paths) = frame_at(s).ok_or_else(not_in_frame)?;
    if let Some(w) = wrap {
        f.wrap = w.into();
    }
    if let Some(w) = width {
        f.w = w;
    }
    if let Some(h) = height {
        f.h = h.map(|(x, _)| x);
        f.h_exact = h.is_some_and(|(_, e)| e);
    }
    match h.position {
        Some(Position::Named(n)) => f.x_align = Some(n.into()),
        Some(Position::At(x)) => (f.x_align, f.x) = (None, x),
        None => {}
    }
    match vert.position {
        Some(Position::Named(n)) => f.y_align = Some(n.into()),
        Some(Position::At(y)) => (f.y_align, f.y) = (None, y),
        None => {}
    }
    if let Some(a) = h.anchor {
        f.h_anchor = a.into();
    }
    if let Some(a) = vert.anchor {
        f.v_anchor = a.into();
    }
    if let Some(d) = h.distance {
        f.h_space = d;
    }
    if let Some(d) = vert.distance {
        f.v_space = d;
    }
    // Move with text is the vertical anchor being the paragraph (the two boxes are linked).
    match move_with_text {
        Some(true) => f.v_anchor = "text".into(),
        Some(false) if f.v_anchor == "text" => f.v_anchor = "margin".into(),
        _ => {}
    }
    if let Some(l) = lock {
        f.anchor_lock = l.then_some(true);
    }
    set_all(s, story, &paths, Some(f))?;
    Ok(info(s, &paths))
}

/// The Format Frame dialog's view of the frame at the selection start.
fn info(s: &Session, paths: &[Path]) -> Value {
    let Some((_, f, _)) = frame_at(s) else { return Value::Null };
    let wrap = if matches!(f.wrap.as_str(), "around" | "auto" | "tight" | "through") { "around" } else { "none" };
    let height = f.h.map_or(Value::Null, |h| json!({"rule": if f.h_exact { "exactly" } else { "atLeast" }, "value": h}));
    let pos = |align: &Option<Box<str>>, at: f32| align.as_deref().map_or(json!(at), |a| json!(a));
    let rel = |a: &str, text: &str| match a {
        "margin" => "margin".to_string(),
        "page" => "page".to_string(),
        _ => text.to_string(),
    };
    json!({
        "wrap": wrap,
        "width": f.w,
        "height": height,
        "horizontal": {"position": pos(&f.x_align, f.x), "relativeTo": rel(&f.h_anchor, "column"), "distance": f.h_space},
        "vertical": {"position": pos(&f.y_align, f.y), "relativeTo": rel(&f.v_anchor, "paragraph"), "distance": f.v_space},
        "moveWithText": f.v_anchor == "text",
        "lockAnchor": f.anchor_lock == Some(true),
        "paragraphs": paths.len(),
    })
}
