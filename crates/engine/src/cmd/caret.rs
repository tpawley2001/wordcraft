//! Caret movement and selection.

use serde_json::Value;
use wordcraft_doc::math_edit::MathPos;
use wordcraft_doc::para::OBJ;
use wordcraft_doc::props::TextDirection;
use wordcraft_doc::{InlineObject, Path, Pos, StoryRef};
use wordcraft_layout::ViewMode;
use wordcraft_layout::hit::page_lines;

use super::{parse_pos, sel_result};
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

const EXTEND: &str = r#"{"extend"?: bool}"#;
const WINDOW_EDGE: &str = r#"{"page": n, "y": pt, "extend"?: bool}"#;
/// A Click and Type drop can ask for at most this many empty paragraphs.
const MAX_CLICK_AND_TYPE_PARAGRAPHS: usize = 200;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("caret.left", "Left", "Navigation", |s, v| lr(s, v, true)).key("Left").params(EXTEND).pure(),
        CommandSpec::new("caret.right", "Right", "Navigation", |s, v| lr(s, v, false)).key("Right").params(EXTEND).pure(),
        CommandSpec::new("caret.up", "Up", "Navigation", |s, v| vert(s, v, -1)).key("Up").params(EXTEND).pure(),
        CommandSpec::new("caret.down", "Down", "Navigation", |s, v| vert(s, v, 1)).key("Down").params(EXTEND).pure(),
        // In a right-to-left paragraph the word to the left is the next one. On macOS ⌘←/⌘→ go
        // to the line's start and end, as in Word for Mac and every Mac text field (#954).
        CommandSpec::new("caret.wordLeft", "Word Left", "Navigation", |s, v| mv(s, v, if rtl_para(s) { word_right } else { word_left }))
            .key(super::mac_or("Alt+Left", "Mod+Left / Alt+Left"))
            .params(EXTEND)
            .pure(),
        CommandSpec::new("caret.wordRight", "Word Right", "Navigation", |s, v| mv(s, v, if rtl_para(s) { word_left } else { word_right }))
            .key(super::mac_or("Alt+Right", "Mod+Right / Alt+Right"))
            .params(EXTEND)
            .pure(),
        CommandSpec::new("caret.home", "Line Start", "Navigation", |s, v| line(s, v, true))
            .key(super::mac_or("Home / Mod+Left", "Home"))
            .params(EXTEND)
            .pure(),
        CommandSpec::new("caret.end", "Line End", "Navigation", |s, v| line(s, v, false))
            .key(super::mac_or("End / Mod+Right", "End"))
            .params(EXTEND)
            .pure(),
        CommandSpec::new("caret.paraUp", "Paragraph Up", "Navigation", |s, v| mv_to(s, v, para_up, true))
            .key("Mod+Up / Alt+Up")
            .params(EXTEND)
            .pure(),
        CommandSpec::new("caret.paraDown", "Paragraph Down", "Navigation", |s, v| mv(s, v, para_down))
            .key("Mod+Down / Alt+Down")
            .params(EXTEND)
            .pure(),
        CommandSpec::new("caret.docStart", "Document Start", "Navigation", |s, v| mv(s, v, |s, _| s.doc.start_of(s.sel.focus.story)))
            .key("Mod+Home")
            .params(EXTEND)
            .pure(),
        CommandSpec::new("caret.docEnd", "Document End", "Navigation", |s, v| mv(s, v, |s, _| s.doc.end_of(s.sel.focus.story)))
            .key("Mod+End")
            .params(EXTEND)
            .pure(),
        CommandSpec::new("caret.pageUp", "Page Up", "Navigation", |s, v| page(s, v, -1)).key("PageUp").params(EXTEND).pure(),
        CommandSpec::new("caret.pageDown", "Page Down", "Navigation", |s, v| page(s, v, 1)).key("PageDown").params(EXTEND).pure(),
        // Word for Windows' StartOfWindow / EndOfWindow; Word for Mac has no keys for them. The
        // shell passes the window's top (bottom) edge in page coordinates.
        CommandSpec::new("caret.windowTop", "Top of Window", "Navigation", |s, v| window_edge(s, v, false))
            .key(super::non_mac("Mod+Alt+PageUp"))
            .params(WINDOW_EDGE)
            .pure(),
        CommandSpec::new("caret.windowBottom", "Bottom of Window", "Navigation", |s, v| window_edge(s, v, true))
            .key(super::non_mac("Mod+Alt+PageDown"))
            .params(WINDOW_EDGE)
            .pure(),
        CommandSpec::new("caret.set", "Set Caret", "Navigation", set)
            .params(r#"{"pos": Pos, "extend"?: bool, "upstream"?: bool} | {"page": n, "x": pt, "y": pt}"#)
            .pure(),
        // Double-clicking empty page space: add the paragraphs needed to reach the click, then
        // put the caret there (Word's Click and Type).
        CommandSpec::new("caret.clickAndType", "Click and Type", "Navigation", click_and_type).params(r#"{"page": n (0-based), "x": pt, "y": pt}"#),
        CommandSpec::new("select.all", "Select All", "Home › Editing › Select", select_all)
            .key("Mod+A")
            .params(r#"{"whole"?: bool (default true: select the whole story; false: grow through the cell, row and table first)}"#)
            .pure(),
        CommandSpec::new("select.range", "Select Range", "Navigation", select_range).params(r#"{"anchor": Pos, "focus": Pos}"#).pure(),
        CommandSpec::new("select.word", "Select Word", "Navigation", select_word).pure(),
        CommandSpec::new("select.sentence", "Select Sentence", "Navigation", select_sentence).pure(),
        CommandSpec::new("select.paragraph", "Select Paragraph", "Navigation", select_paragraph).pure(),
        CommandSpec::new("select.dragUnit", "Extend Selection by Units", "Navigation", drag_unit)
            .params(r#"{"unit": "word|sentence|line|paragraph|document", "start": Pos, "end": Pos, "pos": Pos}"#)
            .pure(),
        CommandSpec::new("select.line", "Select Line", "Navigation", select_line).params(r#"{"pos"?: Pos}"#).pure(),
        CommandSpec::new("select.text", "Select Text", "Navigation", select_text).params(r#"{"text": string, "occurrence"?: n}"#).pure(),
        CommandSpec::new("select.collapse", "Collapse Selection", "Navigation", |s, v| {
            let to_end = p::bool(v, "end").unwrap_or(false);
            let (a, b) = s.sel.ordered();
            s.sel = Selection::caret(if to_end { b } else { a });
            s.caret_upstream = false;
            sel_result(s)
        })
        .key("Escape")
        .params(r#"{"end"?: bool (default false: collapse to the start; true: to the end)}"#)
        .pure(),
    ]
}

fn extend(v: &Value) -> bool {
    p::bool(v, "extend").unwrap_or(false)
}

fn apply(s: &mut Session, to: Pos, ext: bool) {
    if ext {
        s.sel.focus = to;
    } else {
        s.sel = Selection::caret(to);
    }
    s.pending = None;
}

fn mv(s: &mut Session, v: &Value, f: fn(&mut Session, &Pos) -> Pos) -> CmdResult {
    mv_to(s, v, f, false)
}

/// [`mv`]; a move back onto a collapsed heading lands on its start with `start` (Ctrl+Up goes to
/// paragraph starts), else on its end.
fn mv_to(s: &mut Session, v: &Value, f: fn(&mut Session, &Pos) -> Pos, start: bool) -> CmdResult {
    let ext = extend(v);
    s.goal_x = None;
    let from = s.sel.focus.clone();
    let to = f(s, &from);
    let to = shown_pos(s, &from, to, start);
    // A moved-to wrap point shows at the start of its line (End sets its own).
    s.caret_upstream = false;
    apply(s, to, ext);
    sel_result(s)
}

/// Is `pos` the end of a wrapped line (the same offset starts the next line)?
fn at_wrap_end(s: &mut Session, pos: &Pos) -> bool {
    let hint = s.page_hint;
    s.layout().at_wrap_end(pos, hint)
}

/// `to`, reached by a move from `from`, taken off text a collapsed heading hides (#1745): forward
/// to the start of the next block shown, back onto the heading (its start with `start`, else its
/// end). Word for Mac's Right arrow from the end of a collapsed
/// heading goes to the start of the next heading shown.
pub(crate) fn shown_pos(s: &Session, from: &Pos, to: Pos, start: bool) -> Pos {
    if to.story != StoryRef::Body {
        return to;
    }
    let folded = super::outline::folded(s);
    let Some(top) = to.path.0.first().map(|b| *b as usize) else { return to };
    let hidden = |i: usize| folded.get(i).copied().unwrap_or(false);
    if !hidden(top) {
        return to;
    }
    let paths = s.doc.para_paths(StoryRef::Body);
    let first = |path: &wordcraft_doc::Path| path.0.first().map_or(0, |b| *b as usize);
    let back = |start: bool| {
        (0..top).rev().find(|i| !hidden(*i)).and_then(|j| paths.iter().rfind(|p| first(p) == j)).map(|path| {
            let len = s.doc.para(StoryRef::Body, path).map_or(0, |p| p.len());
            Pos::new(StoryRef::Body, path.clone(), if start { 0 } else { len })
        })
    };
    let found = if to > *from {
        (top..s.doc.body.len())
            .find(|i| !hidden(*i))
            .and_then(|j| paths.iter().find(|p| first(p) >= j))
            .map(|path| Pos::new(StoryRef::Body, path.clone(), 0))
            // Nothing shown after the fold (the last heading is collapsed): the end of what shows.
            .or_else(|| back(false))
    } else {
        back(start)
    };
    found.unwrap_or_else(|| from.clone())
}

/// Does the caret's paragraph read right to left?
fn rtl_para(s: &Session) -> bool {
    s.doc.para_at(&s.sel.focus).is_some_and(|p| s.doc.styles.resolve_para(&p.props).bidi)
}

/// Is the caret's paragraph bidirectional (right to left, or with right-to-left text)? Arrow keys
/// move visually there.
fn bidi_para(s: &Session) -> bool {
    s.doc.para_at(&s.sel.focus).is_some_and(|p| wordcraft_doc::bidi::has_rtl(&p.text) || s.doc.styles.resolve_para(&p.props).bidi)
}

/// Left/Right: with a selection and no Shift, collapse to its edge.
fn lr(s: &mut Session, v: &Value, is_left: bool) -> CmdResult {
    if let Some(t) = turn(s) {
        // Vertical text (#8986): Left/Right change line; top-to-bottom lines stack leftwards.
        return line_step(s, v, (t == TextDirection::Down) == is_left, is_left);
    }
    lr_along(s, v, is_left)
}

/// The text direction at the caret when it is in turned (vertical) text.
fn turn(s: &mut Session) -> Option<TextDirection> {
    let l = s.layout();
    l.turn_at(&s.sel.focus, s.page_hint)
}

/// Vertical text: to the next (`next`) or previous line, at the same distance along it. With no
/// such line in the caret's flow (a table cell's only line, the whole flow's last column), Left/Right
/// step along the text as they did before (`is_left`: backwards).
fn line_step(s: &mut Session, v: &Value, next: bool, is_left: bool) -> CmdResult {
    let ext = extend(v);
    if !ext && !s.sel.is_collapsed() {
        let (a, b) = s.sel.ordered();
        s.sel = Selection::caret(if next { b } else { a });
        s.goal_x = None;
        s.caret_upstream = false;
        return sel_result(s);
    }
    let l = s.layout();
    let from = s.sel.focus.clone();
    let to = match l.turned_line(&from, s.goal_x, next, s.page_hint) {
        Some((p, g)) => {
            s.goal_x = Some(g);
            p
        }
        None => return lr_along(s, v, is_left),
    };
    // The line may be on the next or previous page (#9151).
    if let Some(c) = l.caret_on(&to, s.page_hint) {
        s.page_hint = c.page;
    }
    let gx = s.goal_x;
    apply(s, to, ext);
    s.goal_x = gx;
    sel_result(s)
}

/// Left/Right as a step along the text (`is_left`: backwards).
fn lr_along(s: &mut Session, v: &Value, is_left: bool) -> CmdResult {
    if !extend(v) && !s.sel.is_collapsed() {
        let (a, b) = s.sel.ordered();
        // The left edge of a selection in right-to-left text is its logical end.
        let to_start = is_left != rtl_para(s);
        s.sel = Selection::caret(if to_start { a } else { b });
        s.goal_x = None;
        s.caret_upstream = false;
        return sel_result(s);
    }
    if bidi_para(s) {
        return visual_lr(s, v, is_left);
    }
    let ext = extend(v);
    s.goal_x = None;
    let from = s.sel.focus.clone();
    // Word's two stops at a soft wrap: Left from the next line's start first shows the end of
    // the previous line, and Right from there shows the next line's start again (no character
    // is crossed, so a shifted selection moves on at once).
    if !ext && at_wrap_end(s, &from) {
        if is_left && !s.caret_upstream {
            s.caret_upstream = true;
            return sel_result(s);
        }
        if !is_left && s.caret_upstream {
            s.caret_upstream = false;
            return sel_result(s);
        }
    }
    if !ext
        && !s.math_left
        && let Some(r) = into_equation(s, is_left)
    {
        return r;
    }
    let to = past_hidden(s, &from, if is_left { left } else { right });
    // Text a collapsed heading hides is skipped (#1745).
    let to = shown_pos(s, &from, to, false);
    // Moving right onto a wrap end shows the caret after the previous line's last character;
    // moving left shows the start of the next line first.
    s.caret_upstream = !is_left && at_wrap_end(s, &to);
    apply(s, to, ext);
    sel_result(s)
}

/// Left/Right onto an equation opens it, at its end from the right and at its start from the
/// left, as in Word (#4138). Leaving it puts the caret on the far side, so the same arrow then
/// moves on instead of going back in. A caret.left/right that itself left an equation (sent
/// while editing one) moves on too.
/// Text the view hides is crossed first: the equation shown next to the caret opens, and one
/// the view hides does not.
fn into_equation(s: &mut Session, is_left: bool) -> Option<CmdResult> {
    let f = s.sel.focus.clone();
    let mut ranges = hidden_ranges(s, &f);
    ranges.sort_unstable_by_key(|r| r.start);
    let edge = hidden_edge(&ranges, f.off, is_left);
    let off = if is_left { edge.checked_sub(OBJ.len_utf8())? } else { edge };
    if !matches!(s.doc.para_at(&f)?.object_at(off), Some(InlineObject::Equation { .. })) || ranges.iter().any(|r| r.contains(&off)) {
        return None;
    }
    s.sel = Selection::caret(Pos { off, ..f });
    s.goal_x = None;
    s.pending = None;
    Some(super::equation::edit_at(s, (!is_left).then(MathPos::default)))
}

/// Left/Right in bidirectional text: one caret position to the left or right on the screen.
/// Past the line's visual end the caret goes to the neighbouring line in reading order (the
/// previous line when moving toward the paragraph's start edge).
fn visual_lr(s: &mut Session, v: &Value, is_left: bool) -> CmdResult {
    let ext = extend(v);
    s.goal_x = None;
    s.caret_upstream = false;
    let from = s.sel.focus.clone();
    let l = s.layout();
    let to = match l.visual_step(&from, is_left, s.page_hint) {
        Some(wordcraft_layout::VisualStep::Moved(p)) => p,
        Some(wordcraft_layout::VisualStep::Edge { start, stop, last_line, rtl }) => {
            let at = |off| Pos { off, ..from.clone() };
            // From the line's edge the step crosses the text the view hides too (#8268).
            if is_left != rtl {
                past_hidden(s, &at(start), left)
            } else if !last_line {
                at(stop)
            } else {
                let len = s.doc.para_at(&from).map_or(stop, |p| p.len());
                past_hidden(s, &at(len), right)
            }
        }
        None if is_left => past_hidden(s, &from, left),
        None => past_hidden(s, &from, right),
    };
    let to = shown_pos(s, &from, to, false);
    apply(s, to, ext);
    sel_result(s)
}

fn left(s: &mut Session, p: &Pos) -> Pos {
    if let Some(para) = s.doc.para_at(p)
        && para.before_invisible_markers(p.off) > 0
    {
        return Pos { off: para.prev_boundary(p.off), ..p.clone() };
    }
    to_neighbor(s, p, true, true)
}

fn right(s: &mut Session, p: &Pos) -> Pos {
    if let Some(para) = s.doc.para_at(p)
        && para.after_invisible_markers(p.off) < para.len()
    {
        return Pos { off: para.next_boundary(p.off), ..p.clone() };
    }
    to_neighbor(s, p, false, true)
}

/// The end (`is_left`) or start of the paragraph before or after `p`'s. With `skip_gone`, a
/// paragraph whose text and mark the view all leaves out (a wholly deleted paragraph in No
/// Markup) is passed over, as in Word (#8743): the layout collapses it, so it has no caret stop.
/// A paragraph whose mark stays shown keeps its stop, even with no visible text.
fn to_neighbor(s: &Session, p: &Pos, is_left: bool, skip_gone: bool) -> Pos {
    let story = p.story;
    let next = |path: &wordcraft_doc::Path| if is_left { s.doc.prev_para(story, path) } else { s.doc.next_para(story, path) };
    let Some(mut path) = next(&p.path) else { return p.clone() };
    let hide = s.hides_deleted_in(story);
    if skip_gone && hide.any() {
        let gone = |path: &wordcraft_doc::Path| {
            s.doc.para(story, path).is_some_and(|q| {
                hide.leaves_out(&s.doc, q.mark.ins, q.mark.del)
                    && q.runs.iter().all(|r| r.len == 0 || hide.leaves_out(&s.doc, r.props.ins, r.props.del))
            })
        };
        while gone(&path) {
            // Nothing shown past the gone paragraphs: the caret stays where it is.
            let Some(after) = next(&path) else { return p.clone() };
            path = after;
        }
    }
    let off = if is_left { s.doc.para(story, &path).map_or(0, wordcraft_doc::Paragraph::len) } else { 0 };
    Pos { story, path, off }
}

fn word_left(s: &mut Session, p: &Pos) -> Pos {
    shown_word_step(s, p, true).unwrap_or_else(|| word_left_step(s, p))
}

fn word_right(s: &mut Session, p: &Pos) -> Pos {
    shown_word_step(s, p, false).unwrap_or_else(|| word_right_step(s, p))
}

/// Ctrl+Left (`is_left`) / Ctrl+Right in a paragraph with text the view hides: the word stops
/// of the text that is shown, as in Word (#8772). Hidden text takes no stop, and the text on
/// either side of it reads as one, so `foot` and `ball` around a hidden deleted space are one
/// word. A stop is the place of the shown character after it (past the hidden text before
/// that character), or the end of the last shown character. With no shown text left on that
/// side, the caret goes to the neighbouring paragraph the view shows. `None` when the view
/// hides nothing in the paragraph.
fn shown_word_step(s: &Session, p: &Pos, is_left: bool) -> Option<Pos> {
    let mut ranges = hidden_ranges(s, p);
    if ranges.is_empty() {
        return None;
    }
    ranges.sort_unstable_by_key(|r| r.start);
    let para = s.doc.para_at(p)?;
    let mut shown = para.clone();
    for r in ranges.iter().rev() {
        shown.delete(r.start, r.end).ok()?;
    }
    // Where `p` is in the shown text: its offset less the hidden bytes before it.
    let off = para.clamp(p.off);
    let hidden_before: usize = ranges.iter().map(|r| off.min(r.end).saturating_sub(r.start)).sum();
    let v = off.saturating_sub(hidden_before);
    let v = if is_left {
        if shown.before_invisible_markers(v) == 0 {
            return Some(to_neighbor(s, p, true, true));
        }
        shown.word_start(v)
    } else {
        if shown.after_invisible_markers(v) >= shown.len() {
            return Some(to_neighbor(s, p, false, true));
        }
        shown.word_end(v)
    };
    // Back to the paragraph: the shown character at `v` lies past the hidden text before it;
    // the shown text's end is right after its last character.
    let at_end = v >= shown.len();
    let mut off = v;
    for r in &ranges {
        if r.start < off || (!at_end && r.start == off) {
            off += r.end.saturating_sub(r.start);
        } else {
            break;
        }
    }
    Some(Pos { off: para.clamp(off), ..p.clone() })
}

/// The byte ranges of `p`'s paragraph the view leaves out: tracked deletions with No Markup or
/// Simple Markup (or those Track Changes Options hide), tracked insertions with Original. Uses
/// the layout's rule, so the caret skips exactly the text that is not drawn.
fn hidden_ranges(s: &Session, p: &Pos) -> Vec<std::ops::Range<usize>> {
    let hide = s.hides_deleted_in(p.story);
    if !hide.any() {
        return Vec::new();
    }
    let Some(para) = s.doc.para_at(p) else { return Vec::new() };
    para.run_ranges().filter(|(_, c)| hide.leaves_out(&s.doc, c.ins, c.del)).map(|(r, _)| r).collect()
}

/// `step` from `from`, repeated while it crosses only text the view hides, so the caret moves
/// over what is shown, as in Word (#8268): a caret at either edge of hidden text is the same
/// place on screen. A step to another paragraph (or none at all) ends the scan.
fn past_hidden(s: &mut Session, from: &Pos, step: fn(&mut Session, &Pos) -> Pos) -> Pos {
    let mut ranges = hidden_ranges(s, from);
    let mut to = step(s, from);
    if ranges.is_empty() {
        return to;
    }
    ranges.sort_unstable_by_key(|r| r.start);
    let len = s.doc.para_at(from).map_or(0, |p| p.len());
    let mut at = from.clone();
    for _ in 0..=len {
        if to.story != from.story || to.path != from.path || to == at || shows_any(&ranges, at.off.min(to.off), at.off.max(to.off)) {
            return to;
        }
        at = to;
        to = step(s, &at);
    }
    to
}

/// The far edge of the hidden text right after (or, `is_left`, right before) `off`, across
/// adjacent hidden ranges (sorted by start): where a caret at `off` shows. `off` when none.
fn hidden_edge(ranges: &[std::ops::Range<usize>], mut off: usize, is_left: bool) -> usize {
    if is_left {
        for r in ranges.iter().rev() {
            if r.start < off && off <= r.end {
                off = r.start;
            }
        }
    } else {
        for r in ranges {
            if r.contains(&off) {
                off = r.end;
            }
        }
    }
    off
}

/// Does any byte of `lo..hi` lie outside the sorted hidden `ranges`?
fn shows_any(ranges: &[std::ops::Range<usize>], lo: usize, hi: usize) -> bool {
    let mut cursor = lo;
    for r in ranges {
        if cursor >= hi {
            return false;
        }
        if r.start > cursor {
            return true;
        }
        cursor = cursor.max(r.end);
    }
    cursor < hi
}

fn word_left_step(s: &mut Session, p: &Pos) -> Pos {
    match s.doc.para_at(p) {
        Some(para) if para.before_invisible_markers(p.off) > 0 => Pos { off: para.word_start(p.off), ..p.clone() },
        _ => to_neighbor(s, p, true, true),
    }
}

fn word_right_step(s: &mut Session, p: &Pos) -> Pos {
    match s.doc.para_at(p) {
        Some(para) if para.after_invisible_markers(p.off) < para.len() => Pos { off: para.word_end(p.off), ..p.clone() },
        _ => to_neighbor(s, p, false, true),
    }
}

fn para_up(s: &mut Session, p: &Pos) -> Pos {
    if p.off > 0 {
        return Pos { off: 0, ..p.clone() };
    }
    match s.doc.prev_para(p.story, &p.path) {
        Some(q) => Pos { story: p.story, path: q, off: 0 },
        None => p.clone(),
    }
}

fn para_down(s: &mut Session, p: &Pos) -> Pos {
    match s.doc.next_para(p.story, &p.path) {
        Some(q) => Pos { story: p.story, path: q, off: 0 },
        None => {
            let off = s.doc.para_at(p).map(|x| x.len()).unwrap_or(0);
            Pos { off, ..p.clone() }
        }
    }
}

/// Up (`dir` < 0) or Down: one line from the caret, keeping the column it came from (`goal_x`);
/// past the story's first or last line, to its start or end. With `extend` the selection grows.
fn vert(s: &mut Session, v: &Value, dir: i32) -> CmdResult {
    if let Some(t) = turn(s) {
        // Vertical text (#8986): Up/Down step along the line (top-to-bottom text runs down).
        return lr_along(s, v, (dir < 0) == (t == TextDirection::Down));
    }
    let ext = extend(v);
    let l = s.layout();
    let mut from = s.sel.focus.clone();
    if !ext && !s.sel.is_collapsed() {
        // Like Word, Up leaves a selection from its start and Down from its end. A selection that
        // ends at the start of a line doesn't cover that line, so Down goes to it.
        let (a, b) = s.sel.ordered();
        from = if dir < 0 {
            a
        } else if l.line_bounds(&b, s.page_hint).is_some_and(|(start, _)| start == b) {
            left(s, &b)
        } else {
            b
        };
        s.goal_x = None;
    }
    // A selection collapsed to one of its ends leaves from that end, not from a wrap point.
    let upstream = s.caret_upstream && from == s.sel.focus;
    let (to, up) = match l.vertical_affinity(&from, s.goal_x, dir, s.page_hint, upstream) {
        Some((p, gx, up)) => {
            s.goal_x = Some(gx);
            (p, up)
        }
        None => {
            // Top/bottom of the story: go to its start/end.
            let end = if dir < 0 { s.doc.start_of(from.story) } else { s.doc.end_of(from.story) };
            (shown_pos(s, &from, end, dir < 0), false)
        }
    };
    if let Some(c) = l.caret_on_affinity(&to, s.page_hint, up) {
        s.set_page_hint(c.page);
    }
    let gx = s.goal_x;
    s.caret_upstream = up;
    apply(s, to, ext);
    s.goal_x = gx;
    sel_result(s)
}

fn line(s: &mut Session, v: &Value, home: bool) -> CmdResult {
    let ext = extend(v);
    let from = line_from(s, ext, home);
    let l = s.layout();
    // The end-of-wrapped-line stop belongs to the caret itself, not to a selection's other end.
    let upstream = s.caret_upstream && from == s.sel.focus;
    let to = match l.line_bounds_affinity(&from, s.page_hint, upstream) {
        Some((a, b)) => {
            if home {
                a
            } else if ext {
                past_mark(s, b)
            } else {
                b
            }
        }
        None => from,
    };
    // End goes after a wrapped line's last character.
    s.caret_upstream = !home && l.at_wrap_end(&to, s.page_hint);
    s.goal_x = None;
    apply(s, to, ext);
    sel_result(s)
}

/// Where Home and End measure the line from, as in Word. With Shift, from the focus. Without
/// Shift a selection collapses: Home goes to the start of the line where the selection starts,
/// End to the end of the line where it ends. A selection end at a paragraph's start, after the
/// mark of the paragraph before (as after Shift+End, or Shift+Down from a line start), counts as
/// the end of that paragraph's last line: Shift+End leaves it, and Shift+Home and End go to that
/// line's start and end.
fn line_from(s: &Session, ext: bool, home: bool) -> Pos {
    let (start, end) = s.sel.ordered();
    if !ext && home {
        return start;
    }
    let forward = s.sel.anchor < s.sel.focus;
    if ext && !forward {
        return s.sel.focus.clone();
    }
    if start != end
        && end.off == 0
        && let Some(i) = end.path.last().checked_sub(1)
    {
        let prev = end.path.with_last(i);
        if let Some(p) = s.doc.para(end.story, &prev) {
            return Pos { story: end.story, path: prev, off: p.len() };
        }
    }
    end
}

/// Shift+End on a paragraph's last line takes in its mark, as in Word: the selection runs to the
/// start of the next paragraph in the same container. With none (the last paragraph of a story
/// or a cell, or a table next) it stops at the end of the text.
fn past_mark(s: &Session, end: Pos) -> Pos {
    let Some(i) = end.path.last().checked_add(1) else { return end };
    let next = end.path.with_last(i);
    match (s.doc.para(end.story, &end.path), s.doc.para(end.story, &next)) {
        (Some(p), Some(_)) if end.off == p.len() => Pos { story: end.story, path: next, off: 0 },
        _ => end,
    }
}

/// Page Up (`dir < 0`) / Page Down: the same place on the page before or after, or in the views
/// that are one long page, the line a printed page's text above or below.
fn page(s: &mut Session, v: &Value, dir: i32) -> CmdResult {
    let ext = extend(v);
    let l = s.layout();
    let from = s.sel.focus.clone();
    // Web Layout, Draft and Outline lay the document out as one long page (#5290).
    if !s.view.read_mode && matches!(s.view.mode, ViewMode::Web | ViewMode::Draft | ViewMode::Outline) {
        // A selection can end in text a collapsed outline heading hides: page from where it shows.
        let at = if l.caret_on(&from, s.page_hint).is_none() { super::outline::shown_pos(s, &from, false) } else { None };
        let at = at.unwrap_or_else(|| from.clone());
        let Some(c) = l.caret_on(&at, s.page_hint) else { return sel_result(s) };
        let page_h = l.pages.get(c.page).map_or(0.0, |p| p.h);
        let y = (c.top + 1.0 + dir as f32 * page_step(s, &at)).min(page_h).max(0.0);
        let to = l.line_toward(&at, s.page_hint, c.x, y, dir).unwrap_or(from);
        s.caret_upstream = false;
        apply(s, to, ext);
        return sel_result(s);
    }
    let Some(c) = l.caret_on_affinity(&from, s.page_hint, s.caret_upstream) else { return sel_result(s) };
    let np = if dir < 0 { c.page.saturating_sub(1) } else { (c.page + 1).min(l.pages.len().saturating_sub(1)) };
    // The caret's point is in its text's upright frame: in a turned text box too, so it is hit
    // as drawn straight.
    let upright = match from.story {
        StoryRef::Part(id) => Some(id),
        StoryRef::Body => None,
    };
    // On the first page Page Up goes to the story's start, on the last Page Down to its end, as
    // in Word (#8200).
    let (to, up) = if np == c.page {
        (if dir < 0 { s.doc.start_of(from.story) } else { s.doc.end_of(from.story) }, false)
    } else {
        l.hit_with_affinity(np, c.x, c.top + 1.0, from.story, upright).unwrap_or((from, false))
    };
    s.set_page_hint(np);
    s.caret_upstream = up;
    apply(s, to, ext);
    sel_result(s)
}

/// Top of Window (`bottom` false) / Bottom of Window: the start of the first line shown whole
/// below the window's top edge, or the end of the last one shown whole above its bottom edge. The
/// edge is `page` and `y` (points from that page's top); the document doesn't scroll.
fn window_edge(s: &mut Session, v: &Value, bottom: bool) -> CmdResult {
    let (Some(pg), Some(y)) = (p::u64(v, "page"), p::f32(v, "y")) else {
        return Err(CmdError::Params("`page` and `y` required".into()));
    };
    if !y.is_finite() {
        return Err(CmdError::Params("bad `y`".into()));
    }
    let ext = extend(v);
    let page = usize::try_from(pg).unwrap_or(usize::MAX);
    let story = s.sel.focus.story;
    let l = s.layout();
    let at = l.window_edge_line(page, y, story, bottom).ok_or_else(|| CmdError::Params("no text shown in the window".into()))?;
    let hint = l.caret_on(&at, page).map_or(page, |c| c.page);
    let (start, end) = l.line_bounds(&at, hint).unwrap_or_else(|| (at.clone(), at.clone()));
    s.page_hint = hint;
    s.goal_x = None;
    // Bottom of Window ends after a wrapped line's last character, as End does.
    s.caret_upstream = bottom && l.at_wrap_end(&end, hint);
    apply(s, if bottom { end } else { start }, ext);
    sel_result(s)
}

/// How far Page Up/Down move in the continuous views: the height of the text area of the
/// section `at` is in (the first section when `at` isn't in the body), at least an inch.
fn page_step(s: &Session, at: &Pos) -> f32 {
    let block = if at.story == StoryRef::Body { at.path.0.first().map_or(0, |&i| i as usize) } else { 0 };
    // The page as laid out: half the sheet under 2 pages per sheet and Book fold.
    let sections = s.doc.laid_out_sections();
    let sect = sections.iter().find(|(end, _)| *end >= block).or(sections.last()).map(|(_, p)| p);
    let body = sect.map_or(0.0, |p| p.page_h - p.margin_top.abs() - p.margin_bottom.abs());
    if body.is_finite() { body.max(72.0) } else { 72.0 }
}

fn set(s: &mut Session, v: &Value) -> CmdResult {
    let ext = extend(v);
    let (to, up) = if let Some(pv) = v.get("pos") {
        let pos = parse_pos(pv).ok_or_else(|| CmdError::Params("bad `pos`".into()))?;
        // A click at a wrapped line's end passes `upstream` to show the caret there.
        (pos, p::bool(v, "upstream").unwrap_or(false))
    } else if let (Some(pg), Some(x), Some(y)) = (p::u64(v, "page"), p::f32(v, "x"), p::f32(v, "y")) {
        let story = super::story_param(s, v);
        let l = s.layout();
        let page = usize::try_from(pg).unwrap_or(usize::MAX);
        s.set_page_hint(page);
        l.hit_affinity(page, x, y, story).ok_or_else(|| CmdError::Params("no text on that page".into()))?
    } else {
        return Err(CmdError::Params("`pos` or `page`/`x`/`y` required".into()));
    };
    let to = s.doc.clamp(&to);
    s.goal_x = None;
    s.caret_upstream = up;
    apply(s, to, ext);
    sel_result(s)
}

/// The bottom of the last body line on `page`, or the top of its body when it has none.
fn last_body_line_bottom(page: &wordcraft_layout::Page) -> f32 {
    page_lines(page, StoryRef::Body).into_iter().map(|ln| ln.bottom).fold(page.body.y, f32::max)
}

/// Click and Type: a double-click in empty page space below the last line adds the paragraphs
/// needed to reach it, in the document's Click and Type style, then puts the caret at the
/// clicked point. A click anywhere else only moves the caret.
fn click_and_type(s: &mut Session, v: &Value) -> CmdResult {
    let Some(page) = p::u64(v, "page") else { return Err(CmdError::Params("`page` is required".into())) };
    let page = usize::try_from(page).map_err(|_| CmdError::Params("`page` is too large".into()))?;
    let (Some(x), Some(y)) = (p::f32(v, "x"), p::f32(v, "y")) else {
        return Err(CmdError::Params("`x` and `y` are required".into()));
    };
    if !matches!(s.view.mode, ViewMode::Print | ViewMode::Web) {
        return Err(CmdError::Disabled("Click and Type is only available in Print and Web Layout".into()));
    }
    let l = s.layout();
    let Some(pg) = l.pages.get(page) else { return Err(CmdError::Params(format!("no page {}", page.saturating_add(1)))) };
    let body = pg.body;
    let in_body = x >= body.x && x <= body.right() && y >= body.y && y <= body.bottom();
    let on_line = page_lines(pg, StoryRef::Body).iter().any(|ln| y >= ln.top && y <= ln.bottom);
    let last_page = page == l.pages.len().saturating_sub(1);
    let original_body = s.doc.body.len();
    if in_body && !on_line && last_page && l.cell_at(page, x, y).is_none() && y > last_body_line_bottom(pg) {
        // Add one paragraph at a time until the last line reaches the click, laying out after
        // each one: an inline picture or a large Title line can be much taller than the empty
        // Click and Type paragraphs that follow it, so one estimate cannot place the caret.
        for _ in 0..MAX_CLICK_AND_TYPE_PARAGRAPHS {
            let l = s.layout();
            let Some(pg) = l.pages.get(page) else { break };
            if l.pages.len().saturating_sub(1) != page || l.cell_at(page, x, y).is_some() || y <= last_body_line_bottom(pg) {
                break;
            }
            super::text::append_paragraphs(s, 1)?;
            // A new revision, not a fresh layout: the cached paragraphs above stay.
            s.touch();
        }
    }
    let l = s.layout();
    let Some(mut pos) = l.hit(page, x, y, StoryRef::Body) else { return Err(CmdError::Params("no text on that page".into())) };
    // The last empty paragraph can spill onto a following page. Word's Click and Type ends at
    // the line clicked: drop the added empty paragraphs after that line.
    if pos.story == StoryRef::Body
        && let [caret_block] = pos.path.0.as_slice()
    {
        let caret_block = *caret_block as usize;
        let mut trimmed = false;
        while s.doc.body.len() > caret_block.saturating_add(1) {
            let last = s.doc.body.len().saturating_sub(1);
            let removable =
                last >= original_body && s.doc.body.get(last).and_then(|b| b.as_para()).is_some_and(|p| p.text.is_empty() && p.objects.is_empty());
            if !removable {
                break;
            }
            s.doc.remove_block(StoryRef::Body, &Path::top(last))?;
            trimmed = true;
        }
        if trimmed {
            s.touch();
            let l = s.layout();
            pos = l.hit(page, x, y, StoryRef::Body).ok_or_else(|| CmdError::Params("no text on that page".into()))?;
        }
    }
    let pages = s.layout().pages.len();
    s.page_hint = page.min(pages.saturating_sub(1));
    s.goal_x = None;
    s.caret_upstream = false;
    s.sel = Selection::caret(pos);
    sel_result(s)
}

fn select_all(s: &mut Session, v: &Value) -> CmdResult {
    s.caret_upstream = false;
    if s.selects_whole_story() {
        s.column = None;
        s.column_mode = false;
        return sel_result(s);
    }
    if !p::bool(v, "whole").unwrap_or(true)
        && let Some(r) = super::table::grow_select_all(s)
    {
        return r;
    }
    let st = s.sel.focus.story;
    s.sel = Selection { anchor: s.doc.start_of(st), focus: s.doc.end_of(st) };
    s.pending = None;
    s.column = None;
    s.column_mode = false;
    sel_result(s)
}

fn select_range(s: &mut Session, v: &Value) -> CmdResult {
    let a = v.get("anchor").and_then(parse_pos).ok_or_else(|| CmdError::Params("bad `anchor`".into()))?;
    let b = v.get("focus").and_then(parse_pos).ok_or_else(|| CmdError::Params("bad `focus`".into()))?;
    s.sel = Selection { anchor: s.doc.clamp(&a), focus: s.doc.clamp(&b) };
    s.pending = None;
    s.caret_upstream = false;
    sel_result(s)
}

/// A unit a selection grows by: what a double-click (word), Ctrl/⌘+click (sentence) or
/// triple-click (paragraph) selects, and what dragging after it extends by. A click in the
/// selection bar (the left margin) selects a line; triple-click there the whole document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Word,
    Sentence,
    Line,
    Paragraph,
    Document,
}

impl Unit {
    pub fn parse(s: &str) -> Option<Unit> {
        match s {
            "word" => Some(Unit::Word),
            "sentence" => Some(Unit::Sentence),
            "line" => Some(Unit::Line),
            "paragraph" => Some(Unit::Paragraph),
            "document" => Some(Unit::Document),
            _ => None,
        }
    }
}

/// The word, sentence, line, paragraph or story around `at`, as (start, end). A paragraph
/// includes its mark (it ends at the start of the next paragraph in the same container, when
/// there is one), and so does its last line.
pub fn unit_range(s: &mut Session, at: &Pos, unit: Unit) -> (Pos, Pos) {
    let Some(p) = s.doc.para_at(at) else { return (at.clone(), at.clone()) };
    let len = p.len();
    let mark_end = |s: &Session| match s.doc.next_para(at.story, &at.path) {
        Some(q) if q.parent() == at.path.parent() => Pos { story: at.story, path: q, off: 0 },
        _ => Pos { off: len, ..at.clone() },
    };
    let (a, b) = match unit {
        Unit::Word => p.word_at(at.off),
        Unit::Sentence => p.sentence_at(at.off),
        Unit::Paragraph => return (Pos { off: 0, ..at.clone() }, mark_end(s)),
        Unit::Document => return (s.doc.start_of(at.story), s.doc.end_of(at.story)),
        Unit::Line => {
            let hint = s.page_hint;
            return match s.layout().line_span(at, hint) {
                Some((a, _, true)) => (a, mark_end(s)),
                Some((a, b, false)) => (a, b),
                None => (at.clone(), at.clone()),
            };
        }
    };
    (Pos { off: a, ..at.clone() }, Pos { off: b, ..at.clone() })
}

fn select_unit(s: &mut Session, unit: Unit) -> CmdResult {
    s.caret_upstream = false;
    let f = s.sel.focus.clone();
    if s.doc.para_at(&f).is_some() {
        let (a, b) = unit_range(s, &f, unit);
        s.sel = Selection { anchor: a, focus: b };
        s.pending = None;
    }
    sel_result(s)
}

fn select_word(s: &mut Session, _: &Value) -> CmdResult {
    select_unit(s, Unit::Word)
}

fn select_sentence(s: &mut Session, _: &Value) -> CmdResult {
    select_unit(s, Unit::Sentence)
}

/// A triple-click (`cell: true`) on the last paragraph of a table cell selects the cell (Word
/// takes its end mark too, which shades it), so its borders then move on their own
/// (`table.resizeDrag`). Without `cell` (the ribbon's Select Paragraph) only the paragraph is selected.
fn select_paragraph(s: &mut Session, v: &Value) -> CmdResult {
    let r = select_unit(s, Unit::Paragraph);
    if v.get("cell").and_then(Value::as_bool) != Some(true) {
        return r;
    }
    let (a, b) = (s.sel.anchor.clone(), s.sel.focus.clone());
    let n = a.path.0.len();
    if a.story == b.story
        && a.path.0.len() == b.path.0.len()
        && let Some(tp) = a.path.0.get(..n.saturating_sub(3))
        && !tp.is_empty()
        && a.path.0.get(..n.saturating_sub(1)) == b.path.0.get(..n.saturating_sub(1))
        && let (Some(&row), Some(&cell)) = (a.path.0.get(n.saturating_sub(3)), a.path.0.get(n.saturating_sub(2)))
    {
        let tp = wordcraft_doc::Path(tp.to_vec());
        let (row, cell) = (row as usize, cell as usize);
        let last = s.doc.table(a.story, &tp).and_then(|t| t.rows.get(row)?.cells.get(cell)).map(|c| c.blocks.len().saturating_sub(1));
        let only = last.is_some_and(|l| a.path.0.last().is_some_and(|&i| i as usize == l));
        let grid = s.doc.table(a.story, &tp).map(|t| super::table::grid_cols(t, row, cell));
        if let (true, Some(cols)) = (only, grid) {
            return super::table::select_range(s, a.story, &tp, (row, row), cols);
        }
    }
    r
}

/// A click in the selection bar (#856): the whole line at `pos` (default: the caret's), its
/// trailing spaces and, on a paragraph's last line, the paragraph mark.
fn select_line(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(pos) = v.get("pos").and_then(parse_pos) {
        s.sel = Selection::caret(s.doc.clamp(&pos));
    }
    select_unit(s, Unit::Line)
}

/// Drag after a double-click (words), triple-click (paragraphs) or Ctrl/⌘+click (sentences):
/// the selection keeps the unit first selected (`start`..`end`) and grows by whole units to
/// the one under `pos`. Dragging forward anchors at the unit's start; dragging back before it
/// anchors at its end, as in Word.
fn drag_unit(s: &mut Session, v: &Value) -> CmdResult {
    let unit = p::str(v, "unit")
        .and_then(Unit::parse)
        .ok_or_else(|| CmdError::Params("`unit` must be word, sentence, line, paragraph or document".into()))?;
    let get = |k: &str| v.get(k).and_then(parse_pos).ok_or_else(|| CmdError::Params(format!("bad `{k}`")));
    let (at, start, end) = (s.doc.clamp(&get("pos")?), s.doc.clamp(&get("start")?), s.doc.clamp(&get("end")?));
    let (start, end) = if start <= end { (start, end) } else { (end, start) };
    // Only within one story (the pointer over another story keeps the selection).
    if at.story != start.story || end.story != start.story {
        return sel_result(s);
    }
    let (us, ue) = unit_range(s, &at, unit);
    s.caret_upstream = false;
    s.sel = if unit == Unit::Document {
        Selection { anchor: us, focus: ue }
    } else if at >= start {
        Selection { focus: ue.max(end.clone()), anchor: start }
    } else {
        Selection { focus: us.min(start), anchor: end }
    };
    s.goal_x = None;
    s.pending = None;
    sel_result(s)
}

/// The selection a plain (single-click) mouse drag from `press` to `at` makes, with File ›
/// Options › Advanced's two selection switches applied as in Word:
/// - "When selecting, automatically select entire word" (`auto_word_selection`): once the pointer
///   leaves the word the drag began in, the selection takes whole words (the same words, with
///   their trailing spaces, as `select.word`): from the start of that word to the end of the word
///   under the pointer, or, dragging back, from its end to the start of the word under the pointer.
/// - "Use smart paragraph selection" (`smart_paragraph_selection`): a selection that runs to the
///   end of a paragraph whose text it covers from the start takes that paragraph's mark too, when
///   another paragraph follows in the same container.
///
/// Off, and across stories, the selection runs from `press` to `at`.
pub fn plain_drag_selection(s: &mut Session, press: &Pos, at: &Pos) -> Selection {
    let raw = Selection { anchor: press.clone(), focus: at.clone() };
    if press.story != at.story || s.doc.para_at(press).is_none() || s.doc.para_at(at).is_none() {
        return raw;
    }
    let mut sel = raw;
    if s.prefs.auto_word_selection {
        let (ws, we) = unit_range(s, press, Unit::Word);
        if *at > we {
            let (_, e) = unit_range(s, at, Unit::Word);
            sel = Selection { anchor: ws, focus: e.max(at.clone()) };
        } else if *at < ws {
            let (b, _) = unit_range(s, at, Unit::Word);
            sel = Selection { anchor: we, focus: b.min(at.clone()) };
        }
    }
    if s.prefs.smart_paragraph_selection {
        let forward = sel.anchor <= sel.focus;
        let (a, b) = sel.ordered();
        let at_para_end = s.doc.para_at(&b).is_some_and(|p| b.off >= p.len());
        if a != b && a.story == b.story && at_para_end && (a.off == 0 || a.path != b.path) {
            let (_, mark) = unit_range(s, &b, Unit::Paragraph);
            let end = mark.max(b);
            sel = if forward { Selection { anchor: a, focus: end } } else { Selection { anchor: end, focus: a } };
        }
    }
    sel
}

/// Select the n-th occurrence of `text` (agents: "select the word X") in the searched stories'
/// document order - the order `edit.find` reports with no `story` selector (#3270), so an
/// occurrence number is the same on either side. A `story` parameter searches only that story.
fn select_text(s: &mut Session, v: &Value) -> CmdResult {
    let needle = p::req_str(v, "text")?;
    let n = p::u64(v, "occurrence").unwrap_or(1).max(1);
    if needle.is_empty() {
        return Err(CmdError::Params("`text` is empty".into()));
    }
    // The document order of a two-story reach is the body's run first ([`Pos`] orders Body
    // before any part), so each story's own match count splits the rank. No per-match data is
    // collected here: every match is two positions and two path clones, and a frequent needle
    // (a space, a single letter) is only cheap when barely scanned.
    let mut rank = n;
    for story in crate::cmd::edit::reach_stories(s, v).into_iter().rev() {
        let (sel, count) = select_nth_in_story(s, needle, rank, story)?;
        if let Some(sel) = sel {
            s.sel = sel;
            // Formatting picked for the old caret must not carry over to this selection.
            s.pending = None;
            s.caret_upstream = false;
            return sel_result(s);
        }
        rank = rank.saturating_sub(count);
    }
    Err(CmdError::Failed(format!("`{needle}` not found")))
}

/// The n-th match of `needle` in one story, selected when it exists. With fewer than `n`
/// matches here, `Ok((None, count))` carries that count over: the caller reduces the rank
/// across stories in document order.
fn select_nth_in_story(s: &Session, needle: &str, n: u64, story: StoryRef) -> Result<(Option<Selection>, u64), CmdError> {
    let mut count: u64 = 0;
    for path in s.doc.para_paths(story) {
        let Some(p) = s.doc.para(story, &path) else { continue };
        for (start, end) in super::find_pattern::canonical_match_ranges(&p.text, needle) {
            count += 1;
            if count == n {
                let anchor = Pos { story, path: path.clone(), off: start };
                let focus = Pos { story, path, off: end };
                return Ok((Some(Selection { anchor, focus }), count));
            }
        }
    }
    Ok((None, count))
}

/// How many F8 growths Shrink Selection (Shift+F8) can step back through.
pub(crate) const EXTEND_HISTORY: usize = 8;

const EXTEND_STATUS: &str = "Extend Selection: arrow keys extend, Esc ends";

impl Session {
    /// Extend mode (F8) is on: caret movement extends the selection.
    pub fn extend_mode_on(&self) -> bool {
        self.extend_mode
    }
}

/// Turn extend mode (F8) off and forget its growth history; the selection stays.
pub(crate) fn extend_mode_off(s: &mut Session) {
    if s.extend_mode && s.status == EXTEND_STATUS {
        s.status.clear();
    }
    s.extend_mode = false;
    s.extend_history.clear();
}

/// Extend mode around another command (called by `Session::run` for every command): an edit
/// ends the mode, any other caret movement or selection forgets the F8 history, and while the
/// mode is on caret movement extends, so the returned params carry `"extend": true`.
pub(crate) fn extend_mode_params(s: &mut Session, id: &str, mutates: bool, v: &Value) -> Option<Value> {
    if matches!(id, "select.extend" | "select.extendOff" | "select.shrink") {
        return None;
    }
    if mutates && !id.starts_with("format.") && !id.starts_with("para.") {
        extend_mode_off(s);
        return None;
    }
    if id.starts_with("caret.") || id.starts_with("select.") {
        s.extend_history.clear();
    }
    if !s.extend_mode || !id.starts_with("caret.") || id == "caret.set" {
        return None;
    }
    let mut params = v.clone();
    match params.as_object_mut() {
        Some(o) => {
            o.insert("extend".into(), Value::Bool(true));
        }
        None => params = serde_json::json!({"extend": true}),
    }
    Some(params)
}

/// Extend Selection (F8). The first press turns extend mode on (growing at once only when text
/// is already selected); each further press grows the selection one step: word, sentence,
/// paragraph, section (when there are several), document.
pub(crate) fn extend_selection(s: &mut Session, v: &Value) -> CmdResult {
    if p::bool(v, "on") == Some(false) {
        extend_mode_off(s);
        return sel_result(s);
    }
    let was_on = s.extend_mode;
    s.extend_mode = true;
    s.status = EXTEND_STATUS.into();
    if !was_on && s.sel.is_collapsed() {
        return sel_result(s);
    }
    let before = s.sel.clone();
    let (a, b) = s.sel.ordered();
    let para_len = s.doc.para_at(&a).map(|x| x.len()).unwrap_or(0);
    if a == b {
        select_unit(s, Unit::Word)?;
    } else if a.path == b.path && (a.off > 0 || b.off < para_len) {
        let unit = if s.doc.para_at(&a).map(|x| x.sentence_at(a.off)) == Some((a.off, b.off)) { Unit::Paragraph } else { Unit::Sentence };
        select_unit(s, unit)?;
    } else if let Some((sa, sb)) = section_range(s, &a).filter(|(sa, sb)| *sa <= a && b <= *sb && (sa, sb) != (&a, &b)) {
        s.sel = Selection { anchor: sa, focus: sb };
    } else {
        select_all(s, &serde_json::json!({"whole": true}))?;
    }
    if s.sel != before {
        s.extend_history.push(before);
        let over = s.extend_history.len().saturating_sub(EXTEND_HISTORY);
        s.extend_history.drain(..over);
    }
    sel_result(s)
}

/// The body section around top-level (not table) position `at`, section break included, when
/// the document has more than one section.
fn section_range(s: &Session, at: &Pos) -> Option<(Pos, Pos)> {
    if at.story != StoryRef::Body || at.path.depth() > 0 {
        return None;
    }
    let ends: Vec<usize> = s.doc.sections().iter().map(|(e, _)| *e).collect();
    if ends.len() < 2 {
        return None;
    }
    let block = *at.path.0.first()? as usize;
    let i = ends.iter().position(|e| block <= *e)?;
    let first = match i.checked_sub(1) {
        Some(j) => ends.get(j)?.saturating_add(1),
        None => 0,
    };
    let last = *ends.get(i)?;
    let paths = s.doc.para_paths(StoryRef::Body);
    let top = |p: &wordcraft_doc::Path| p.0.first().map(|&b| b as usize);
    let start = paths.iter().find(|p| top(p) == Some(first))?;
    let end = match paths.iter().find(|p| top(p).is_some_and(|b| b > last)) {
        Some(next) => Pos { story: StoryRef::Body, path: next.clone(), off: 0 },
        None => s.doc.end_of(StoryRef::Body),
    };
    Some((Pos { story: StoryRef::Body, path: start.clone(), off: 0 }, end))
}

/// Shrink Selection (Shift+F8): back to the selection before the last F8 growth.
pub(crate) fn shrink_selection(s: &mut Session, _: &Value) -> CmdResult {
    if let Some(prev) = s.extend_history.pop() {
        s.sel = prev;
    }
    sel_result(s)
}

#[cfg(test)]
mod extend_tests {
    use serde_json::json;
    use wordcraft_doc::{Document, StoryRef};

    use crate::Session;

    #[test]
    fn f8_selects_the_caret_s_section_before_the_document() {
        let mut s = Session::new(Document::from_text("One two. Five.\nSix.\nThree four."));
        s.run("caret.docStart", &json!({})).unwrap();
        s.run("caret.down", &json!({})).unwrap();
        s.run("caret.end", &json!({})).unwrap();
        s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
        assert_eq!(s.doc.sections().len(), 2);
        s.run("caret.docStart", &json!({})).unwrap();
        for _ in 0..5 {
            s.run("select.extend", &json!({})).unwrap();
        }
        let text = s.selected_text();
        assert!(text.starts_with("One two. Five.") && text.contains("Six."), "{text:?}");
        assert!(!text.contains("Three"), "only the first section: {text:?}");
        s.run("select.extend", &json!({})).unwrap();
        let (a, b) = s.sel.ordered();
        assert_eq!((a, b), (s.doc.start_of(StoryRef::Body), s.doc.end_of(StoryRef::Body)));
        s.run("select.shrink", &json!({})).unwrap();
        assert!(!s.selected_text().contains("Three"), "Shift+F8 goes back to the section");
    }

    #[test]
    fn typing_ends_extend_mode_and_its_history() {
        let mut s = Session::new(Document::from_text("One two."));
        s.run("caret.docStart", &json!({})).unwrap();
        s.run("select.extend", &json!({})).unwrap();
        s.run("select.extend", &json!({})).unwrap();
        assert!(s.extend_mode);
        s.run("text.insert", &json!({"text": "x"})).unwrap();
        assert!(!s.extend_mode);
        assert!(s.extend_history.is_empty());
        s.run("caret.right", &json!({})).unwrap();
        assert!(s.sel.is_collapsed(), "the arrows move the caret again");
    }
}
