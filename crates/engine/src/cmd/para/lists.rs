use super::format::fmt;
use super::{CmdError, CmdResult, LineSpacing, ListKind, NumRef, ParaProps, Pos, Session, Style, StyleKind, Value, json, p, sel_result};
use std::collections::HashMap;
use std::sync::Arc;
use wordcraft_doc::Path;
use wordcraft_doc::numbering::Counters;
use wordcraft_doc::section::NumFormat;

/// Toggle lists using effective paragraph numbering; an explicit off request removes numbering.
pub(super) fn list(s: &mut Session, v: &Value, default: ListKind) -> CmdResult {
    let kind = p::str(v, "kind").and_then(ListKind::parse).unwrap_or(default);
    let off = p::bool(v, "off").unwrap_or(false);
    let a = s.sel.ordered().0;
    // Toggle: if every selected paragraph already has this kind of list, remove it.
    let current: Vec<Option<NumRef>> = crate::cmd::selected_paths(s)
        .iter()
        .map(|p| s.doc.para(a.story, p).and_then(|x| s.doc.styles.resolve_para(&x.props).numbering).filter(|n| n.num != 0))
        .collect();
    let same_kind = |n: &NumRef| {
        let want = wordcraft_doc::numbering::levels_for(kind);
        // Is the list's level `i` (with this list's own overrides) the preset's level `i`?
        let level_is = |i: u8, with_text: bool| match (s.doc.numbering.level(n.num, i), want.get(usize::from(i))) {
            (Some(l), Some(w)) => {
                (w.format == wordcraft_doc::section::NumFormat::Bullet) == (l.format == wordcraft_doc::section::NumFormat::Bullet)
                    // A named preset is the same one only in its number style and text: "1." and "A." are
                    // both `%1.`, so picking one over the other changes the list, not switches it off (#4281).
                    && (!with_text || (w.text == l.text && w.format == l.format))
            }
            _ => false,
        };
        let named = p::str(v, "kind").is_some();
        // A named preset is told by its first level as well as the paragraph's own, as deeper levels of
        // two presets can look alike; unless the list starts with the other kind of marker (a bullet
        // above numbers, or the reverse), where the paragraph's own level decides.
        let is_bullet = |i: u8| s.doc.numbering.level(n.num, i).map(|l| l.format == wordcraft_doc::section::NumFormat::Bullet);
        let one_kind_throughout = is_bullet(0) == is_bullet(n.level);
        level_is(n.level, named) && (!named || !one_kind_throughout || level_is(0, true))
    };
    let remove = off || (!current.is_empty() && current.iter().all(|n| n.as_ref().is_some_and(same_kind)));
    if remove {
        let keep_list_style = s.doc.styles.resolve_para(&ParaProps { style: Some("ListParagraph".into()), ..Default::default() }).numbering.is_some();
        return fmt(s, &|p| {
            p.numbering = Some(NumRef { num: 0, level: 0 });
            p.indent_left = None;
            p.indent_first = None;
            p.indent_left_chars = None;
            p.indent_first_chars = None;
            if p.style.as_deref() == Some("ListParagraph") && !keep_list_style {
                p.style = None;
            }
        });
    }
    // Continue the nearest list above if it has the same kind, past unnumbered paragraphs in
    // between (Word: 1., a paragraph, then Numbering gives 2.); else a new list. A heading
    // numbered by its style counts as the nearest list. The paragraph right above continues
    // whatever numbered list it is in; across a gap the list must look like `kind` (1. 2. 3.
    // for the plain button), so a) b) further up isn't picked up by it.
    let prev = s.doc.prev_para(a.story, &a.path);
    let nearest = s.doc.para_paths(a.story).into_iter().rev().filter(|q| *q < a.path).find_map(|q| {
        let x = s.doc.para(a.story, &q)?;
        let n = x.props.numbering.or_else(|| s.doc.styles.resolve_para(&x.props).numbering).filter(|n| n.num != 0)?;
        Some((q, n, x.props.numbering.is_some()))
    });
    let looks_like_kind = |n: &NumRef| {
        let want = wordcraft_doc::numbering::levels_for(kind);
        s.doc.numbering.level(n.num, 0).zip(want.first()).is_some_and(|(l, w)| l.format == w.format && l.text == w.text)
    };
    let prev_num = nearest
        .filter(|(_, _, direct)| *direct)
        .map(|(q, n, _)| (q, NumRef { level: 0, ..n }))
        .filter(|(q, n)| same_kind(n) && (Some(q) == prev.as_ref() || looks_like_kind(n)))
        .map(|(_, n)| n);
    let num = match prev_num {
        Some(n) => n.num,
        None => match kind {
            ListKind::Bullet | ListKind::BulletChar(_) => match s.doc.numbering.find_kind(kind) {
                Some(n) => n,
                None => Arc::make_mut(&mut s.doc.numbering).try_add_list(kind)?,
            },
            _ => Arc::make_mut(&mut s.doc.numbering).try_add_list(kind)?,
        },
    };
    let normal_for_lists = s.prefs.normal_style_for_lists;
    fmt(s, &|p| {
        let level = p.numbering.filter(|n| n.num != 0).map(|n| n.level).unwrap_or(0);
        p.numbering = Some(NumRef { num, level });
        p.indent_left = None;
        p.indent_first = None;
        p.indent_left_chars = None;
        p.indent_first_chars = None;
        p.style = crate::cmd::lists::list_style_for(normal_for_lists, p.style.as_deref());
    })?;
    strip_typed_labels(s);
    sel_result(s)
}

