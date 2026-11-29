use super::{Arc, CmdError, CmdResult, Document, Pos, Selection, Session, StoryRef, Value, json, p, sel_result};
use crate::cmd::insert::MAX_TABLE_ROWS;
use crate::cmd::mailings::{CsvLimits, MAX_TEXT_BYTES};
use wordcraft_doc::CharProps;
use wordcraft_doc::table::MAX_COLS;

/// Options › Language › Set as default: only the saved default proofing language (what future
/// blank documents are written in), as Word's Set as Preferred. A setting, like `file.options`: the
/// document, the selection, the undo history and the modified flag are left alone.
pub(super) fn preferred_language(s: &mut Session, v: &Value) -> CmdResult {
    let t = p::str(v, "lang").ok_or_else(|| CmdError::Params("`lang` is required".into()))?;
    let l = wordcraft_proof::lang::normalize_tag(t)
        .ok_or_else(|| CmdError::Params(format!("`lang` must be a language tag such as pl-PL or en-US, not {t:?}")))?;
    s.prefs.default_language = Some(l.clone());
    Ok(json!({"preferred": l}))
}

/// Set Proofing Language: the selection's language and "do not check spelling or grammar",
/// or (`default`) the document's default and the saved language for future blank documents;
/// `detect` is the per-user detection preference.
/// Nothing at all sets US English, as before. `scope: "document"` sets it for every story.
pub(super) fn language(s: &mut Session, v: &Value) -> CmdResult {
    // Checked first, so a bad scope changes nothing (not even the detect preference).
    let whole_document = match v.get("scope") {
        None | Some(Value::Null) => false,
        Some(Value::String(t)) if t == "selection" => false,
        Some(Value::String(t)) if t == "document" => true,
        Some(other) => return Err(CmdError::Params(format!("`scope` must be \"selection\" or \"document\", not {other}"))),
    };
    // Protection leaves only its exceptions editable, so the whole document can't be one.
    if whole_document && let Some(mode) = s.doc.settings.protection.as_deref() {
        return Err(CmdError::Disabled(format!("review.language: stop protection ({mode}) before changing the whole document's proofing language")));
    }
    let lang = match p::str(v, "lang") {
        Some(t) => Some(
            wordcraft_proof::lang::normalize_tag(t)
                .ok_or_else(|| CmdError::Params(format!("`lang` must be a language tag such as pl-PL or en-US, not {t:?}")))?,
        ),
        None => None,
    };
    let no_proof = p::bool(v, "noProof");
    let detect = p::bool(v, "detect");
    if let Some(d) = detect {
        s.prefs.detect_language = d;
    }
    if p::bool(v, "default") == Some(true) {
        let l = lang.clone().ok_or_else(|| CmdError::Params("`default` needs `lang`".into()))?;
        Arc::make_mut(&mut s.doc.styles).default_chr.lang = Some(l.clone());
        // A Normal style that names its own language follows the new default.
        if let Some(n) = Arc::make_mut(&mut s.doc.styles).styles.iter_mut().find(|x| x.id == "Normal")
            && n.chr.lang.is_some()
        {
            n.chr.lang = Some(l);
        }
    }
    let lang = match (lang, no_proof, detect) {
        (None, None, None) => Some("en-US".to_string()),
        (l, ..) => l,
    };
    if lang.is_none() && no_proof.is_none() {
        return Ok(json!({"detect": s.prefs.detect_language}));
    }
    let change = |c: &mut CharProps| {
        if let Some(l) = &lang {
            c.lang = Some(l.clone());
        }
        if let Some(np) = no_proof {
            c.no_proof = Some(np);
        }
    };
    let result = if whole_document {
        let glossary_skipped = set_document_props(s, &change)?;
        // The same caret/selection result as the selection path (the selection is untouched).
        let mut r = sel_result(s)?;
        if let Some(m) = r.as_object_mut() {
            m.insert("scope".into(), json!("document"));
            if glossary_skipped {
                m.insert("glossarySkipped".into(), json!(true));
            }
        }
        r
    } else {
        crate::cmd::format::apply(s, &change)?
    };
    if p::bool(v, "default") == Some(true) {
        s.prefs.default_language = lang;
    }
    Ok(result)
}

