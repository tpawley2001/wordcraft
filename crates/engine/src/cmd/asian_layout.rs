//! Home › Paragraph › Asian Layout: Fit Text (`w:fitText`, ECMA-376 §17.3.2.14), Two Lines in One
//! and Horizontal in Vertical (`w:eastAsianLayout`, §17.3.2.10) on the selected text.

use serde_json::{Value, json};
use wordcraft_doc::StoryRef;
use wordcraft_doc::props::{CharProps, CombineBrackets, EastAsianLayout, FitText};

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
        CommandSpec::new("format.asianLayout", "Asian Layout at Selection", "Home › Paragraph › Asian Layout", |s, _| Ok(state(s))).pure(),
    ]
}

/// Greyed out with no text selected.
fn collapsed(s: &Session) -> Option<&'static str> {
    s.sel.is_collapsed().then_some("select the text first")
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
    json!({"fitText": fit, "twoLinesInOne": two, "horizontalInVertical": hv})
}