/// A list label typed at a paragraph's start: how many bytes of the paragraph it takes (any
/// leading spaces or tabs, the label, and the spaces or tabs after it) and what it spells (`1.`,
/// `a)`, `1.2.3.`).
fn typed_label(text: &str) -> Option<(usize, &str)> {
    let rest = text.trim_start_matches([' ', '\t']);
    let start = text.len().checked_sub(rest.len())?;
    let mut end = 0usize;
    let mut closed = false;
    for c in rest.chars() {
        match c {
            c if c.is_ascii_alphanumeric() => end = end.saturating_add(1),
            '.' => {
                end = end.saturating_add(1);
                closed = true;
            }
            ')' => {
                end = end.saturating_add(1);
                closed = true;
                break;
            }
            _ => break,
        }
    }
    // Letters or digits closed by "." or ")", then a space or tab and some text: a paragraph
    // holding only its label, or `1.Foo`, keeps its text as in Word.
    if end == 0 || !closed {
        return None;
    }
    let after = rest.get(end..)?;
    let text_after = after.trim_start_matches([' ', '\t']);
    if text_after.len() == after.len() || text_after.is_empty() {
        return None;
    }
    let taken = start.saturating_add(end).saturating_add(after.len().saturating_sub(text_after.len()));
    Some((taken, rest.get(..end)?))
}

/// After Numbering, remove the label a paragraph already starts with when the list gives that
/// paragraph the same label, as Word does: `1. alpha` becomes a numbered `alpha`, not
/// `1. 1. alpha`. A label the list does not give (`5.` where the list says `2.`) stays as text,
/// and bulleted lists never remove anything.
fn strip_typed_labels(s: &mut Session) {
    let story = s.sel.focus.story;
    let typed: Vec<(Path, usize, String)> = crate::cmd::selected_paths(s)
        .into_iter()
        .filter_map(|path| {
            let (len, label) = typed_label(&s.doc.para(story, &path)?.text)?;
            let label = label.to_lowercase();
            Some((path, len, label))
        })
        .collect();
    if typed.is_empty() {
        return;
    }
    // Each paragraph's list label, counted in document order as the page draws it.
    let mut counters = Counters::default();
    let mut labels: HashMap<Path, String> = HashMap::new();
    for path in s.doc.para_paths(story) {
        let Some(p) = s.doc.para(story, &path) else { continue };
        let n = p.props.numbering.or_else(|| s.doc.styles.resolve_para(&p.props).numbering).filter(|n| n.num != 0);
        if let Some(n) = n
            && let Some((label, level)) = counters.next_label(&s.doc.numbering, n.num, n.level)
            && level.format != NumFormat::Bullet
        {
            labels.insert(path, label.to_lowercase());
        }
    }
    // Through the ordinary deletion, so Track Changes marks it and locked controls refuse it.
    let saved = s.sel.clone();
    let mut shifts: Vec<(Path, usize)> = Vec::new();
    for (path, len, label) in typed {
        if labels.get(&path) != Some(&label) {
            continue;
        }
        let before = s.doc.para(story, &path).map_or(0, |p| p.text.len());
        s.sel = crate::Selection { anchor: Pos { story, path: path.clone(), off: 0 }, focus: Pos { story, path: path.clone(), off: len } };
        // A refused deletion keeps the label as text; the list itself is already applied.
        let _ = crate::cmd::delete_selection_effect(s);
        let removed = before.saturating_sub(s.doc.para(story, &path).map_or(0, |p| p.text.len()));
        if removed > 0 {
            shifts.push((path, removed));
        }
    }
    // The caller's caret and selection move with the text that is left.
    s.sel = saved;
    for pos in [&mut s.sel.anchor, &mut s.sel.focus] {
        if let Some((_, removed)) = shifts.iter().find(|(path, _)| *path == pos.path) {
            pos.off = pos.off.saturating_sub(*removed);
        }
    }
    s.clamp_selection();
}

