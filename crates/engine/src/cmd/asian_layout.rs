//! Home › Paragraph › Asian Layout: Fit Text (`w:fitText`, ECMA-376 §17.3.2.14), Two Lines in One
//! and Horizontal in Vertical (`w:eastAsianLayout`, §17.3.2.10) on the selected text, and
//! Combine Characters (an `EQ \o` field, as Word stores it; see [`wordcraft_doc::eq::Combine`]).

use serde_json::{Value, json};
use wordcraft_doc::eq::{COMBINE_MAX, Combine};
use wordcraft_doc::para::OBJ;
use wordcraft_doc::props::{CharProps, CombineBrackets, EastAsianLayout, FitText};
use wordcraft_doc::{InlineObject, Pos, StoryRef};

use crate::{CmdError, CmdResult, CommandSpec, Session, p};

/// The widest fit text region, points (22 in, Word's largest page width).
pub const MAX_FIT_WIDTH: f32 = 1584.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("format.fitText", "Fit Text", "Home › Paragraph › Asian Layout", fit_text)
            .params(r#"{"width": number} | {"remove": true}"#)
            .when(collapsed),
        CommandSpec::new("format.twoLinesInOne", "Two Lines in One", "Home › Paragraph › Asian Layout", two_lines_in_one)
            .params(r#"{"on": bool, "brackets"?: "none" | "round" | "square" | "angle" | "curly"}"#)
            .when(collapsed),
        CommandSpec::new("format.horizontalInVertical", "Horizontal in Vertical", "Home › Paragraph › Asian Layout", horizontal_in_vertical)
            .params(r#"{"on": bool, "fitInLine"?: bool}"#)
            .when(collapsed),
        CommandSpec::new("format.combineCharacters", "Combine Characters", "Home › Paragraph › Asian Layout", combine_characters)
            .params(r#"{"text"?: string, "font"?: string, "size"?: number} | {"remove": true}"#)
            .when(no_combine_target),
        CommandSpec::new("format.asianLayout", "Asian Layout at Selection", "Home › Paragraph › Asian Layout", |s, _| Ok(state(s))).pure(),
    ]
}

/// Greyed out with no text selected.
fn collapsed(s: &Session) -> Option<&'static str> {
    s.sel.is_collapsed().then_some("select the text first")
}

/// Greyed out with no text selected and no combined characters beside the caret.
fn no_combine_target(s: &Session) -> Option<&'static str> {
    (s.sel.is_collapsed() && combine_field(s).is_none()).then_some("select the characters to combine")
}

/// The largest font size Word takes, points.
const MAX_SIZE: f32 = 1638.0;

/// What Combine Characters works on.
struct CombineTarget {
    /// The range to replace.
    from: Pos,
    to: Pos,
    text: String,
    props: CharProps,
}

/// A combine field selected, or beside the caret: its offset, the field and its props.
fn combine_field(s: &Session) -> Option<(Pos, Combine, CharProps)> {
    let (a, b) = s.sel.ordered();
    if a.story != b.story || a.path != b.path {
        return None;
    }
    let para = s.doc.para_at(&a)?;
    let at = |off: usize| -> Option<(Pos, Combine, CharProps)> {
        let Some(InlineObject::Field { instr, .. }) = para.object_at(off) else { return None };
        let c = Combine::parse(instr)?;
        Some((Pos { off, ..a.clone() }, c, para.props_of_char(off).clone()))
    };
    if a.off == b.off {
        let before = para.text.get(..a.off).and_then(|t| t.chars().next_back()).filter(|c| *c == OBJ).map(|c| a.off - c.len_utf8());
        return before.and_then(at).or_else(|| at(a.off));
    }
    (para.text.get(a.off..b.off)? == OBJ.to_string()).then(|| at(a.off)).flatten()
}

/// The selection as Combine Characters sees it.
fn combine_target(s: &Session) -> Result<CombineTarget, CmdError> {
    if let Some((from, c, props)) = combine_field(s) {
        let to = Pos { off: from.off + OBJ.len_utf8(), ..from.clone() };
        return Ok(CombineTarget { from, to, text: c.text(), props });
    }
    let (a, b) = s.sel.ordered();
    if a.off == b.off {
        return Err(CmdError::Failed("select the characters to combine".into()));
    }
    if a.story != b.story || a.path != b.path {
        return Err(CmdError::Failed("select up to six characters".into()));
    }
    let para = s.doc.para_at(&a).ok_or_else(|| CmdError::Failed("no paragraph at the selection".into()))?;
    let text = para.text.get(a.off..b.off).ok_or_else(|| CmdError::Failed("bad selection".into()))?;
    if Combine::split(text).is_none() {
        return Err(CmdError::Failed("select up to six characters".into()));
    }
    // Half the first character's size, rounded down to the half point.
    let mut props = para.props_of_char(a.off).clone();
    let size = s.doc.styles.resolve_char(para.props.style.as_deref(), &props).size;
    props.size = Some((size.floor() / 2.0).max(1.0));
    Ok(CombineTarget { from: a, to: b, text: text.to_string(), props })
}