/// Apply `f` to the character formatting of every story of the document (Language dialog, "Apply
/// to the whole document"): text and paragraph marks of the body, headers, footers, notes,
/// comments, text boxes (all `Document::parts`), table cells, and the glossary's building blocks.
/// The selection is untouched; formatting waiting for typing follows.
///
/// Glossary blocks are left alone while Track Changes and Track Formatting are both on: tracked
/// formatting (`fmt_revisions::record`) compares only the body and the parts, so a glossary change
/// would be an untracked edit. So those blocks keep their old language while tracking; the caller
/// reports it (`glossarySkipped`). Returns whether the glossary was skipped.
fn set_document_props(s: &mut Session, f: &dyn Fn(&mut CharProps)) -> Result<bool, CmdError> {
    let stories: Vec<StoryRef> = std::iter::once(StoryRef::Body).chain(s.doc.parts.keys().map(|k| StoryRef::Part(*k))).collect();
    for story in stories {
        for path in s.doc.para_paths(story) {
            let para = s.doc.para_mut(story, &path)?;
            let len = para.len();
            para.format(0, len, f)?;
            f(&mut para.mark);
            para.touch();
        }
    }
    let skipped = s.doc.settings.track_changes && s.doc.settings.track_formatting;
    if !skipped {
        for block in &mut s.doc.glossary {
            format_blocks(&mut block.blocks, f, 0);
        }
    }
    if let Some(pend) = s.pending.as_mut() {
        f(pend);
    }
    Ok(skipped)
}

/// [`set_document_props`] for a block list outside any story (depth-limited like `para_paths`).
fn format_blocks(blocks: &mut wordcraft_doc::Blocks, f: &dyn Fn(&mut CharProps), depth: usize) {
    if depth > wordcraft_doc::PARA_WALK_DEPTH {
        return;
    }
    for blk in blocks.iter_mut() {
        match Arc::make_mut(blk) {
            wordcraft_doc::Block::SubDocument(_) => {}
            wordcraft_doc::Block::Para(p) => {
                let len = p.len();
                // A range inside the paragraph can't fail; the mark is formatted regardless.
                let _ = p.format(0, len, f);
                f(&mut p.mark);
                p.touch();
            }
            wordcraft_doc::Block::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        format_blocks(&mut cell.blocks, f, depth + 1);
                    }
                }
            }
        }
    }
}

pub(super) fn macros(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(d) = v.get("define") {
        let name = d.get("name").and_then(Value::as_str).unwrap_or("Macro").to_string();
        let steps: Vec<(String, Value)> = d
            .get("steps")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter().filter_map(|st| Some((st.get("command")?.as_str()?.to_string(), st.get("params").cloned().unwrap_or(json!({}))))).collect()
            })
            .unwrap_or_default();
        s.macros.insert(name, steps);
    }
    if let Some(n) = p::str(v, "delete") {
        s.macros.remove(n);
    }
    if let Some(n) = p::str(v, "run") {
        let steps = s.macros.get(n).cloned().ok_or_else(|| CmdError::Params(format!("no macro `{n}`")))?;
        for (id, params) in steps.iter().take(10_000) {
            if id == "tools.macros" {
                continue;
            }
            s.run(id, params)?;
        }
        return Ok(json!({"ran": n, "steps": steps.len()}));
    }
    Ok(Value::Object(
        s.macros.iter().map(|(k, v)| (k.clone(), json!(v.iter().map(|(c, p)| json!({"command": c, "params": p})).collect::<Vec<_>>()))).collect(),
    ))
}