pub(super) fn restart_numbering(s: &mut Session, _: &Value) -> CmdResult {
    restart_at(s, None)
}

/// Restart the caret's list here, its level at `value` (`None`: the level's own start). This
/// paragraph and every later one of the same list move to the new instance, past paragraphs in
/// between, so the rest of the list counts on from here.
pub(crate) fn restart_at(s: &mut Session, value: Option<u32>) -> CmdResult {
    let f = s.sel.focus.clone();
    let Some(n) = s.doc.para_at(&f).and_then(|p| p.props.numbering).filter(|n| n.num != 0) else {
        return Err(CmdError::Failed("not in a numbered list".into()));
    };
    let effective = |s: &Session, path: &wordcraft_doc::Path| {
        let x = s.doc.para(f.story, path)?;
        x.props.numbering.or_else(|| s.doc.styles.resolve_para(&x.props).numbering).filter(|n| n.num != 0)
    };
    // The deepest level of this list (any instance: they share counters) used above the caret;
    // every level down to it has started counting.
    let abs = s.doc.numbering.abstract_of(n.num).map(|a| a.id);
    let paths = s.doc.para_paths(f.story);
    let deepest_above = paths
        .iter()
        .filter(|q| **q < f.path)
        .filter_map(|q| effective(s, q))
        .filter(|x| s.doc.numbering.abstract_of(x.num).map(|a| a.id) == abs)
        .map(|x| x.level)
        .max();
    let old_starts = s.doc.numbering.num(n.num).map(|x| x.start_overrides.clone()).unwrap_or_default();
    let new = Arc::make_mut(&mut s.doc.numbering).restart(n.num).ok_or_else(|| CmdError::Failed("bad list".into()))?;
    if let Some(num) = Arc::make_mut(&mut s.doc.numbering).nums.iter_mut().find(|x| x.id == new) {
        // Only this level and the ones below start again: a level above that is already counting
        // counts on (1., 2., a., then 3.); one that isn't keeps the start it had, old list's
        // override included, for this item to begin.
        num.start_overrides.retain(|(l, _)| *l >= n.level || deepest_above.is_none_or(|d| *l > d));
        for (l, start) in num.start_overrides.iter_mut().filter(|(l, _)| *l < n.level) {
            if let Some((_, old)) = old_starts.iter().find(|(k, _)| k == l) {
                *start = *old;
            }
        }
        if let Some(value) = value {
            num.start_overrides.retain(|(l, _)| *l != n.level);
            num.start_overrides.push((n.level, value));
        }
    }
    // Items numbered by their style move too, given the new instance as their own numbering.
    for path in paths.into_iter().filter(|p| *p >= f.path) {
        let Some(x) = effective(s, &path).filter(|x| x.num == n.num) else { continue };
        let para = s.doc.para_mut(f.story, &path)?;
        para.props.numbering = Some(NumRef { num: new, level: x.level });
        para.touch();
    }
    sel_result(s)
}