/// Home › Paragraph › Asian Layout › Combine Characters: up to six characters set small in two
/// lines in one character's space, an `EQ \o(\s\up6(…),\s\do2(…))` field as in Word; or
/// (`remove`) the field back to plain text.
fn combine_characters(s: &mut Session, v: &Value) -> CmdResult {
    if p::bool(v, "remove") == Some(true) {
        let (from, c, props) = combine_field(s).ok_or_else(|| CmdError::Failed("no combined characters at the selection".into()))?;
        let para = s.doc.para_at(&from).ok_or_else(|| CmdError::Failed("no paragraph at the selection".into()))?;
        let prev = para.text.get(..from.off).and_then(|t| t.char_indices().next_back()).map(|(i, _)| i);
        let around = match prev {
            Some(i) => para.props_of_char(i),
            None => &para.mark,
        };
        let mut props = props;
        props.size = around.size;
        props.font = around.font.clone();
        let to = Pos { off: from.off + OBJ.len_utf8(), ..from.clone() };
        s.sel = crate::Selection { anchor: from, focus: to };
        let at = super::delete_selection(s)?;
        let end = s.doc.insert_text(&at, &c.text(), &props)?;
        s.sel = crate::Selection { anchor: at, focus: end };
        return super::sel_result(s);
    }
    let size = match v.get("size") {
        None | Some(Value::Null) => None,
        Some(x) => Some(x.as_f64().filter(|f| f.is_finite()).ok_or_else(|| CmdError::Params("`size` must be a number of points".into()))? as f32),
    };
    let font = match v.get("font") {
        None | Some(Value::Null) => None,
        Some(x) => match x.as_str().map(str::trim) {
            Some(f) if !f.is_empty() => Some(f.to_string()),
            _ => return Err(CmdError::Params("`font` must be a font name".into())),
        },
    };
    let given = match v.get("text") {
        None | Some(Value::Null) => None,
        Some(x) => {
            let t = x.as_str().ok_or_else(|| CmdError::Params("`text` must be a string".into()))?;
            if Combine::split(t).is_none() {
                return Err(CmdError::Params(format!("`text` must be 1 to {COMBINE_MAX} characters")));
            }
            Some(t.to_string())
        }
    };
    let mut t = match (combine_target(s), given) {
        (Ok(t), None) => t,
        (Ok(t), Some(text)) => CombineTarget { text, ..t },
        (Err(e), Some(text)) => {
            let (a, b) = s.sel.ordered();
            if a.story != b.story || a.path != b.path {
                return Err(e);
            }
            // Typed text replaces whatever is selected (or goes in at the caret).
            let para = s.doc.para_at(&a).ok_or_else(|| CmdError::Failed("no paragraph at the selection".into()))?;
            let mut props = if a.off < b.off && a.off < para.len() { para.props_of_char(a.off).clone() } else { s.typing_props() };
            let size = s.doc.styles.resolve_char(para.props.style.as_deref(), &props).size;
            props.size = Some((size.floor() / 2.0).max(1.0));
            CombineTarget { from: a, to: b, text, props }
        }
        (Err(e), None) => return Err(e),
    };
    if let Some(size) = size {
        t.props.size = Some(size.clamp(1.0, MAX_SIZE));
    }
    if let Some(font) = font {
        t.props.font = Some(font);
    }
    let c = Combine::split(&t.text).ok_or_else(|| CmdError::Failed(format!("select up to {COMBINE_MAX} characters")))?;
    s.sel = crate::Selection { anchor: t.from.clone(), focus: t.to.clone() };
    let at = super::delete_selection(s)?;
    let obj =
        InlineObject::Field { instr: c.instr(), result: t.text, locked: false, dirty: false, code: false, form: String::new(), code_paras: None };
    let end = s.doc.insert_object(&at, obj, &t.props)?;
    s.sel = crate::Selection { anchor: at, focus: end };
    super::sel_result(s)
}

/// These dialogs act on selected text only.
fn need_selection(s: &Session) -> Result<(), CmdError> {
    if s.sel.is_collapsed() { Err(CmdError::Failed("select the text first".into())) } else { Ok(()) }
}

fn fit_text(s: &mut Session, v: &Value) -> CmdResult {
    if p::bool(v, "remove") == Some(true) {
        need_selection(s)?;
        return super::format::apply(s, &|c| c.fit_text = None);
    }
    let width = p::req_f32(v, "width")?;
    if width <= 0.0 || width > MAX_FIT_WIDTH {
        return Err(CmdError::Params(format!("`width` must be more than 0 and at most {MAX_FIT_WIDTH} pt")));
    }
    need_selection(s)?;
    let id = next_id(s, |c| c.fit_text.and_then(|f| f.id).map(i64::from));
    let id = u32::try_from(id).unwrap_or(u32::MAX);
    super::format::apply(s, &|c| c.fit_text = Some(FitText { width, id: Some(id) }))
}