/// Insert › Quick Parts and AutoText: this session's building blocks, and the document's own
/// (`Document::glossary`, kept in its file) in `gallery`. A name is looked up in the session's
/// first, then in the document's (`gallery` first).
pub(super) fn quick_parts(s: &mut Session, v: &Value, gallery: &str) -> CmdResult {
    let in_document = p::str(v, "in") == Some("document");
    if let Some(name) = p::str(v, "save") {
        let (a, b) = s.sel.ordered();
        if a == b {
            return Err(CmdError::Params("select the content to save".into()));
        }
        let frag = s.doc.copy_range(&a, &b);
        if in_document {
            if name.trim().is_empty() {
                return Err(CmdError::Params("a building block needs a name".into()));
            }
            let blocks: wordcraft_doc::Blocks = frag.blocks.into_iter().map(Arc::new).collect();
            match s.doc.glossary.iter_mut().find(|e| e.name == name && e.gallery == gallery) {
                Some(e) => e.blocks = blocks,
                None => s.doc.glossary.push(wordcraft_doc::BuildingBlock {
                    name: name.to_string(),
                    gallery: gallery.to_string(),
                    category: "General".into(),
                    blocks,
                    ..Default::default()
                }),
            }
        } else {
            s.building_blocks.insert(name.to_string(), frag);
        }
    }
    if let Some(name) = p::str(v, "delete")
        && (in_document || s.building_blocks.remove(name).is_none())
        && let Some(i) = document_entry(&s.doc, name, gallery)
    {
        s.doc.glossary.remove(i);
    }
    if let Some(name) = p::str(v, "insert") {
        let (frag, behavior) = match s.building_blocks.get(name) {
            Some(f) => (f.clone(), "content".to_string()),
            None => {
                let e = document_entry(&s.doc, name, gallery).and_then(|i| s.doc.glossary.get(i));
                let e = e.ok_or_else(|| CmdError::Params(format!("no Quick Part `{name}`")))?;
                super::building_blocks::entry_fragment(&s.doc, e)
            }
        };
        super::building_blocks::insert_with_behavior(s, &frag, &behavior)?;
    }
    let document: Vec<&str> = s.doc.glossary.iter().filter(|e| e.gallery == gallery).map(|e| e.name.as_str()).collect();
    let mut parts: Vec<&str> = s.building_blocks.keys().map(String::as_str).collect();
    let mut seen: std::collections::HashSet<&str> = parts.iter().copied().collect();
    parts.extend(document.iter().copied().filter(|n| seen.insert(n)));
    Ok(json!({"parts": parts, "document": document}))
}

/// The index of the document's building block `name`, in `gallery` if there is one there.
fn document_entry(doc: &Document, name: &str, gallery: &str) -> Option<usize> {
    let g = &doc.glossary;
    g.iter().position(|e| e.name == name && e.gallery == gallery).or_else(|| g.iter().position(|e| e.name == name))
}

/// Select every match as a separate piece, as Word does. Return every range
/// so a caller can act on the matches without selecting the differently formatted text between.
pub(super) fn select_similar(s: &mut Session, _: &Value) -> CmdResult {
    let f = s.sel.ordered().0;
    let target = s.doc.para_at(&f).map(|p| p.props_of_char(f.off).clone()).unwrap_or_default();
    let mut ranges = Vec::new();
    for path in s.doc.para_paths(f.story) {
        let Some(p) = s.doc.para(f.story, &path) else { continue };
        for (r, c) in p.run_ranges() {
            if *c == target {
                ranges.push(Selection {
                    anchor: Pos { story: f.story, path: path.clone(), off: r.start },
                    focus: Pos { story: f.story, path: path.clone(), off: r.end },
                });
            }
        }
    }
    // Every match is a separate piece, as in Word (ranges that touch are one piece).
    crate::cmd::multisel::set_pieces(s, ranges.iter().map(Selection::ordered).collect())?;
    Ok(json!({"runs": ranges.len(), "ranges": ranges}))
}