/// Continue Numbering (#5361): the numbered list at the caret goes on from the nearest numbered
/// list before it in the same story, as Word's Continue Numbering does. Every paragraph of the
/// caret's list after that earlier list takes the earlier list's numbering, so its numbers carry
/// on (3, 4… after 1, 2) instead of starting again.
pub(super) fn continue_numbering(s: &mut Session, _: &Value) -> CmdResult {
    let story = s.sel.focus.story;
    let paths = s.doc.para_paths(story);
    let nums: Vec<_> = paths.iter().map(|p| s.doc.para(story, p).and_then(|x| x.props.numbering)).collect();
    let here = paths.iter().position(|p| *p == s.sel.focus.path);
    let (current, earlier, after) =
        here.and_then(|i| continuation(s, &nums, i)).ok_or_else(|| CmdError::Failed("no earlier numbered list to continue".into()))?;
    for path in paths.iter().skip(after.saturating_add(1)) {
        let para = s.doc.para_mut(story, path)?;
        if let Some(x) = para.props.numbering.filter(|x| x.num == current) {
            para.props.numbering = Some(NumRef { num: earlier, level: x.level });
            para.touch();
        }
    }
    sel_result(s)
}

/// Why Continue Numbering is unavailable at the caret, or `None` when it can run. Menus ask this
/// every frame they are open, so it reads the story's numbering in one walk without building
/// paragraph paths.
pub(super) fn continue_numbering_enabled(s: &Session) -> Option<&'static str> {
    const WHY: &str = "no earlier numbered list to continue";
    let f = &s.sel.focus;
    // Most paragraphs aren't in a numbered list: answer those without walking the story.
    if !s.doc.para_at(f).and_then(|p| p.props.numbering).is_some_and(|n| is_numbered(s, &n)) {
        return Some(WHY);
    }
    let Some(blocks) = s.doc.story(f.story) else { return Some(WHY) };
    let mut nums = Vec::new();
    let mut here = None;
    story_numbering(blocks, &mut Vec::new(), &f.path.0, 0, &mut nums, &mut here);
    match here.and_then(|i| continuation(s, &nums, i)) {
        Some(_) => None,
        None => Some(WHY),
    }
}

/// Whether list `n` is numbered at its level (a bullet, or no such list, isn't).
fn is_numbered(s: &Session, n: &NumRef) -> bool {
    n.num != 0 && s.doc.numbering.level(n.num, n.level).is_some_and(|l| l.format != wordcraft_doc::section::NumFormat::Bullet)
}

/// The direct numbering of every paragraph of `blocks` in document order, tables included, as
/// [`wordcraft_doc::Document::para_paths`] lists them (to the same nesting depth), and in `here`
/// the index of the paragraph at path `at`.
fn story_numbering(
    blocks: &wordcraft_doc::Blocks,
    prefix: &mut Vec<u32>,
    at: &[u32],
    depth: usize,
    out: &mut Vec<Option<NumRef>>,
    here: &mut Option<usize>,
) {
    /// The paragraph walk's table nesting bound (`wordcraft_doc`'s `PARA_WALK_DEPTH`).
    const DEPTH: usize = 16;
    if depth > DEPTH {
        return;
    }
    for (i, b) in blocks.iter().enumerate() {
        prefix.push(u32::try_from(i).unwrap_or(u32::MAX));
        match &**b {
            wordcraft_doc::Block::SubDocument(_) => {}
            wordcraft_doc::Block::Para(p) => {
                if prefix.as_slice() == at {
                    *here = Some(out.len());
                }
                out.push(p.props.numbering);
            }
            wordcraft_doc::Block::Table(t) => {
                for (r, row) in t.rows.iter().enumerate() {
                    for (c, cell) in row.cells.iter().enumerate() {
                        prefix.push(u32::try_from(r).unwrap_or(u32::MAX));
                        prefix.push(u32::try_from(c).unwrap_or(u32::MAX));
                        story_numbering(&cell.blocks, prefix, at, depth.saturating_add(1), out, here);
                        prefix.pop();
                        prefix.pop();
                    }
                }
            }
        }
        prefix.pop();
    }
}