fn two_lines_in_one(s: &mut Session, v: &Value) -> CmdResult {
    let on = p::bool(v, "on").ok_or_else(|| CmdError::Params("`on` (bool) is required".into()))?;
    if !on {
        need_selection(s)?;
        return super::format::apply(s, &|c| {
            clear(c, |l| {
                l.combine = None;
                l.combine_brackets = None;
            })
        });
    }
    let name = p::str(v, "brackets").unwrap_or("none");
    let brackets = match CombineBrackets::from_ooxml(name.trim()) {
        Some(CombineBrackets::None) => None,
        Some(b) => Some(b),
        None => return Err(CmdError::Params(format!("unknown brackets `{name}` (none, round, square, angle, curly)"))),
    };
    need_selection(s)?;
    let id = layout_id(s);
    super::format::apply(s, &|c| {
        let l = c.east_asian_layout.get_or_insert_with(EastAsianLayout::default);
        l.combine = Some(true);
        l.combine_brackets = brackets;
        l.vert = None;
        l.vert_compress = None;
        l.id = Some(id);
    })
}

fn horizontal_in_vertical(s: &mut Session, v: &Value) -> CmdResult {
    let on = p::bool(v, "on").ok_or_else(|| CmdError::Params("`on` (bool) is required".into()))?;
    if !on {
        need_selection(s)?;
        return super::format::apply(s, &|c| {
            clear(c, |l| {
                l.vert = None;
                l.vert_compress = None;
            })
        });
    }
    let fit = p::bool(v, "fitInLine").unwrap_or(true);
    need_selection(s)?;
    let id = layout_id(s);
    super::format::apply(s, &|c| {
        let l = c.east_asian_layout.get_or_insert_with(EastAsianLayout::default);
        l.vert = Some(true);
        l.vert_compress = Some(fit);
        l.combine = None;
        l.combine_brackets = None;
        l.id = Some(id);
    })
}

/// Turn one setting off (`f`), with the region id; nothing left = no `w:eastAsianLayout`.
fn clear(c: &mut CharProps, f: impl Fn(&mut EastAsianLayout)) {
    if let Some(l) = c.east_asian_layout.as_mut() {
        f(l);
        l.id = None;
        if *l == EastAsianLayout::default() {
            c.east_asian_layout = None;
        }
    }
}

fn layout_id(s: &Session) -> i32 {
    let id = next_id(s, |c| c.east_asian_layout.as_ref().and_then(|l| l.id).map(i64::from));
    i32::try_from(id).unwrap_or(i32::MAX)
}

/// 1 + the largest id `get` finds on any run or paragraph mark of any story (1 if none).
fn next_id(s: &Session, get: impl Fn(&CharProps) -> Option<i64>) -> i64 {
    let stories = std::iter::once(StoryRef::Body).chain(s.doc.parts.keys().map(|k| StoryRef::Part(*k)));
    let mut max = 0i64;
    for story in stories {
        for path in s.doc.para_paths(story) {
            let Some(para) = s.doc.para(story, &path) else { continue };
            for c in para.runs.iter().map(|r| &r.props).chain(std::iter::once(&para.mark)) {
                if let Some(id) = get(c) {
                    max = max.max(id);
                }
            }
        }
    }
    max.saturating_add(1).max(1)
}

/// The formatting of the first selected character (or at a caret), its character style's
/// settings under the direct ones.
fn props_at_selection(s: &Session) -> CharProps {
    let (a, b) = s.sel.ordered();
    let Some(para) = s.doc.para_at(&a) else { return CharProps::default() };
    let direct = if a != b && a.off < para.len() { para.props_of_char(a.off) } else { para.props_at(a.off) };
    let mut out = CharProps::default();
    if let Some(cs) = direct.style.as_deref() {
        for st in s.doc.styles.chain(cs) {
            out.overlay(&st.chr);
        }
    }
    out.overlay(direct);
    out
}

/// `format.asianLayout`: what the dialogs show for the selection.
pub fn state(s: &Session) -> Value {
    let c = props_at_selection(s);
    let fit = c.fit_text.filter(|f| f.width.is_finite() && f.width > 0.0).map(|f| json!({"width": f.width.min(MAX_FIT_WIDTH)}));
    let l = c.east_asian_layout.unwrap_or_default();
    let two = (l.combine == Some(true)).then(|| json!({"brackets": l.combine_brackets.unwrap_or(CombineBrackets::None).ooxml()}));
    let hv = (l.vert == Some(true)).then(|| json!({"fitInLine": l.vert_compress.unwrap_or(false)}));
    let combine = combine_field(s).map(|(_, c, props)| {
        let size = s.doc.para_at(&s.sel.focus).map(|p| s.doc.styles.resolve_char(p.props.style.as_deref(), &props).size);
        json!({"text": c.text(), "size": size, "font": props.font})
    });
    json!({"fitText": fit, "twoLinesInOne": two, "horizontalInVertical": hv, "combine": combine})
}