/// Tools › Customize Keyboard: read and change the custom keyboard shortcuts ([`crate::KeyMap`]).
/// Without params it opens the dialog; with any, it only does what they ask (no dialog).
pub(super) fn customize_keyboard(s: &mut Session, v: &Value) -> CmdResult {
    let reg = s.registry.clone();
    let pair = |x: &Value| -> Result<(crate::KeyTarget, String), CmdError> {
        let target = match (x.get("command"), x.get("style")) {
            (Some(_), None) => crate::KeyTarget::Command(p::req_str(x, "command")?.to_string()),
            (None, Some(_)) => crate::KeyTarget::Style(p::req_str(x, "style")?.to_string()),
            _ => return Err(CmdError::Params("provide exactly one of command or style".into())),
        };
        Ok((target, p::req_str(x, "key")?.to_string()))
    };
    let mut out = serde_json::Map::new();
    let mut asked = false;
    if p::bool(v, "reset") == Some(true) {
        asked = true;
        s.keymap.reset();
    }
    if let Some(a) = v.get("assign") {
        asked = true;
        let (target, key) = pair(a)?;
        let previous = match target {
            crate::KeyTarget::Command(id) => json!(s.keymap.assign(&reg, &id, &key).map_err(CmdError::Params)?),
            crate::KeyTarget::Style(style) => {
                // Bound by the style's name, as the dialog binds it; an id given here reads the same.
                let style = s.doc.styles.find(&style).map_or(style, |st| st.name.clone());
                match s.keymap.assign_style(&reg, &style, &key).map_err(CmdError::Params)? {
                    Some(crate::KeyTarget::Command(id)) => json!({"command": id}),
                    Some(crate::KeyTarget::Style(name)) if !crate::keymap::same_style(&s.doc.styles, &name, &style) => json!({"style": name}),
                    _ => Value::Null,
                }
            }
        };
        out.insert("replaced".into(), previous);
    }
    if let Some(r) = v.get("remove") {
        asked = true;
        let (target, key) = pair(r)?;
        let removed = match target {
            crate::KeyTarget::Command(id) => s.keymap.remove(&reg, &id, &key),
            crate::KeyTarget::Style(style) => s.keymap.remove_style_in(&reg, &s.doc.styles, &style, &key),
        }
        .map_err(CmdError::Params)?;
        out.insert("removed".into(), json!(removed));
    }
    if let Some(id) = p::str(v, "command") {
        asked = true;
        if reg.get(id).is_none() {
            return Err(CmdError::Params(format!("unknown command `{id}`")));
        }
        out.insert("keys".into(), json!(s.keymap.keys_for(&reg, id)));
    }
    if let Some(style) = p::str(v, "style") {
        asked = true;
        out.insert("keys".into(), json!(s.keymap.keys_for_style_in(&s.doc.styles, style)));
    }
    if let Some(key) = p::str(v, "key") {
        asked = true;
        let key = crate::keymap::normalize(key).ok_or_else(|| CmdError::Params(format!("`{key}` isn't a key (e.g. Mod+Shift+K, Alt+F7, F2)")))?;
        out.insert("assignedTo".into(), json!(s.keymap.resolve(&reg, &key).map(|c| c.id)));
        let style = match s.keymap.resolve_target(&reg, &key) {
            Some(crate::KeyTarget::Style(style)) => Some(style),
            _ => None,
        };
        out.insert("assignedToStyle".into(), json!(style));
        out.insert("key".into(), json!(key));
    }
    out.insert("custom".into(), serde_json::to_value(&s.keymap).unwrap_or(Value::Null));
    if !asked {
        s.push_ui_request(json!({"open": "customizeKeyboard"}));
    }
    Ok(Value::Object(out))
}