/// What Continue Numbering joins, given the direct numbering of a story's paragraphs in order and
/// the caret's paragraph `here`: the caret's list (its `num`), the nearest earlier numbered list
/// that is a different list, and the index of that list's last paragraph before the caret.
///
/// The paragraphs that move (the caret's list after that one) keep their levels, so the earlier
/// list must be numbered or bulleted as the caret's list is at each of those levels: otherwise
/// numbered items would turn into bullets. A list that differs is passed over. `None` when the
/// caret isn't in a numbered list (bullets don't count) or no such earlier list exists.
fn continuation(s: &Session, nums: &[Option<NumRef>], here: usize) -> Option<(u32, u32, usize)> {
    let bullet = |num: u32, level: u8| s.doc.numbering.level(num, level).map(|l| l.format == wordcraft_doc::section::NumFormat::Bullet);
    let current = nums.get(here).copied().flatten().filter(|n| is_numbered(s, n))?.num;
    // The levels of the caret's list from the candidate on; they only grow as the search goes back.
    let mut levels = [false; 256];
    let add = |levels: &mut [bool; 256], n: &NumRef| {
        if let Some(l) = levels.get_mut(usize::from(n.level)) {
            *l = true;
        }
    };
    nums.iter().skip(here).flatten().filter(|n| n.num == current).for_each(|n| add(&mut levels, n));
    for (i, n) in nums.iter().enumerate().take(here).rev() {
        let Some(n) = n else { continue };
        if n.num == current {
            add(&mut levels, n);
        } else if is_numbered(s, n) {
            let fits = (0..=u8::MAX)
                .zip(levels.iter())
                .filter(|(_, used)| **used)
                .all(|(level, _)| bullet(n.num, level).is_some_and(|b| Some(b) == bullet(current, level)));
            if fits {
                return Some((current, n.num, i));
            }
        }
    }
    None
}

/// Manage Styles' list: paragraph, character, linked and table styles (a linked pair once, as
/// its paragraph half), sorted as recommended (priority, then name) or alphabetically.
pub fn manage_list(s: &Session, alphabetical: bool) -> Value {
    let sheet = &s.doc.styles;
    let links_back = |a: &Style, b: &str| sheet.get(b).is_some_and(|x| x.linked.as_deref() == Some(a.id.as_str()));
    let mut list: Vec<&Style> = sheet
        .styles
        .iter()
        .filter(|st| match st.kind {
            StyleKind::Numbering => false,
            // The character half of a linked pair is listed as the linked style.
            StyleKind::Character => {
                !st.linked.as_deref().is_some_and(|l| sheet.get(l).is_some_and(|x| x.kind == StyleKind::Paragraph) && links_back(st, l))
            }
            _ => true,
        })
        .collect();
    if alphabetical {
        list.sort_by_cached_key(|st| st.name.to_lowercase());
    } else {
        list.sort_by_cached_key(|st| (wordcraft_doc::styles::StyleSheet::sort_priority(st), st.name.to_lowercase()));
    }
    Value::Array(
        list.into_iter()
            .map(|st| {
                let ty = match st.kind {
                    // Linked: its character half links back (or isn't in the document yet).
                    StyleKind::Paragraph
                        if st.linked.as_deref().is_some_and(|l| sheet.get(l).is_none_or(|x| x.kind == StyleKind::Character && links_back(st, l))) =>
                    {
                        "linked"
                    }
                    StyleKind::Paragraph => "paragraph",
                    StyleKind::Character => "character",
                    _ => "table",
                };
                json!({
                    "id": st.id,
                    "name": st.name,
                    "type": ty,
                    "builtIn": st.builtin || (st.kind == StyleKind::Table && crate::cmd::table_style::is_builtin_table_style(st)),
                    "inGallery": st.quick && !st.hidden && st.kind != StyleKind::Table,
                    "hidden": st.hidden,
                    "basedOn": st.based_on.as_deref().and_then(|b| sheet.get(b)).map(|b| b.name.clone()),
                    "priority": st.priority,
                    "format": own_format(st),
                    "props": {"chr": st.chr, "para": st.para},
                })
            })
            .collect(),
    )
}

/// A style's description from its [`manage_list`] entry, as the Styles dialog shows it: its type,
/// the formatting it sets and what it is based on (File › Print › Styles prints it).
pub fn style_description(st: &Value) -> String {
    let f = st.get("format").cloned().unwrap_or_default();
    let fs = |k: &str| f.get(k).and_then(Value::as_str);
    let fnum = |k: &str| f.get(k).and_then(Value::as_f64);
    let pt = |x: f64| format!("{}", (x * 10.0).round() / 10.0);
    let mut parts: Vec<String> = vec![
        match st.get("type").and_then(Value::as_str) {
            Some("character") => "Character style",
            Some("linked") => "Linked style (paragraph and character)",
            Some("table") => "Table style",
            _ => "Paragraph style",
        }
        .to_string(),
    ];
    if st.get("builtIn").and_then(Value::as_bool).unwrap_or(false) {
        parts.push("Built-in style".into());
    }
    if let Some(x) = fs("font") {
        parts.push(format!("Font: {x}"));
    }
    if let Some(x) = fnum("size") {
        parts.push(format!("{} pt", pt(x)));
    }
    if f.get("bold").and_then(Value::as_bool) == Some(true) {
        parts.push("Bold".into());
    }
    if f.get("italic").and_then(Value::as_bool) == Some(true) {
        parts.push("Italic".into());
    }
    if let Some(x) = fs("color") {
        parts.push(format!("Color: #{x}"));
    }
    if let Some(x) = fnum("indentLeft") {
        parts.push(format!("Indent: Left {} pt", pt(x)));
    }
    if let Some(x) = fnum("spaceBefore") {
        parts.push(format!("Space before: {} pt", pt(x)));
    }
    if let Some(x) = fnum("spaceAfter") {
        parts.push(format!("Space after: {} pt", pt(x)));
    }
    if let Some(b) = st.get("basedOn").and_then(Value::as_str) {
        parts.push(format!("Based on: {b}"));
    }
    parts.join(", ")
}

/// The formatting a style sets itself (not what it inherits), for its description.
fn own_format(st: &Style) -> Value {
    let mut f = serde_json::Map::new();
    let c = &st.chr;
    if let Some(x) = &c.font {
        f.insert("font".into(), json!(x));
    }
    if let Some(x) = c.size {
        f.insert("size".into(), json!(x));
    }
    for (k, v) in [("bold", c.bold), ("italic", c.italic), ("caps", c.caps), ("smallCaps", c.small_caps)] {
        if let Some(b) = v {
            f.insert(k.into(), json!(b));
        }
    }
    if let Some(wordcraft_doc::TextColor::Rgb(rgb)) = c.color {
        f.insert("color".into(), json!(rgb.hex()));
    }
    let pp = &st.para;
    if let Some(a) = pp.align {
        f.insert("align".into(), json!(a));
    }
    if let Some(x) = pp.space_before {
        f.insert("spaceBefore".into(), json!(x));
    }
    if let Some(x) = pp.space_after {
        f.insert("spaceAfter".into(), json!(x));
    }
    if let Some(x) = pp.indent_left {
        f.insert("indentLeft".into(), json!(x));
    }
    if let Some(LineSpacing::Multiple(m)) = pp.line_spacing {
        f.insert("lineSpacing".into(), json!(m));
    }
    Value::Object(f)
}

/// Style edits re-lay out every paragraph: the layout cache is keyed on the style sheet, so
/// nothing needs touching here (kept as the one place to hook style-change side effects).
pub fn touch_all(s: &mut Session) {
    s.dirty = true;
}

/// Which Home › Paragraph list buttons show as on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListButtons {
    pub bullets: bool,
    pub numbering: bool,
    pub multilevel: bool,
}