/// `tools.search`: the commands whose label, location or id hold every word of `query`, or,
/// with no query, the Search box (`ui_requests` → the UI's command search).
pub(super) fn search_commands(s: &mut Session, v: &Value) -> CmdResult {
    let Some(query) = p::str(v, "query") else {
        s.push_ui_request(json!({"open": "commands"}));
        return Ok(json!({"matches": []}));
    };
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let matches: Vec<Value> = if words.is_empty() {
        Vec::new()
    } else {
        s.registry
            .all()
            .iter()
            .filter(|c| {
                let hay = format!("{} {} {}", c.label, c.location, c.id).to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .take(50)
            .map(|c| json!({"id": c.id, "label": c.label, "location": c.location, "shortcut": c.shortcut}))
            .collect()
    };
    Ok(json!({"matches": matches}))
}

/// Tools › Customize Ribbon: read and change the ribbon's tabs, custom groups and the Quick Access
/// Toolbar ([`crate::RibbonLayout`]). Without params it opens the dialog; with any, it only does
/// what they ask (no dialog).
pub(super) fn customize_ribbon(s: &mut Session, v: &Value) -> CmdResult {
    let reg = s.registry.clone();
    let l = &mut s.ribbon;
    let e = CmdError::Params;
    let str_of = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).map(str::to_string);
    let req = |x: &Value, k: &str| p::req_str(x, k).map(str::to_string);
    let by = |x: &Value| x.get("by").and_then(Value::as_i64).ok_or_else(|| e("`by` (integer, e.g. -1 or 1) is required".into()));
    let mut out = serde_json::Map::new();
    let mut asked = false;
    if let Some(x) = v.get("layout") {
        asked = true;
        *l = crate::RibbonLayout::from_value(x);
        l.retain_known(&reg);
    }
    if let Some(r) = v.get("reset") {
        asked = true;
        match (r.as_bool(), r.as_str()) {
            (Some(true), _) => *l = crate::RibbonLayout::default(),
            (_, Some("ribbon")) => l.reset_ribbon(),
            (_, Some("qat")) => l.reset_qat(),
            _ => return Err(e("`reset` is true, \"ribbon\" or \"qat\"".into())),
        }
    }
    for (key, hidden) in [("hide", true), ("show", false)] {
        if let Some(tab) = p::str(v, key) {
            asked = true;
            l.set_hidden(tab, hidden).map_err(e)?;
        }
    }
    if let Some(x) = v.get("newTab") {
        asked = true;
        let name = l.new_tab(str_of(x, "name").as_deref(), str_of(x, "after").as_deref()).map_err(e)?;
        out.insert("tab".into(), json!(name));
    }
    if let Some(x) = v.get("newGroup") {
        asked = true;
        let name = l.new_group(&req(x, "tab")?, str_of(x, "name").as_deref()).map_err(e)?;
        out.insert("group".into(), json!(name));
    }
    if let Some(x) = v.get("add") {
        asked = true;
        let added = l.add(&reg, &req(x, "tab")?, &req(x, "group")?, &req(x, "command")?, str_of(x, "after").as_deref()).map_err(e)?;
        out.insert("added".into(), json!(added));
    }
    if let Some(x) = v.get("remove") {
        asked = true;
        l.remove(&req(x, "tab")?, str_of(x, "group").as_deref(), str_of(x, "command").as_deref()).map_err(e)?;
    }
    if let Some(x) = v.get("rename") {
        asked = true;
        let name = l.rename(&req(x, "tab")?, str_of(x, "group").as_deref(), &req(x, "to")?).map_err(e)?;
        out.insert("name".into(), json!(name));
    }
    if let Some(x) = v.get("move") {
        asked = true;
        l.move_by(&req(x, "tab")?, str_of(x, "group").as_deref(), str_of(x, "command").as_deref(), by(x)?).map_err(e)?;
    }
    if let Some(id) = p::str(v, "qatAdd") {
        asked = true;
        out.insert("added".into(), json!(l.qat_add(&reg, id, None).map_err(e)?));
    }
    if let Some(id) = p::str(v, "qatRemove") {
        asked = true;
        out.insert("removed".into(), json!(l.qat_remove(id)));
    }
    if let Some(x) = v.get("qatMove") {
        asked = true;
        l.qat_move(&req(x, "command")?, by(x)?).map_err(e)?;
    }
    out.insert("tabs".into(), serde_json::to_value(l.tabs().as_ref()).unwrap_or(Value::Null));
    out.insert("qat".into(), json!(l.qat()));
    if !asked {
        s.push_ui_request(json!({"open": "customizeRibbon"}));
    }
    Ok(Value::Object(out))
}

/// What a spreadsheet table keeps: the columns and rows an inserted table has.
const TABLE_LIMITS: CsvLimits = CsvLimits { fields: MAX_COLS, cells: MAX_TABLE_ROWS * MAX_COLS, text: MAX_TEXT_BYTES };

/// The rows of an `insert.spreadsheet` call: `values` (a rectangular array of cells) or `csv`.
pub(super) fn spreadsheet_rows(v: &Value) -> Result<Vec<Vec<String>>, CmdError> {
    // The CSV fallback is for an absent `values`; an explicit null is a malformed argument.
    let Some(values) = v.get("values") else {
        let csv = p::str(v, "csv").unwrap_or("A,B,C\n1,2,3\n4,5,6");
        let rows = crate::cmd::mailings::parse_csv(csv, &TABLE_LIMITS)
            .map_err(|e| CmdError::Failed(format!("{e}; a table holds at most {MAX_TABLE_ROWS} rows of {MAX_COLS} columns")))?;
        // A table holds so many rows: a longer list would lose its records quietly, because
        // the table the command inserts is shorter than the list.
        if rows.len() > MAX_TABLE_ROWS {
            return Err(CmdError::Failed(format!("a table holds at most {MAX_TABLE_ROWS} rows")));
        }
        return Ok(rows);
    };
    let list = values.as_array().ok_or_else(|| CmdError::Params("`values` must be an array of rows".into()))?;
    if list.is_empty() || list.len() > 1000 {
        return Err(CmdError::Params("`values` needs 1 to 1000 rows".into()));
    }
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(list.len());
    for (r, row) in list.iter().enumerate() {
        let cells = row.as_array().ok_or_else(|| CmdError::Params(format!("`values` row {} is not an array", r + 1)))?;
        if cells.is_empty() || cells.len() > 63 {
            return Err(CmdError::Params(format!("`values` row {} needs 1 to 63 cells", r + 1)));
        }
        if rows.first().is_some_and(|f| f.len() != cells.len()) {
            return Err(CmdError::Params(format!(
                "`values` row {} has {} cells, row 1 has {}",
                r + 1,
                cells.len(),
                rows.first().map_or(0, Vec::len)
            )));
        }
        let mut out = Vec::with_capacity(cells.len());
        for cell in cells {
            out.push(match cell {
                Value::String(x) => x.clone(),
                Value::Number(x) => x.to_string(),
                Value::Bool(x) => x.to_string(),
                Value::Null => String::new(),
                _ => return Err(CmdError::Params(format!("`values` row {} holds a cell that is not text, a number, a boolean or null", r + 1))),
            });
        }
        rows.push(out);
    }
    Ok(rows)
}

/// One use of a style: a paragraph in a paragraph style (`para`, the whole paragraph) or a stretch
/// of text in a character style (touching runs are one instance), in `story`.
struct StyleInstance {
    path: wordcraft_doc::Path,
    start: usize,
    end: usize,
    para: bool,
}

/// Every use of the style `v["style"]` names in the caret's story, in document order. A linked
/// style counts both halves. Paragraphs with no style of their own are in the default paragraph
/// style (Normal). An unknown style is a params error.
fn style_instances(s: &Session, v: &Value) -> Result<(StoryRef, Vec<StyleInstance>), CmdError> {
    use wordcraft_doc::StyleKind;
    let name = p::req_str(v, "style")?;
    let st = s.doc.styles.find(name).ok_or_else(|| CmdError::Params(format!("no style `{name}`")))?;
    let linked = st.linked.as_deref().and_then(|l| s.doc.styles.get(l));
    let pick = |kind: StyleKind| [Some(st), linked].into_iter().flatten().find(|x| x.kind == kind).map(|x| x.id.clone());
    let (para_id, char_id) = (pick(StyleKind::Paragraph), pick(StyleKind::Character));
    let default_para = s.doc.styles.styles.iter().find(|x| x.kind == StyleKind::Paragraph && x.default).map_or("Normal", |x| x.id.as_str());
    let story = s.sel.ordered().0.story;
    let mut out = Vec::new();
    for path in s.doc.para_paths(story) {
        let Some(para) = s.doc.para(story, &path) else { continue };
        if para_id.as_deref().is_some_and(|id| para.props.style.as_deref().unwrap_or(default_para) == id) {
            out.push(StyleInstance { path: path.clone(), start: 0, end: para.len(), para: true });
            continue;
        }
        let Some(cid) = char_id.as_deref() else { continue };
        // Touching runs in the style are one instance.
        let mut open: Option<(usize, usize)> = None;
        let mut spans = Vec::new();
        for (r, c) in para.run_ranges() {
            match (c.style.as_deref() == Some(cid), open) {
                (true, Some((a, b))) if b == r.start => open = Some((a, r.end)),
                (true, prev) => {
                    spans.extend(prev);
                    open = Some((r.start, r.end));
                }
                (false, Some(span)) => {
                    spans.push(span);
                    open = None;
                }
                (false, None) => {}
            }
        }
        spans.extend(open);
        out.extend(spans.into_iter().map(|(start, end)| StyleInstance { path: path.clone(), start, end, para: false }));
    }
    Ok((story, out))
}

/// Styles › Select All n Instance(s): every paragraph in a paragraph style (whole, its text) and
/// every stretch of text in a character style, in the caret's story, as separate pieces, as Word
/// does. A linked style counts both. Paragraphs with no style of their own are in the default
/// paragraph style (Normal). `count: true` only reports how many; the selection stays.
pub(super) fn select_style_instances(s: &mut Session, v: &Value) -> CmdResult {
    let (story, found) = style_instances(s, v)?;
    let count = found.len();
    // An empty paragraph counts but can't be a piece of the selection (an empty range).
    let ranges: Vec<Selection> = found
        .iter()
        .filter(|i| i.start < i.end)
        .map(|i| Selection { anchor: Pos { story, path: i.path.clone(), off: i.start }, focus: Pos { story, path: i.path.clone(), off: i.end } })
        .collect();
    if p::bool(v, "count") != Some(true) && !ranges.is_empty() {
        crate::cmd::multisel::set_pieces(s, ranges.iter().map(Selection::ordered).collect())?;
    }
    Ok(json!({"count": count, "ranges": ranges}))
}

/// Styles › Clear Formatting of n Instance(s): every use of a style in the caret's story (the
/// instances Select All finds) cleared in one step. A paragraph-style paragraph goes as Clear All
/// Formatting takes it (Normal, no direct paragraph or character formatting, no numbering;
/// highlighting stays); a character-style stretch as Reset Character Formatting does, leaving its
/// paragraph alone. The selection stays where it was.
pub(super) fn clear_style_instances(s: &mut Session, v: &Value) -> CmdResult {
    let (story, found) = style_instances(s, v)?;
    if found.is_empty() {
        return Err(CmdError::Disabled("the style is not used".into()));
    }
    let clear_char = |c: &mut CharProps| *c = CharProps { highlight: c.highlight, ..c.cleared() };
    for i in &found {
        let a = Pos { story, path: i.path.clone(), off: i.start };
        let b = Pos { story, path: i.path.clone(), off: i.end };
        if i.start < i.end {
            s.doc.format_range(&a, &b, &clear_char)?;
        }
        if i.para {
            s.doc.format_paragraphs(&a, &b, &|p| *p = Default::default())?;
        }
    }
    Ok(json!({"count": found.len()}))
}