/// The list buttons for a paragraph with resolved `numbering` (the ribbon passes the paragraph
/// props it already resolved). The paragraph's own level decides Bullets (a bulleted level) or
/// Numbering (a numbered one); Multilevel is on too when the list numbers its levels together:
/// some level's label shows another level's number (`1.1.`) or uses legal numbering.
pub fn list_buttons(doc: &wordcraft_doc::Document, numbering: Option<NumRef>) -> ListButtons {
    let Some(n) = numbering.filter(|n| n.num != 0) else { return ListButtons::default() };
    let Some(level) = doc.numbering.level(n.num, n.level) else { return ListButtons::default() };
    let bullets = level.format == wordcraft_doc::section::NumFormat::Bullet;
    let joined = |i: u8| {
        doc.numbering.level(n.num, i).is_some_and(|l| {
            let own = u32::from(i) + 1;
            l.legal || l.text.split('%').skip(1).filter_map(|t| t.chars().next()?.to_digit(10)).any(|k| k != own)
        })
    };
    let multilevel = (0..9u8).any(joined);
    ListButtons { bullets, numbering: !bullets, multilevel }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wordcraft_doc::{Document, StoryRef};
    use wordcraft_layout::Placed;

    use crate::Session;

    /// Each body paragraph's number as laid out (`None`: no number).
    fn labels(s: &mut Session) -> Vec<Option<String>> {
        let l = s.layout();
        l.pages
            .iter()
            .flat_map(|p| &p.items)
            .filter_map(|i| if let Placed::Lines { para, l0: 0, .. } = i { Some(para.label.as_ref().map(|lb| lb.text.clone())) } else { None })
            .collect()
    }

    fn label(t: &str) -> Option<String> {
        Some(t.to_string())
    }

    /// Paragraphs `texts`, with the ones `numbered` picks made a numbered list each run of them
    /// apart (the way a person does: Numbering on the first item of each run, and Restart at 1
    /// on a later run, as Numbering continues the list above past plain paragraphs, #5245).
    fn document(texts: &[&str], numbered: &[bool]) -> Session {
        let mut s = Session::new(Document::new());
        for (i, t) in texts.iter().enumerate() {
            if i > 0 {
                s.run("text.newParagraph", &json!({})).unwrap();
                // A new paragraph takes the list of the one it was split from; set each one's own.
                if !numbered[i] {
                    s.run("para.numbering", &json!({"off": true})).unwrap();
                }
            }
            if numbered[i] && (i == 0 || !numbered[i - 1]) {
                s.run("para.numbering", &json!({"kind": "numbered"})).unwrap();
                if numbered[..i].contains(&true) {
                    s.run("para.restartNumbering", &json!({})).unwrap();
                }
            }
            s.run("text.insert", &json!({"text": t})).unwrap();
        }
        s
    }

    fn caret_in(s: &mut Session, k: usize) {
        let path = s.doc.para_paths(StoryRef::Body)[k].clone();
        s.sel = crate::Selection::caret(wordcraft_doc::Pos { story: StoryRef::Body, path, off: 0 });
    }

    /// #5361: a list that starts again at 1 after a paragraph of text carries on from the list
    /// before it, from its first item or any later one, in one undo step, and keeps its numbers
    /// through a .docx save.
    #[test]
    fn continue_numbering_carries_on_from_the_list_before() {
        let texts = ["One", "Two", "Between the lists.", "Three", "Four"];
        let numbered = [true, true, false, true, true];
        let mut s = document(&texts, &numbered);
        let before = vec![label("1."), label("2."), None, label("1."), label("2.")];
        assert_eq!(labels(&mut s), before, "the second list starts again at 1");

        for item in [3, 4] {
            let mut s = document(&texts, &numbered);
            caret_in(&mut s, item);
            assert_eq!(s.why_disabled("para.continueNumbering"), None);
            s.run("para.continueNumbering", &json!({})).unwrap();
            let after = vec![label("1."), label("2."), None, label("3."), label("4.")];
            assert_eq!(labels(&mut s), after, "from item {item}");

            let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
            assert_eq!(labels(&mut Session::new(back)), after, "the numbers survive a .docx save");

            s.run("edit.undo", &json!({})).unwrap();
            assert_eq!(labels(&mut s), before, "one undo step puts the restart back");
        }
    }

    /// Continue Numbering needs a numbered list at the caret and an earlier numbered list in the
    /// same story; otherwise it is disabled and a programmatic call is an error that changes
    /// nothing.
    #[test]
    fn continue_numbering_needs_an_earlier_numbered_list() {
        // The first list has nothing to continue, and a plain paragraph is in no list.
        let mut s = document(&["One", "Two", "Plain text."], &[true, true, false]);
        for k in [0, 1, 2] {
            caret_in(&mut s, k);
            assert!(s.why_disabled("para.continueNumbering").is_some(), "paragraph {k}");
            assert!(s.run("para.continueNumbering", &json!({})).is_err(), "paragraph {k}");
        }
        assert_eq!(labels(&mut s), [label("1."), label("2."), None]);

        // Bullets have no numbers to continue, and don't count as the earlier list either.
        let mut s = document(&["Dot", "Plain text.", "One"], &[true, false, true]);
        caret_in(&mut s, 0);
        s.run("para.bullets", &json!({})).unwrap();
        caret_in(&mut s, 2);
        assert!(s.why_disabled("para.continueNumbering").is_some(), "a bullet before isn't a numbered list");
        caret_in(&mut s, 0);
        assert!(s.why_disabled("para.continueNumbering").is_some(), "a bullet item isn't numbered");
    }

    /// An earlier list that is bulleted at a level the caret's list numbers isn't continued: its
    /// numbered items would turn into bullets. A list with a bullet at level 0 and numbers at
    /// level 1 (as multilevel lists from Word files often are) is passed over for a plain
    /// numbered list at level 0, to a matching list further back if there is one.
    #[test]
    fn continue_numbering_keeps_numbered_items_numbered() {
        use super::NumRef;
        use wordcraft_doc::numbering::levels_for;
        use wordcraft_doc::section::NumFormat;
        // Bullets at level 0, numbers at level 1.
        let mixed = |s: &mut Session| {
            let mut levels = levels_for(wordcraft_doc::ListKind::Bullet);
            levels[1] = levels_for(wordcraft_doc::ListKind::Numbered)[1].clone();
            std::sync::Arc::make_mut(&mut s.doc.numbering).try_add_levels(None, levels).unwrap()
        };
        let set = |s: &mut Session, k: usize, num: u32, level: u8| {
            let path = s.doc.para_paths(StoryRef::Body)[k].clone();
            s.doc.para_mut(StoryRef::Body, &path).unwrap().props.numbering = Some(NumRef { num, level });
        };
        let bullet = |s: &Session, k: usize| {
            let path = &s.doc.para_paths(StoryRef::Body)[k];
            let n = s.doc.para(StoryRef::Body, path).unwrap().props.numbering.unwrap();
            s.doc.numbering.level(n.num, n.level).unwrap().format == NumFormat::Bullet
        };

        // Dot (bullet) / Sub (numbered, level 1) / text / One, Two (numbered, level 0).
        let mut s = document(&["Dot", "Sub", "Plain text.", "One", "Two"], &[false, false, false, true, true]);
        let m = mixed(&mut s);
        set(&mut s, 0, m, 0);
        set(&mut s, 1, m, 1);
        let before = labels(&mut s);
        assert_eq!(before[3..], [label("1."), label("2.")]);
        for k in [3, 4] {
            caret_in(&mut s, k);
            assert!(s.why_disabled("para.continueNumbering").is_some(), "the only earlier list bullets level 0 (item {k})");
            assert!(s.run("para.continueNumbering", &json!({})).is_err());
        }
        assert_eq!(labels(&mut s), before, "nothing changed");
        assert!(!bullet(&s, 3) && !bullet(&s, 4), "the numbered items are still numbered");

        // With a plain numbered list before the mixed one, the list continues from that one.
        let mut s = document(&["First", "Dot", "Sub", "Plain text.", "One", "Two"], &[true, false, false, false, true, true]);
        let m = mixed(&mut s);
        set(&mut s, 1, m, 0);
        set(&mut s, 2, m, 1);
        let before = labels(&mut s);
        caret_in(&mut s, 4);
        assert_eq!(s.why_disabled("para.continueNumbering"), None);
        s.run("para.continueNumbering", &json!({})).unwrap();
        let after = labels(&mut s);
        assert_eq!(after[4..], [label("2."), label("3.")], "carried on from First");
        assert_eq!(after[..4], before[..4], "the mixed list is untouched");
        assert!(!bullet(&s, 4) && !bullet(&s, 5), "the moved items are still numbered");
    }
}
