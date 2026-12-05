//! Undo, clipboard, find & replace, Go To, Format Painter.

use serde_json::{Value, json};
use wordcraft_doc::edit::Fragment;
use wordcraft_doc::{InlineObject, Pos, StoryRef};

use super::{delete_selection, find_fold, find_pattern, pos_json, sel_result};
use crate::{CmdError, CmdResult, CommandSpec, PasteDefault, Selection, Session, p};

/// Ribbon location of the linked Cut, Copy and Paste commands.
pub const LINKED_CLIPBOARD_LOCATION: &str = "Home › Clipboard";

/// Browsers reserve Mod+Shift+C for their inspector. Keep the desktop binding, but
/// advertise a web alternative through the same registry/keymap as every other command.
/// Mod+Alt+C already inserts copyright, and Mod+Alt+Shift+V is Keep Text Only.
fn copy_format_shortcut(web: bool) -> &'static str {
    if web { "Mod+Alt+Shift+C / Mod+Shift+C" } else { "Mod+Shift+C" }
}

/// Undo several steps at once: the Undo button's list (#701). `count` is validated here and
/// clamped to the undo depth, so hostile numbers never reach the stack.
fn undo_to(s: &mut Session, v: &Value) -> CmdResult {
    let n = p::u64(v, "count").ok_or_else(|| CmdError::Params("`count` (whole number, 1 or more) is required".into()))?;
    if n == 0 {
        return Err(CmdError::Params("`count` must be 1 or more".into()));
    }
    let n = usize::try_from(n).unwrap_or(usize::MAX).min(s.undo_depth());
    if s.step_lifts_protection(false) {
        return Err(CmdError::Disabled("edit.undoTo: use Stop Protection to lift the document's protection".into()));
    }
    let undone = s.undo_steps(n);
    let mut r = sel_result(s)?;
    if let Some(m) = r.as_object_mut() {
        m.insert("undone".into(), json!(undone));
        m.insert("depth".into(), json!(s.undo_depth()));
    }
    Ok(r)
}

/// Something the Spike can collect: text (it doesn't take empty cells).
fn has_text_sel(s: &Session) -> Option<&'static str> {
    if s.sel.is_collapsed() { Some("nothing is selected") } else { None }
}

/// Something to cut: text, or whole table cells (an empty cell's selection has no length, #1744).
fn has_sel(s: &Session) -> Option<&'static str> {
    if s.sel.is_collapsed() && s.cell_range().is_none() { Some("nothing is selected") } else { None }
}

/// Text, or part of the equation being edited, is selected.
fn has_sel_or_math(s: &Session) -> Option<&'static str> {
    if super::equation::selected(s).is_some() { None } else { has_sel(s) }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("edit.undo", "Undo", "Quick Access Toolbar", |s, _| {
            if s.step_lifts_protection(false) {
                return Err(CmdError::Disabled("edit.undo: use Stop Protection to lift the document's protection".into()));
            }
            s.undo();
            sel_result(s)
        })
        .key("Mod+Z")
        .pure(),
        CommandSpec::new("edit.undoTo", "Undo Actions", "Quick Access Toolbar", undo_to)
            .params(r#"{"count": n (1 = the newest step, like edit.undo; n undoes the newest n steps at once; at most the undo depth)}"#)
            .when(|s| if s.can_undo() { None } else { Some("there is nothing to undo") })
            .pure(),
        CommandSpec::new("edit.undoHistory", "Undo History", "Quick Access Toolbar", |s, _| {
            Ok(json!({"undo": s.undo_history(), "depth": s.undo_depth(), "redo": s.redo_label()}))
        })
        .pure(),
        CommandSpec::new("edit.redo", "Redo", "Quick Access Toolbar", |s, _| {
            if s.step_lifts_protection(true) {
                return Err(CmdError::Disabled("edit.redo: use Stop Protection to lift the document's protection".into()));
            }
            s.redo();
            sel_result(s)
        })
        .key(super::mac_or("Mod+Shift+Z", "Mod+Shift+Z / Alt+Shift+Backspace"))
        .pure(),
        CommandSpec::new("edit.repeatOrRedo", "Repeat or Redo", "Quick Access Toolbar", |s, _| {
            if s.can_redo() {
                s.run("edit.redo", &Value::Null)
            } else {
                s.run("edit.repeat", &Value::Null)
            }
        })
        .key("Mod+Y")
        .pure(),
        CommandSpec::new("edit.cut", "Cut", LINKED_CLIPBOARD_LOCATION, cut).key("Mod+X").when(has_sel_or_math),
        CommandSpec::new("edit.copy", "Copy", LINKED_CLIPBOARD_LOCATION, copy).key("Mod+C / Mod+Insert").pure(),
        // Word's Spike (Ctrl+F3, Ctrl+Shift+F3; ⌘ on the Mac): the AutoText entry "Spike", so Quick
        // Parts and AutoText insert it without emptying it, as in Word.
        CommandSpec::new("edit.spike", "Spike", "Editing", spike).key("Mod+F3").when(has_text_sel),
        CommandSpec::new("edit.insertSpike", "Insert Spike", "Editing", insert_spike).key("Mod+Shift+F3").when(|s| {
            if s.math.is_some() {
                Some("leave the equation first")
            } else if s.building_blocks.contains_key(SPIKE) {
                None
            } else {
                Some("the Spike is empty")
            }
        }),
        CommandSpec::new("edit.paste", "Paste", LINKED_CLIPBOARD_LOCATION, paste)
            .key("Mod+V / Shift+Insert")
            .params(r#"{"text"?: string, "html"?: string, "rtf"?: string, "privateClipboard"?: bool}"#),
        CommandSpec::new("edit.pasteNestedTable", "Paste as Nested Table", "Home › Clipboard › Paste", paste_nested)
            .params(r#"{"text"?: string, "html"?: string, "rtf"?: string, "privateClipboard"?: bool} (a copied table with the caret in a table cell nests in that cell; Paste instead inserts its rows or overwrites the cells from the caret's)"#),
        CommandSpec::new("edit.pasteText", "Paste: Keep Text Only", "Home › Clipboard › Paste", paste_text)
            .params(r#"{"text"?: string}"#)
            .key("Mod+Shift+Alt+V"),
        CommandSpec::new("edit.pasteMerge", "Paste: Merge Formatting", "Home › Clipboard › Paste", paste_merge)
            .params(r#"{"text"?: string, "html"?: string, "rtf"?: string, "privateClipboard"?: bool}"#),
        CommandSpec::new("edit.clipboardPane", "Clipboard Pane", "Home › Clipboard", |s, v| {
            let on = p::toggle(v, s.view.clipboard_pane)?;
            s.view.clipboard_pane = on;
            Ok(json!({"value": on, "count": s.clip_history.len()}))
        })
        .params(r#"{"value"?: bool}"#)
        .pure(),
        CommandSpec::new("edit.clipboardOptions", "Clipboard Options", "Home › Clipboard › Clipboard Pane › Options", clipboard_options)
            .params(r#"{"showAutomatically"?: bool, "showOnCopyTwice"?: bool, "collectWithoutShowing"?: bool, "showStatus"?: bool}"#)
            .pure(),
        CommandSpec::new("edit.clipboardItems", "Clipboard Items", "Home › Clipboard › Clipboard Pane", |s, _| Ok(s.clip_history.describe())).pure(),
        CommandSpec::new("edit.pasteClipboardItem", "Paste Clipboard Item", "Home › Clipboard › Clipboard Pane", paste_clip_item)
            .params(r#"{"index": n (0 = newest)}"#)
            .when(has_clips),
        CommandSpec::new("edit.pasteAllClipboard", "Paste All", "Home › Clipboard › Clipboard Pane", paste_all_clips).when(has_clips),
        CommandSpec::new("edit.deleteClipboardItem", "Delete Clipboard Item", "Home › Clipboard › Clipboard Pane", |s, v| {
            let i = clip_index(s, v)?;
            s.clip_history.items.remove(i);
            Ok(s.clip_history.describe())
        })
        .params(r#"{"index": n (0 = newest)}"#)
        .when(has_clips)
        .pure(),
        CommandSpec::new("edit.clearClipboard", "Clear All", "Home › Clipboard › Clipboard Pane", |s, _| {
            s.clip_history.items.clear();
            Ok(s.clip_history.describe())
        })
        .pure(),
        CommandSpec::new("edit.find", "Find", "Home › Editing", find)
            .key("Mod+F")
            .params(r#"{"text": string, "matchCase"?: bool, "wholeWord"?: bool, "matchPrefix"?: bool, "matchSuffix"?: bool, "ignorePunct"?: bool, "ignoreSpace"?: bool, "soundsLike"?: bool (Sounds like (English): words with the same Soundex code as the one-word query), "allWordForms"?: bool (Find all word forms (English): any inflection of the query's words; Replace writes the replacement in each match's form) — both imply whole words and ignore case, exclusive with each other and with wildcards, ignored by regex, "matchDiacritics"?: bool (default true; false: é finds e, Hebrew points and Arabic harakat are skipped), "matchKashida"?: bool (default true; false skips the tatweel), "matchAlefHamza"?: bool (default true; false: أ إ آ ٱ find ا) — the three apply to a normal search, not wildcards or regex, "wildcards"?: bool, "special"?: bool (^p ^t ^# … codes, default true), "regex"?: bool, "format"?: {"bold"?, "italic"?, "underline"?: bool, "font"?: string, "size"?: pt, "color"?: "RRGGBB|auto", "highlight"?: name|"none", "style"?: name, "strikethrough"?, "doubleStrikethrough"?, "superscript"?, "subscript"?, "smallCaps"?, "allCaps"?, "hidden"?: bool, "alignment"?: "left|center|right|justify", "outlineLevel"?: 0 (Body Text)..9, "language"?: tag} | null (No Formatting; text may be empty to find by format alone), "replaceFormat"?: {same} | null}"#)
            .pure(),
        CommandSpec::new("edit.findSelectAll", "Find In", "Home › Editing › Find › Find In", find_select_all)
            .params(r#"{"text"?: string, …options of edit.find, "story"?: "main" (default) | "headersFooters"} — selects every match in that story as separate pieces (edits and formatting then act on each, one undo step), as Word's Find In does. "headersFooters" takes the header or footer the caret is in, else the first one with a match; pieces are in one story, so matches in other headers and footers are counted in "inOtherStories", not selected. No match leaves the selection as it was. Returns {"count": n (matches selected), "inOtherStories"?: n}"#)
            .pure(),
        CommandSpec::new("edit.advancedFind", "Advanced Find", "Home › Editing › Find", advanced_find)
            .params(r#"{"text"?: string, …options of edit.find, "in"?: "main|selection", "highlight"?: bool}"#)
            .pure(),
        CommandSpec::new("edit.findNext", "Find Next", "Home › Editing › Find", |s, v| {
            read_opts(s, v)?;
            step(s, 1)
        })
        // Elsewhere Ctrl+Page Down is Next by the browse object (`nav.browseNext`), Find by default,
        // and Ctrl+G is Go To (`edit.goto`), as Word for Windows binds it.
        .key(super::mac_or("Mod+G / Shift+F4 / Mod+PageDown", "Shift+F4 / Mod+Alt+Y"))
        .params(r#"{"text"?: string, "matchCase"?: bool, "wholeWord"?: bool, "regex"?: bool, "format"?: {…} | null (as edit.find)}"#)
        .pure(),
        CommandSpec::new("edit.findPrevious", "Find Previous", "Home › Editing › Find", |s, v| {
            read_opts(s, v)?;
            step(s, -1)
        })
        // Elsewhere Ctrl+Shift+G is Word Count and Ctrl+Page Up is Previous by the browse
        // object (`nav.browsePrevious`), Find by default.
        .key(super::mac_or("Mod+Shift+G / Mod+PageUp", ""))
        .params(r#"{"text"?: string, "matchCase"?: bool, "wholeWord"?: bool, "regex"?: bool, "format"?: {…} | null (as edit.find)}"#)
        .pure(),
        CommandSpec::new("edit.replace", "Replace", "Home › Editing", replace).params(
            r#"{"text": string, "with": string, …options of edit.replaceAll} — Word's Replace button: replaces the match only when it is already selected, then selects the next one. The first call on a caret replaces nothing; call again to replace the selected match, or use edit.replaceAll for every match. Returns {"replaced": 0 | 1, "remaining": n, "selected": {start, end} | null}"#,
        ),
        // Ctrl+H, Home › Replace: the Find and Replace dialog on its Replace tab (#712). Opening
        // it changes nothing, so it is its own command and never marks the document edited.
        CommandSpec::new("edit.findReplace", "Find and Replace", "Home › Editing", |s, v| {
            let tab = match p::str(v, "tab").unwrap_or("replace") {
                t @ ("find" | "replace" | "goto") => t,
                other => return Err(CmdError::Params(format!("`tab` is find, replace or goto, not `{other}`"))),
            };
            s.push_ui_request(json!({"open": tab}));
            Ok(json!({"open": tab}))
        })
        // Word for Mac's own key is ⌃H.
        .key(super::mac_or("Mod+H / Ctrl+H", "Mod+H"))
        .params(r#"{"tab"?: "find|replace|goto" (default replace)}"#)
        .pure(),
        CommandSpec::new("edit.replaceAll", "Replace All", "Home › Editing › Replace", replace_all)
            .params(r#"{"text": string, "with": string (^p ^t ^& ^c …; \\1 with wildcards; with regex also $1 ${n} ${name} $0 $$ \\1 \\n (paragraph mark) \\t), "format"?, "replaceFormat"?: {…} | null (Replace with's formatting; empty `with` keeps the text and only formats it), …options of edit.find}; replaces in the main text, headers, footers, footnotes, endnotes and text boxes, wherever the caret is; with AutoFormat's smart quotes on, a " or ' typed in `with` goes in curly by the character before it, as typing does, except with regex or special: false (taken as written); ^034 and ^039 stay straight; a match that already reads so, curled the same kind, is left and not counted"#),
        // Word for Windows binds Ctrl+G to Go To (Ctrl+G first, so menus and tooltips show it);
        // on the Mac Cmd+G is Find Next, as in Word for Mac.
        CommandSpec::new("edit.goto", "Go To", "Home › Editing › Find", goto)
            .key(super::mac_or("Mod+Alt+G / F5", "Mod+G / F5 / Mod+Alt+G"))
            .params(r#"{"page"?: n, "pageBy"?: int (pages forward, negative back, from the caret's page), "bookmark"?: string (selects its text), "paragraph"?: n} | {"location": string (Go To box text, at most 64 chars: n or pN page N, +n / -n pages from the caret, pNsM or sMpN the page numbered N in section M, sM the start of section M, lN line N; case and spaces ignored; empty opens the dialog)} | {"what": "page|section|line|bookmark|comment|footnote|endnote|field|table|graphic|equation|object|heading", "n"?: n (1-based, clamped), "by"?: int (+k after / -k before the selection; neither = Next), "name"?: string (bookmark; comment reviewer; field type such as PAGE)}; none opens Find and Replace on its Go To tab"#)
            .pure(),
        CommandSpec::new("edit.goBack", "Go Back", "Navigation", |s, _| {
            let p = s.go_back().ok_or_else(|| CmdError::Failed("no edits to go back to yet".into()))?;
            s.sel = Selection::caret(p);
            s.goal_x = None;
            sel_result(s)
        })
        .key("Shift+F5 / Mod+Alt+Z")
        .pure(),
        CommandSpec::new("edit.formatPainter", "Format Painter", "Home › Clipboard", painter).params(r#"{"sticky"?: bool}"#).pure(),
        CommandSpec::new("edit.copyFormat", "Copy Formatting", "Home › Clipboard", |s, _| {
            // One format buffer, as in Word: Copy Formatting replaces an armed Format Painter.
            // A selected shape's fill, outline and effects, as the Format Painter picks them.
            if let Some(format) = painter_shape(s).and_then(|(_, o)| ShapeFormat::of(&o)) {
                s.painter = None;
                s.shape_painter = Some((format, false));
                return sel_result(s);
            }
            s.painter = None;
            s.shape_painter = None;
            s.copied_format = Some(picked_format(s));
            sel_result(s)
        })
        .key(copy_format_shortcut(cfg!(target_arch = "wasm32")))
        .pure(),
        CommandSpec::new("edit.pasteFormat", "Paste Formatting", "Home › Clipboard", paste_format).key("Mod+Shift+V"),
    ]
}

fn copy(s: &mut Session, _: &Value) -> CmdResult {
    // The same selection copied again with nothing changed in between: Ctrl+C pressed twice.
    let key = (s.sel.clone(), s.document_id(), s.rev());
    let twice = s.last_copy.as_ref() == Some(&key);
    let plain_range = super::table::selected_table(s).is_none() && s.cell_range().is_none();
    let mut r = copy_with(s)?;
    s.last_copy = Some(key);
    // A plain text range copied: Paste Special > Paste link can point back at it.
    let (start, end) = s.sel.ordered();
    if plain_range && start != end && start.story == end.story && s.clipboard.is_some() {
        s.clipboard_link = Some(super::paste::ClipboardLink { doc: s.document_id(), start, end, bookmark: None });
    }
    if twice && s.prefs.clipboard.show_on_copy_twice {
        s.view.clipboard_pane = true;
        r["pane"] = json!(true);
    }
    Ok(r)
}

/// The Clipboard pane's Options: set the given ones, report all four.
fn clipboard_options(s: &mut Session, v: &Value) -> CmdResult {
    let mut o = s.prefs.clipboard.clone();
    for (key, field) in [
        ("showAutomatically", &mut o.show_automatically),
        ("showOnCopyTwice", &mut o.show_on_copy_twice),
        ("collectWithoutShowing", &mut o.collect_without_showing),
        ("showStatus", &mut o.show_status),
    ] {
        match v.get(key) {
            None => {}
            Some(Value::Bool(b)) => *field = *b,
            Some(_) => return Err(CmdError::Params(format!("{key} must be true or false"))),
        }
    }
    s.prefs.clipboard = o;
    let o = &s.prefs.clipboard;
    Ok(json!({
        "showAutomatically": o.show_automatically,
        "showOnCopyTwice": o.show_on_copy_twice,
        "collectWithoutShowing": o.collect_without_showing,
        "showStatus": o.show_status,
    }))
}

/// Put a copy or cut on the clipboard and, as the Clipboard pane's Options say, collect it in
/// the pane: what Copy and Cut return, with `collected` ("Item N of 24") when the status shows
/// and `pane` when collecting opened the pane.
pub(crate) fn take_copy(s: &mut Session, f: Fragment) -> Value {
    s.clipboard_text = f.clipboard_text();
    let o = s.prefs.clipboard.clone();
    let collected = (s.view.clipboard_pane || o.collect_without_showing) && s.clip_history.push(&f, &s.clipboard_text);
    s.clipboard = Some(f);
    s.clipboard_source = Some(s.document_id());
    // Only Copy of a plain text range says where it came from (see `copy`).
    s.clipboard_link = None;
    let mut r = copy_result(s);
    if collected {
        let n = s.clip_history.len();
        if o.show_status {
            r["collected"] = json!({"item": n, "of": CLIP_MAX_ITEMS});
        }
        if o.show_automatically && n >= 2 && !s.view.clipboard_pane {
            s.view.clipboard_pane = true;
            r["pane"] = json!(true);
        }
    }
    r
}

/// Copy: the selection's fragment ([`selection_fragment`]) onto the clipboard.
fn copy_with(s: &mut Session) -> CmdResult {
    // Part of the equation being edited copies as an equation of its own.
    if let Some(f) = super::equation::selected_fragment(s) {
        return Ok(take_copy(s, f));
    }
    match selection_fragment(s) {
        Some(f) => Ok(take_copy(s, f)),
        None => Ok(json!({"text": ""})),
    }
}

/// What Copy would put on the clipboard for the current selection; `None` when nothing is
/// selected (a caret, and no whole table cells). Print Selection prints this.
pub(crate) fn selection_fragment(s: &Session) -> Option<Fragment> {
    selection_fragment_in(s, &s.doc)
}

/// [`selection_fragment`] taken from `doc`, a copy of the session's document with the same
/// structure (its fields refreshed for output, say).
pub(crate) fn selection_fragment_in(s: &Session, doc: &wordcraft_doc::Document) -> Option<Fragment> {
    let whole = super::table::selected_table(s);
    let (a, b) = s.sel.ordered();
    // Whole table cells selected copy as a table, even empty ones (their selection has no
    // length): the whole table, or a table of just the selected rows or cells (#1744).
    let table = match (&whole, s.cell_range()) {
        (Some(tp), _) => doc.copy_block(a.story, tp),
        (None, Some(r)) => doc.copy_table_cells(r.story, &r.table, r.rows, r.cols),
        (None, None) => None,
    };
    match table {
        Some(f) => Some(f),
        None if a == b => None,
        None => Some(doc.copy_range(&a, &b)),
    }
}

/// What Copy and Cut return: the clipboard's text, and the copy as HTML (equations as MathML,
/// #816) and as RTF for the host to put on the system clipboard too, so other programs keep the
/// formatting; and for a copy of one equation alone, its MathML (#1297).
pub(crate) fn copy_result(s: &mut Session) -> Value {
    (s.clipboard_html, s.clipboard_rtf) = match &s.clipboard {
        Some(f) => {
            // The source document's pictures go along as data: URIs, so a paste into another
            // document (or another program) keeps them.
            let mut d = f.to_document_with_media(&s.doc);
            // The session's styles, so a paragraph's style shading reaches the RTF too (#6157).
            d.styles = s.doc.styles.clone();
            let rtf = wordcraft_formats::rtf::export(&d);
            let lists = clipboard_lists(s, &mut d);
            (wordcraft_formats::html::export_fragment(&d, lists), rtf)
        }
        None => (String::new(), String::new()),
    };
    let mut r = json!({"text": s.clipboard_text});
    for (k, v) in [("html", &s.clipboard_html), ("rtf", &s.clipboard_rtf)] {
        if !v.is_empty() {
            r[k] = json!(v);
        }
    }
    // A copy of one equation alone, as MathML for the clipboard formats equation editors read
    // ("MathML" on Windows, `public.mathml.presentation` on macOS; #1297). Word looks for them
    // before anything else when it pastes; a copy with text around the equation doesn't offer
    // them, so pasting it keeps the text.
    if let Some((linear, display)) = s.clipboard.as_ref().and_then(|f| f.sole_equation()) {
        r["mathml"] = json!(wordcraft_formats::mathml::linear_to_mathml(linear, display));
    }
    r
}

/// Gives `d`, the copy as a document, the source's styles and list definitions for the HTML Copy
/// puts on the system clipboard, so its numbered and bulleted paragraphs stay lists when another
/// program pastes them (Word turns the HTML list back into numbering); and returns the source's
/// list counters where the copy starts, so each copied item keeps the number the page shows for
/// it: a copy of items 3 and 4 reads 3 and 4, as Word's does. The copy's paragraphs are the
/// source's from its first on, in order (whole tables, or the paragraphs of the cells it spans),
/// so counting on through them gives each one its number there, in the body, a table cell or any
/// other story.
fn clipboard_lists(s: &Session, d: &mut wordcraft_doc::Document) -> wordcraft_doc::numbering::Counters {
    d.styles = s.doc.styles.clone();
    d.numbering = s.doc.numbering.clone();
    let (a, _) = s.sel.ordered();
    let mut counters = wordcraft_doc::numbering::Counters::default();
    let owners = wordcraft_doc::numbering::ListOwners::new(&s.doc.styles, &s.doc.numbering);
    for path in s.doc.para_paths(a.story).into_iter().take_while(|p| *p != a.path) {
        if let Some(p) = s.doc.para(a.story, &path) {
            wordcraft_formats::model::count_list_para(&s.doc, &owners, p, &mut counters);
        }
    }
    counters
}

fn cut(s: &mut Session, _: &Value) -> CmdResult {
    let whole = super::table::selected_table(s);
    let r = copy_with(s)?;
    // Part of the equation being edited: it comes out of the equation.
    if super::equation::cut_selected(s)? {
        return Ok(r);
    }
    // A whole table selected: Cut removes the table, as Delete Table does (#1744). With Track
    // Changes on, the cut below marks its text deleted (a tracked cut may become a move).
    if !s.doc.settings.track_changes
        && let Some(tp) = &whole
    {
        super::table::delete_table_at(s, tp)?;
        super::controls::restore_placeholder(s)?;
        return Ok(r);
    }
    // Whole rows or some cells: their text goes, the rows and cells stay, as in Word.
    if whole.is_none()
        && let Some(range) = s.cell_range().cloned()
    {
        super::table::clear_range_cells(s, &range)?;
        super::controls::restore_placeholder(s)?;
        return Ok(r);
    }
    // A tracked cut of a paragraph or sentence may become a move when pasted.
    if !super::moves::cut_tracked(s)? {
        let (a, b) = s.sel.ordered();
        let smart = super::smart_space::whole_words(s, &a, &b);
        delete_selection(s)?;
        if smart {
            super::smart_space::after_delete(s)?;
        }
    }
    super::controls::restore_placeholder(s)?;
    Ok(r)
}

/// The AutoText entry the Spike collects into.
const SPIKE: &str = "Spike";

/// Ctrl+F3: cut the selection to the end of the Spike. The clipboard is left alone.
fn spike(s: &mut Session, _: &Value) -> CmdResult {
    let (a, b) = s.sel.ordered();
    // Column selection collapses the selection before the command runs.
    if a == b {
        return Err(CmdError::Disabled("edit.spike: nothing is selected".into()));
    }
    let piece = s.doc.copy_range(&a, &b);
    if piece.blocks.is_empty() {
        return Err(CmdError::Disabled("edit.spike: this selection can't be collected".into()));
    }
    delete_selection(s)?;
    super::controls::restore_placeholder(s)?;
    s.building_blocks.entry(SPIKE.to_string()).or_default().append_piece(piece);
    sel_result(s)
}

/// Ctrl+Shift+F3: insert everything the Spike collected, in order, and empty it.
fn insert_spike(s: &mut Session, _: &Value) -> CmdResult {
    let frag = s.building_blocks.get(SPIKE).cloned().ok_or_else(|| CmdError::Disabled("edit.insertSpike: the Spike is empty".into()))?;
    super::paste::insert(s, frag)?;
    s.building_blocks.remove(SPIKE);
    sel_result(s)
}

/// Paste does what File › Options › Advanced › Cut, copy, and paste says for where the clipboard's
/// content came from: this document, another open document or another program. A picture alone
/// always pastes as the picture.
fn paste(s: &mut Session, v: &Value) -> CmdResult {
    let choice = match super::paste::own_copy(s, v) {
        Some(f) if f.plain_text().chars().all(|c| c == wordcraft_doc::para::OBJ || c.is_whitespace()) => PasteDefault::KeepSource,
        // A copy whose source this session doesn't know counts as from this document.
        Some(_) if s.clipboard_source.is_none_or(|d| d == s.document_id()) => s.prefs.paste_within,
        Some(_) => s.prefs.paste_between,
        None if ["text", "html", "rtf"].iter().all(|k| p::str(v, k).is_none_or(str::is_empty)) => PasteDefault::KeepSource,
        // Keep Text Only needs the text: rich content without it keeps its formatting.
        None if s.prefs.paste_other == PasteDefault::TextOnly && p::str(v, "text").is_none_or(str::is_empty) => PasteDefault::KeepSource,
        None => s.prefs.paste_other,
    };
    // A copied table over selected cells overwrites them from the top-left (#6739); anything else
    // replaces the cells' contents.
    if s.cell_range().is_some() {
        if choice != PasteDefault::TextOnly {
            let mut frag = super::paste::paste_fragment(s, v)?;
            if choice == PasteDefault::Merge {
                super::paste::merge_formatting(s, &mut frag);
            }
            if super::paste_cells::paste_over_selection(s, &frag)? {
                return sel_result(s);
            }
        }
        super::column::delete_cell_segments(s)?;
    }
    match choice {
        PasteDefault::KeepSource => paste_keep_source(s, v),
        PasteDefault::TextOnly => paste_text(s, v),
        PasteDefault::Merge => {
            let start = s.sel.ordered().0;
            if merge_into(s, v)? {
                super::smart_space::after_paste(s, &start)?;
            }
            sel_result(s)
        }
    }
}

/// Keep Source Formatting: our own copy while the system clipboard still holds it, else another
/// program's HTML or RTF (#687). The system clipboard's text has none, so it pastes as Keep Text
/// Only does.
fn paste_keep_source(s: &mut Session, v: &Value) -> CmdResult {
    let start = s.sel.ordered().0;
    let own = super::paste::own_copy(s, v).is_some();
    match super::paste::paste_content(s, v)? {
        super::paste::Pasted::Fragment(frag) => {
            if super::paste::overwrite_cells(s, &frag)? {
                return sel_result(s);
            }
            insert_copy(s, frag, own)?;
        }
        super::paste::Pasted::Text(text) => super::paste::insert_text(s, &text)?,
    }
    super::smart_space::after_paste(s, &start)?;
    sel_result(s)
}

/// Paste as Nested Table: like Paste with the source's formatting, but a copied table goes inside
/// the cell the caret is in instead of laying its rows or cells over the table (#6739).
fn paste_nested(s: &mut Session, v: &Value) -> CmdResult {
    let start = s.sel.ordered().0;
    match super::paste::paste_content(s, v)? {
        super::paste::Pasted::Fragment(frag) => super::paste::insert_as_is(s, frag)?,
        super::paste::Pasted::Text(text) => super::paste::insert_text(s, &text)?,
    }
    super::smart_space::after_paste(s, &start)?;
    sel_result(s)
}

/// Merge Formatting: the pasted text takes the destination's formatting, keeping its emphasis.
fn paste_merge(s: &mut Session, v: &Value) -> CmdResult {
    merge_into(s, v)?;
    sel_result(s)
}

/// Paste with Merge Formatting; whether it went in as text (rather than over table cells).
fn merge_into(s: &mut Session, v: &Value) -> Result<bool, CmdError> {
    let own = super::paste::own_copy(s, v).is_some();
    let mut frag = super::paste::paste_fragment(s, v)?;
    super::paste::merge_formatting(s, &mut frag);
    if super::paste::overwrite_cells(s, &frag)? {
        return Ok(false);
    }
    insert_copy(s, frag, own)?;
    Ok(true)
}

/// Paste a fragment at the selection. A table from WordCraft's own copy, with the caret in a
/// table cell, inserts rows or overwrites cells as Word's Paste does (#6739); one from another
/// program (a spreadsheet's or web page's HTML, RTF) nests in the cell as before.
fn insert_copy(s: &mut Session, frag: Fragment, own: bool) -> Result<(), CmdError> {
    if own { super::paste::insert(s, frag) } else { super::paste::insert_as_is(s, frag) }
}

/// Most items the Clipboard pane keeps.
pub const CLIP_MAX_ITEMS: usize = 24;
/// A copy bigger than this (estimated) is not collected (it still reaches the clipboard).
const CLIP_ITEM_BYTES: usize = 4 << 20;
/// All collected items together stay under this; the oldest go first.
const CLIP_TOTAL_BYTES: usize = 24 << 20;
/// Characters of preview per item.
const CLIP_PREVIEW_CHARS: usize = 120;

/// One item collected by Copy or Cut.
#[derive(Clone, Debug)]
pub struct ClipItem {
    pub fragment: Fragment,
    /// Its plain text.
    pub text: String,
    /// Rough memory use.
    bytes: usize,
}

impl ClipItem {
    /// One line of the item's text for a list: whitespace runs become one space, objects drop out.
    pub fn preview(&self) -> String {
        let words = self.text.split(|c: char| c.is_whitespace() || c == wordcraft_doc::para::OBJ).filter(|w| !w.is_empty());
        let mut out = String::new();
        let mut n = 0;
        for w in words {
            if !out.is_empty() {
                out.push(' ');
                n += 1;
            }
            for c in w.chars() {
                if n >= CLIP_PREVIEW_CHARS {
                    out.push('…');
                    return out;
                }
                out.push(c);
                n += 1;
            }
        }
        out
    }
}

/// Items collected by Copy and Cut during the session, newest first: the Clipboard pane
/// (Home › Clipboard). At most [`CLIP_MAX_ITEMS`]; oversized copies are skipped.
#[derive(Clone, Debug, Default)]
pub struct ClipHistory {
    items: Vec<ClipItem>,
}

impl ClipHistory {
    pub fn items(&self) -> &[ClipItem] {
        &self.items
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Collect a copy; whether it was added (a repeat of the newest item or an oversized copy
    /// isn't).
    pub(crate) fn push(&mut self, f: &Fragment, text: &str) -> bool {
        // Text plus per-paragraph overhead, plus the picture bytes the fragment keeps alive.
        let paras = text.matches('\n').count().saturating_add(f.blocks.len()).saturating_add(f.parts.len()).saturating_add(1);
        let media = f.media.values().map(|m| m.len()).fold(0, usize::saturating_add);
        let bytes = text.len().saturating_mul(2).saturating_add(paras.saturating_mul(256)).saturating_add(media);
        if bytes > CLIP_ITEM_BYTES || f.blocks.is_empty() {
            return false;
        }
        // Copying the same thing again doesn't add a second item.
        if self.items.first().is_some_and(|i| i.text == text && i.fragment == *f) {
            return false;
        }
        self.items.insert(0, ClipItem { fragment: f.clone(), text: text.to_string(), bytes });
        self.items.truncate(CLIP_MAX_ITEMS);
        while self.items.len() > 1 && self.items.iter().map(|i| i.bytes).sum::<usize>() > CLIP_TOTAL_BYTES {
            self.items.pop();
        }
        true
    }

    /// The items for agents and the pane, newest first.
    fn describe(&self) -> Value {
        Value::Array(
            self.items
                .iter()
                .enumerate()
                .map(|(i, it)| {
                    json!({
                        "index": i,
                        "preview": it.preview(),
                        "chars": it.text.chars().count(),
                        "objects": it.text.matches(wordcraft_doc::para::OBJ).count(),
                    })
                })
                .collect(),
        )
    }
}

fn has_clips(s: &Session) -> Option<&'static str> {
    if s.clip_history.is_empty() { Some("the Clipboard pane is empty") } else { None }
}

fn clip_index(s: &Session, v: &Value) -> Result<usize, CmdError> {
    let i = p::u64(v, "index").ok_or_else(|| CmdError::Params("`index` (number, 0 = newest) is required".into()))?;
    usize::try_from(i)
        .ok()
        .filter(|i| *i < s.clip_history.len())
        .ok_or_else(|| CmdError::Params(format!("no clipboard item {i} (there are {})", s.clip_history.len())))
}

/// Paste a collected item through the normal paste path. The clipboard itself stays as it was.
fn paste_clip(s: &mut Session, f: Fragment) -> CmdResult {
    let saved = s.clipboard.replace(f);
    let link = s.clipboard_link.take();
    let r = paste_keep_source(s, &json!({}));
    s.clipboard = saved;
    s.clipboard_link = link;
    r
}

fn paste_clip_item(s: &mut Session, v: &Value) -> CmdResult {
    let i = clip_index(s, v)?;
    let f = s.clip_history.items.get(i).map(|x| x.fragment.clone()).ok_or_else(|| CmdError::Params("no such clipboard item".into()))?;
    paste_clip(s, f)
}

/// Every collected item, in the order they were copied (one undo step).
fn paste_all_clips(s: &mut Session, _: &Value) -> CmdResult {
    let all: Vec<Fragment> = s.clip_history.items.iter().rev().map(|x| x.fragment.clone()).collect();
    if let [one] = all.as_slice() {
        return paste_clip(s, one.clone());
    }
    for f in all {
        // Each item goes in at the end of the one before: laid over the cells, one could
        // overwrite an earlier item or insert rows ahead of it.
        super::paste::insert_as_is(s, f)?;
    }
    sel_result(s)
}

fn paste_text(s: &mut Session, v: &Value) -> CmdResult {
    let text = match p::str(v, "text") {
        Some(t) => t.to_string(),
        None => s.clipboard.as_ref().map(Fragment::plain_text).unwrap_or_default(),
    };
    if text.is_empty() {
        return Err(CmdError::Failed("the clipboard is empty".into()));
    }
    let start = s.sel.ordered().0;
    super::paste_text(s, &text.replace("\r\n", "\r").replace('\n', "\r"))?;
    super::smart_space::after_paste(s, &start)?;
    sel_result(s)
}

/// One match: its range and, when asked for, the Replace with text filled in for it.
pub(crate) struct Found {
    pub a: Pos,
    pub b: Pos,
    pub rep: Option<String>,
    /// The match takes in some of a field's text (#5552). Its range then covers the whole
    /// field, and Replace leaves it alone: replacing it would delete the field.
    pub field: bool,
    /// With smart quotes on, the match already is its replacement with the quotes curled the
    /// same kind (a curly apostrophe a typed `'` found): Replace leaves it and doesn't count it.
    pub keep: bool,
}

/// A stretch of searched text: `len` bytes from `hay` are paragraph `para`'s bytes from `raw`.
/// A paragraph mark is a one-byte stretch at the paragraph's end (`mark`). A field's text
/// (`field`) is `len` bytes standing for the field's one object character at `raw`; `code` when
/// that is its code between the field's start and end marks, which `^d` takes whole.
struct Seg {
    hay: usize,
    para: usize,
    raw: usize,
    len: usize,
    mark: bool,
    field: bool,
    code: bool,
}

/// All matches of the find state in the current story. Text marked deleted by
/// Track Changes is no longer part of the document, so the search reads each
/// paragraph without it: a match lies within one stretch of live text, and word
/// boundaries and anchors see the neighbouring live text, not the deleted text.
/// Otherwise Replace would find its own deleted text again.
pub(crate) fn search(s: &Session, story: StoryRef) -> Result<Vec<(Pos, Pos)>, CmdError> {
    Ok(search_full(s, story, false)?.into_iter().map(|f| (f.a, f.b)).collect())
}

/// The stories a find-style command with its params searches (#3270): the caret's story; from
/// a footnote or an endnote the main text too, the way Word's Find reaches it. A `story`
/// parameter searches only that story, and a header, footer, comment or text box is searched
/// alone: their reach is the explicit `story` value.
pub(crate) fn reach_stories(s: &Session, v: &Value) -> Vec<StoryRef> {
    let story = super::story_param(s, v);
    let mut stories = vec![story];
    if v.get("story").is_none()
        && story != StoryRef::Body
        && let StoryRef::Part(id) = story
        && s.doc.parts.get(&id).is_some_and(|p| matches!(p.kind, wordcraft_doc::PartKind::Footnote | wordcraft_doc::PartKind::Endnote))
    {
        stories.push(StoryRef::Body);
    }
    stories
}

/// [`search`] over the given stories at once, in document order.
pub(crate) fn search_stories(s: &Session, stories: &[StoryRef]) -> Result<Vec<(Pos, Pos)>, CmdError> {
    let mut out = Vec::new();
    for story in stories {
        out.extend(search(s, *story)?);
    }
    out.sort();
    Ok(out)
}

fn find_opts(f: &crate::session::FindState, field_codes: bool) -> find_pattern::Opts {
    find_pattern::Opts {
        match_case: f.match_case,
        whole_word: f.whole_word,
        prefix: f.match_prefix,
        suffix: f.match_suffix,
        ignore_punct: f.ignore_punct,
        ignore_space: f.ignore_space,
        wildcards: f.wildcards,
        regex: f.regex,
        literal: f.literal,
        field_codes,
        fold: find_fold::Fold { diacritics: f.ignore_diacritics, kashida: f.ignore_kashida, alef_hamza: f.ignore_alef_hamza },
    }
}

/// [`search`], with the Replace with text of each match when `with_rep` (special codes, `^&`,
/// wildcard groups). A pattern that can match a paragraph mark (`^p`) reads runs of sibling
/// paragraphs as one text with a mark between them; otherwise each paragraph is read alone.
pub(crate) fn search_full(s: &Session, story: StoryRef, with_rep: bool) -> Result<Vec<Found>, CmdError> {
    search_matches(s, story, with_rep, false)
}

/// With smart quotes on, whether a quote typed in Replace with `pieces` is curled (#7307).
fn smart_replace(s: &Session, pieces: &[find_pattern::Piece]) -> bool {
    let ac = &s.prefs.autocorrect;
    ac.enabled && ac.smart_quotes && find_pattern::has_typed_quote(pieces)
}

/// The character in front of a match starting at `hay` byte `at`, as it will read: the previous
/// match's replacement's last character when `prev` (its end and that character) touches it. A
/// section mark starts a paragraph, so nothing is before it.
fn char_before(hay: &str, at: usize, prev: Option<(usize, Option<char>)>) -> Option<char> {
    match prev {
        Some((end, c)) if end == at => c,
        _ => hay.get(..at).and_then(|t| t.chars().next_back()),
    }
    .filter(|c| *c != find_pattern::SECT_MARK)
}

/// Find with no text and a format: each stretch of text with the format, with its Replace with
/// text when `with_rep`.
fn format_stretches(s: &Session, story: StoryRef, cond: &super::find_format::Cond, with_rep: bool) -> Vec<Found> {
    let f = &s.find;
    let opts = find_opts(f, s.view.field_codes);
    let pieces = find_pattern::resolve_names(find_pattern::parse_replace(&f.replace, &opts), &|_| None);
    let smart = smart_replace(s, &pieces);
    let out = cond.stretches(s, story, 100_000).into_iter().map(|(a, b)| {
        let rep = with_rep.then(|| {
            let para = s.doc.para_at(&a);
            let before = para.and_then(|p| p.text.get(..a.off)).and_then(|t| t.chars().next_back());
            let quotes = if smart { find_pattern::Quotes::Smart { before } } else { find_pattern::Quotes::Straight };
            find_pattern::expand(&pieces, para.and_then(|p| p.text.get(a.off..b.off)).unwrap_or(""), &|_| None, &s.clipboard_text, quotes)
        });
        Found { a, b, rep, field: false, keep: false }
    });
    out.collect()
}

/// Replace with `pieces` filled in for one match `found` (with `mode`'s own reading when set),
/// whether the match is kept as it is (already curled the same kind, #7307), and the character
/// that stands at the match's end once it is replaced (`before`, the one in front of it, when it
/// leaves nothing).
fn fill_replacement(
    s: &Session,
    pieces: Option<&[find_pattern::Piece]>,
    mode: Option<&super::find_forms::Mode>,
    smart: bool,
    found: &str,
    before: Option<char>,
    group: &dyn Fn(usize) -> Option<String>,
) -> (Option<String>, bool, Option<char>) {
    let quotes = if smart { find_pattern::Quotes::Smart { before } } else { find_pattern::Quotes::Straight };
    let rep = pieces.map(|pc| {
        let r = find_pattern::expand(pc, found, group, &s.clipboard_text, quotes);
        match mode {
            Some(md) => md.replacement(found, r),
            None => r,
        }
    });
    let keep = smart && rep.as_deref().is_some_and(|r| find_pattern::already_curled(found, r));
    let stays = if keep { found } else { rep.as_deref().unwrap_or(found) };
    let last = stays.chars().next_back().or(before);
    (rep, keep, last)
}

/// Find what compiled for the search: by `mode` (Sounds like, Find all word forms) when set, else
/// by the Find options `opts`.
fn compile_query(
    query: &str,
    opts: &find_pattern::Opts,
    mode: Option<&super::find_forms::Mode>,
) -> Result<(find_pattern::Compiled, regex_automata::meta::Regex), CmdError> {
    use regex_automata::{meta, util::syntax};
    let c = match mode {
        Some(m) => m.compile(query),
        None => find_pattern::compile(query, opts).map_err(CmdError::Params)?,
    };
    let re = meta::Regex::builder()
        .syntax(syntax::Config::new().case_insensitive(c.case_insensitive))
        .configure(meta::Config::new().nfa_size_limit(Some(1 << 20)))
        .build(&c.pattern)
        .map_err(|e| CmdError::Params(format!("bad pattern: {e}")))?;
    Ok((c, re))
}

/// Where the matched text Replace with reads ends, for a match ending at `hay` byte `me` (of
/// `hay_len`): the final story mark (after the last of `paras` paragraphs, searched when
/// `final_mark`) stays out of it.
fn match_text_end(segs: &[Seg], me: usize, hay_len: usize, paras: usize, final_mark: bool) -> usize {
    if final_mark && me == hay_len && segs.last().is_some_and(|sg| sg.mark && sg.para == paras.saturating_sub(1)) { me.saturating_sub(1) } else { me }
}

/// [`search_full`]. With `chain` (Replace All, which replaces every match), a quote typed in
/// Replace with curls by the previous match's replacement when the two touch; without it, by the
/// text as it is, since Replace changes only the selected match (#7307).
fn search_matches(s: &Session, story: StoryRef, with_rep: bool, chain: bool) -> Result<Vec<Found>, CmdError> {
    use regex_automata::Input;
    let f = &s.find;
    let cond = f.format.as_ref().map(|ff| super::find_format::compile(s, ff)).transpose()?;
    if f.query.is_empty() {
        // No text and a format: each stretch of text with the format.
        return Ok(cond.map(|cond| format_stretches(s, story, &cond, with_rep)).unwrap_or_default());
    }
    let opts = find_opts(f, s.view.field_codes);
    // Sounds like and Find all word forms (English) read Find what their own way.
    let mode = super::find_forms::Mode::of(f);
    let (c, re) = compile_query(&f.query, &opts, mode.as_ref())?;
    let pieces = with_rep.then(|| {
        let index = |name: &str| re.group_info().to_index(regex_automata::PatternID::ZERO, name);
        find_pattern::resolve_names(find_pattern::parse_replace(&f.replace, &opts), &index)
    });
    // "Straight quotes with smart quotes" curls a quote typed in Replace with (#7307).
    let smart = pieces.as_deref().is_some_and(|pc| smart_replace(s, pc));
    let paths = s.doc.para_paths(story);
    let show = super::fields::FieldShow::of(s, story);
    // The final story mark is searchable in normal Find, but cannot be deleted. Keep its
    // synthetic byte out of document positions and out of Replace with's matched text.
    let final_mark = c.spans_paras && !opts.wildcards && !opts.regex && !opts.literal;
    // Paragraphs read as one text: consecutive siblings when the pattern spans paragraphs.
    let mut chunks: Vec<std::ops::Range<usize>> = Vec::new();
    for i in 0..paths.len() {
        let joins =
            c.spans_paras && i > 0 && paths.get(i - 1).zip(paths.get(i)).is_some_and(|(x, y)| x.parent() == y.parent() && x.last() + 1 == y.last());
        match chunks.last_mut() {
            Some(r) if joins => r.end = i + 1,
            _ => chunks.push(i..i + 1),
        }
    }
    let mut out = Vec::new();
    let mut caps = re.create_captures();
    for chunk in chunks {
        let mut hay = String::new();
        let mut segs: Vec<Seg> = Vec::new();
        // Where the live text breaks (tracked-deleted text, or a paragraph edge when not spanning).
        let mut cuts: Vec<usize> = Vec::new();
        let last = chunk.end.saturating_sub(1);
        for i in chunk {
            let Some(p) = paths.get(i).and_then(|path| s.doc.para(story, path)) else {
                cuts.push(hay.len());
                continue;
            };
            let objs = search_objects(p, opts.field_codes, &show);
            let mut next_obj = 0;
            let mut expect = 0;
            for (r, ch) in p.run_ranges() {
                let Some(t) = p.text.get(r.clone()).filter(|_| ch.del.is_none()) else { continue };
                if t.is_empty() {
                    continue;
                }
                if r.start != expect {
                    cuts.push(hay.len());
                }
                // The run's text, each object as what Find sees of it; left-out pieces are skipped.
                let mut at = r.start;
                while at < r.end {
                    while objs.get(next_obj).is_some_and(|o| o.end <= at) {
                        next_obj += 1;
                    }
                    let obj = objs.get(next_obj).filter(|o| o.at < r.end);
                    let (piece_end, sentinel) = match obj {
                        Some(o) if o.at <= at => (o.end.min(r.end), o.ch),
                        Some(o) => (o.at, None),
                        None => (r.end, None),
                    };
                    let skip = obj.is_some_and(|o| o.at <= at) && sentinel.is_none();
                    // A field that shows text reads as that text (#5552).
                    if let Some((text, code)) = obj.filter(|o| o.at <= at).and_then(|o| o.text.as_ref()) {
                        segs.push(Seg { hay: hay.len(), para: i, raw: at, len: text.len(), mark: false, field: true, code: *code });
                        hay.push_str(text);
                    } else if !skip {
                        let Some(piece) = p.text.get(at..piece_end) else { break };
                        let len = piece.len();
                        match segs.last_mut() {
                            Some(sg) if !sg.mark && !sg.field && sg.para == i && sg.raw + sg.len == at && sg.hay + sg.len == hay.len() => {
                                sg.len += len
                            }
                            _ => segs.push(Seg { hay: hay.len(), para: i, raw: at, len, mark: false, field: false, code: false }),
                        }
                        match sentinel {
                            // Every sentinel is as long as the U+FFFC it stands for.
                            Some(c) if c.len_utf8() == len => hay.push(c),
                            _ => hay.push_str(piece),
                        }
                    }
                    at = piece_end;
                }
                expect = r.end;
            }
            if i < last || (final_mark && i == paths.len().saturating_sub(1)) {
                if expect != p.text.len() {
                    cuts.push(hay.len());
                }
                segs.push(Seg { hay: hay.len(), para: i, raw: p.text.len(), len: 1, mark: true, field: false, code: false });
                hay.push(if p.section.is_some() { find_pattern::SECT_MARK } else { find_pattern::PARA_MARK });
            }
        }
        let pos_of = |x: usize, end: bool| -> Option<Pos> {
            let k = segs.partition_point(|sg| if end { sg.hay + sg.len < x } else { sg.hay + sg.len <= x });
            let sg = segs.get(k)?;
            if (end && sg.hay >= x) || (!end && sg.hay > x) {
                return None;
            }
            if sg.mark && x > sg.hay && !(final_mark && sg.para == paths.len().saturating_sub(1)) {
                let path = paths.get(sg.para)?;
                return Some(Pos { story, path: path.with_last(path.last() + 1), off: 0 });
            }
            // A match starting or ending in a field's text takes in the whole field.
            let off = match (sg.field, end) {
                (true, false) => sg.raw,
                (true, true) => sg.raw + wordcraft_doc::para::OBJ.len_utf8(),
                (false, _) => sg.raw + if sg.mark { 0 } else { x - sg.hay },
            };
            Some(Pos { story, path: paths.get(sg.para)?.clone(), off })
        };
        // Whether hay bytes `a..b` take in some of a field's text: any of a field's result, or
        // part of a shown code (all of it, from its start mark to its end mark, is the field).
        let in_field = |a: usize, b: usize| {
            let k = segs.partition_point(|sg| sg.hay + sg.len <= a);
            segs.get(k..).unwrap_or(&[]).iter().take_while(|sg| sg.hay < b).any(|sg| sg.field && (!sg.code || a > sg.hay || b < sg.hay + sg.len))
        };
        cuts.push(hay.len());
        // With a Match option off, the search reads the paragraph folded once (#4800) and maps
        // each match back to the original characters.
        let folded = opts.folds().then(|| find_fold::fold(&hay, &cuts, opts.fold));
        let (searched, cuts) = match &folded {
            Some(fd) => (fd.text.as_str(), fd.cuts.clone()),
            None => (hay.as_str(), cuts),
        };
        // Conjoining Hangul Jamo read as their precomposed syllables (#5239): the search runs on
        // the canonical text, and each offset maps back to the searched text, then to the paragraph.
        let (canon, spans) = find_pattern::CanonicalHay::with_cuts(searched, &cuts);
        let text = canon.as_str();
        let orig = |x: usize, end: bool| -> Option<usize> {
            let x = canon.to_hay_offset(x)?;
            Some(match &folded {
                Some(fd) if end => fd.end(x),
                Some(fd) => fd.start(x),
                None => x,
            })
        };
        // Where the last match ends and the character that stands there once it is replaced.
        let mut prev_match: Option<(usize, Option<char>)> = None;
        let orig_range = |r: std::ops::Range<usize>| Some(orig(r.start, false)?..orig(r.end, true)?);
        for (from, cut) in spans {
            let mut input = Input::new(text).range(from..cut);
            loop {
                re.search_captures(&input, &mut caps);
                let Some(m) = caps.get_match() else { break };
                // Step past an empty match so the search moves on.
                let next = if m.is_empty() {
                    text.get(m.end()..).and_then(|t| t.chars().next()).map_or(m.end() + 1, |c| m.end() + c.len_utf8())
                } else {
                    m.end()
                };
                if next > input.end() {
                    break;
                }
                input.set_start(next);
                if m.is_empty() {
                    continue;
                }
                let (Some(ms), Some(me)) = (orig(m.start(), false), orig(m.end(), true)) else { continue };
                if mode.as_ref().is_some_and(|md| !md.keeps(hay.get(ms..me).unwrap_or(""))) {
                    continue;
                }
                let (Some(a), Some(b)) = (pos_of(ms, false), pos_of(me, true)) else { continue };
                // Text and a format: every character of the match has the format.
                if cond.as_ref().is_some_and(|c| !c.range_matches(s, &a, &b)) {
                    continue;
                }
                // Two matches in one field's text select the same whole field: one match.
                if out.last().is_some_and(|f: &Found| f.a == a && f.b == b) {
                    continue;
                }
                let field = in_field(ms, me);
                let end = match_text_end(&segs, me, hay.len(), paths.len(), final_mark);
                let found = hay.get(ms..end).unwrap_or("");
                // A quote curls by the character in front of the match as it will read: with
                // `chain`, the previous match's replacement when the two touch. A section mark
                // starts a paragraph.
                let before = char_before(&hay, ms, prev_match.filter(|_| chain));
                let group = |n: usize| caps.get_group(n).and_then(|g| hay.get(orig_range(g.range())?)).map(str::to_string);
                let (rep, keep, stays) = fill_replacement(s, pieces.as_deref(), mode.as_ref(), smart, found, before, &group);
                prev_match = Some((me, stays));
                out.push(Found { a, b, rep, field, keep });
                if out.len() >= 100_000 {
                    return Ok(out);
                }
            }
        }
    }
    Ok(out)
}

/// One stretch of a paragraph's text that Find reads as an object: `at..end`, read as `text`
/// (a field's text, and whether that is its code), else as the sentinel `ch`, or left out of the
/// searched text when both are `None`.
struct SearchObj {
    at: usize,
    end: usize,
    ch: Option<char>,
    text: Option<(String, bool)>,
}

/// What Find sees of each object in `p`, in text order: drawings stay U+FFFC (`^g`), note marks
/// and fields become their sentinels (`^f`, `^e`, `^d`), bookmark, comment, permission and
/// content-control anchors are not there at all (a word with a bookmark in it is still found,
/// as in Word). A range field shows as a start and an end sentinel while field codes are shown,
/// with its result (and any field nested in it) left out, so `^d` takes the outermost field
/// whole; hidden, its markers are left out and its result is searched as text. Fields are
/// paired within the paragraph: a range field running on into the next paragraph is left open.
/// A simple field reads as what it shows ([`super::fields::FieldShow`], #5552): its result text,
/// or its code (without the braces drawn around it) between the start and end sentinels while it
/// shows its code, so no match crosses its edge then; one that shows no
/// searchable text is the `^d` sentinel.
fn search_objects(p: &wordcraft_doc::Paragraph, field_codes: bool, show: &super::fields::FieldShow) -> Vec<SearchObj> {
    use wordcraft_doc::para::NoteKind;
    const W: usize = '\u{FFFC}'.len_utf8();
    let mut out: Vec<SearchObj> = Vec::new();
    let mut depth: usize = 0;
    for (at, o) in p.objects_with_offsets() {
        let end = at + W;
        if field_codes {
            match o {
                InlineObject::FieldStart { .. } => {
                    depth = depth.saturating_add(1);
                    if depth == 1 {
                        out.push(SearchObj { at, end, ch: Some(find_pattern::FIELD_START), text: None });
                    }
                    continue;
                }
                InlineObject::FieldEnd if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        // Everything since the start (the result) is left out.
                        if let Some(start) = out.last().map(|s| s.end)
                            && start < at
                        {
                            out.push(SearchObj { at: start, end: at, ch: None, text: None });
                        }
                        out.push(SearchObj { at, end, ch: Some(find_pattern::FIELD_END), text: None });
                    }
                    continue;
                }
                _ if depth > 0 => continue,
                _ => {}
            }
        }
        let text = show.read(o).map(|t| match t {
            // The field's begin and end marks stand where layout draws the braces: the braces are
            // not characters, and no match runs across the marks (as measured in Word).
            super::fields::FieldText::Code(instr) => (format!("{}{instr}{}", find_pattern::FIELD_START, find_pattern::FIELD_END), true),
            super::fields::FieldText::Shown(t) => (t, false),
        });
        let ch = match o {
            InlineObject::NoteRef { kind: NoteKind::Footnote, .. } => Some(find_pattern::FOOTNOTE_MARK),
            InlineObject::NoteRef { .. } => Some(find_pattern::ENDNOTE_MARK),
            InlineObject::Field { .. } => Some(find_pattern::FIELD_MARK),
            o if o.is_drawing() => Some('\u{FFFC}'),
            o if o.is_marker() => None,
            _ => Some(find_pattern::OBJ_MARK),
        };
        out.push(SearchObj { at, end, ch, text });
    }
    // A range field still open at the paragraph's end: its result here is left out too.
    if depth > 0
        && let Some(start) = out.iter().rev().find(|s| s.ch == Some(find_pattern::FIELD_START)).map(|s| s.end)
        && start < p.text.len()
    {
        out.push(SearchObj { at: start, end: p.text.len(), ch: None, text: None });
    }
    out
}

fn read_opts(s: &mut Session, v: &Value) -> Result<(), CmdError> {
    // Checked before anything changes, so bad formatting leaves the search as it was.
    let format = super::find_format::read(s, v, "format")?;
    let replace_format = super::find_format::read(s, v, "replaceFormat")?;
    // A new search changes what Reading Highlight marks.
    s.find.highlights = None;
    let stale = s.rev().wrapping_sub(1);
    if let Some((rev, _)) = &mut s.find.results_revision {
        *rev = stale;
    }
    if let Some(t) = p::str(v, "text") {
        s.find.query = t.to_string();
        // Finding new text makes Find the browse object again, as in Word.
        s.find.browse = super::browse::BrowseObject::Find;
    }
    if let Some(f) = format {
        s.find.format = f;
        s.find.browse = super::browse::BrowseObject::Find;
    }
    if let Some(f) = replace_format {
        s.find.replace_format = f;
    }
    if let Some(b) = p::bool(v, "matchCase") {
        s.find.match_case = b;
    }
    if let Some(b) = p::bool(v, "wholeWord") {
        s.find.whole_word = b;
    }
    if let Some(b) = p::bool(v, "regex") {
        s.find.regex = b;
    }
    if let Some(b) = p::bool(v, "wildcards") {
        s.find.wildcards = b;
        if b {
            s.find.sounds_like = false;
            s.find.all_word_forms = false;
        }
    }
    // Sounds like and Find all word forms exclude each other and wildcards, as in Word.
    if let Some(b) = p::bool(v, "soundsLike") {
        s.find.sounds_like = b;
        if b {
            s.find.all_word_forms = false;
            s.find.wildcards = false;
        }
    }
    if let Some(b) = p::bool(v, "allWordForms") {
        s.find.all_word_forms = b;
        if b {
            s.find.sounds_like = false;
            s.find.wildcards = false;
        }
    }
    if let Some(b) = p::bool(v, "special") {
        s.find.literal = !b;
    }
    if let Some(b) = p::bool(v, "matchPrefix") {
        s.find.match_prefix = b;
    }
    if let Some(b) = p::bool(v, "matchSuffix") {
        s.find.match_suffix = b;
    }
    if let Some(b) = p::bool(v, "ignorePunct") {
        s.find.ignore_punct = b;
    }
    if let Some(b) = p::bool(v, "ignoreSpace") {
        s.find.ignore_space = b;
    }
    // Word's Match Diacritics / Kashida / Alef Hamza (#4800): on by default (exact search).
    if let Some(b) = p::bool(v, "matchDiacritics") {
        s.find.ignore_diacritics = !b;
    }
    if let Some(b) = p::bool(v, "matchKashida") {
        s.find.ignore_kashida = !b;
    }
    if let Some(b) = p::bool(v, "matchAlefHamza") {
        s.find.ignore_alef_hamza = !b;
    }
    if let Some(t) = p::str(v, "with") {
        s.find.replace = t.to_string();
    }
    Ok(())
}

/// Whether the call searches: it gives Find what's text or formatting.
fn searches(v: &Value) -> bool {
    p::str(v, "text").is_some() || v.get("format").is_some_and(Value::is_object)
}

fn find(s: &mut Session, v: &Value) -> CmdResult {
    read_opts(s, v)?;
    if !searches(v) {
        // Word's Ctrl+F: the Navigation pane with its search box ready to type in (#712); the
        // Find and Replace dialog is Advanced Find.
        s.view.nav_pane = true;
        s.push_ui_request(json!({"focus": "navSearch"}));
        return Ok(json!({"count": s.find.results.len()}));
    }
    let stories = reach_stories(s, v);
    s.find.scope = Some(stories.clone());
    s.find.results = search_stories(s, &stories)?;
    s.find.results_revision = Some((s.rev(), stories));
    s.find.results_selection = None;
    s.find.from_pane = true;
    // Select the first match after the caret.
    let caret = s.sel.focus.clone();
    let idx = s.find.results.iter().position(|(a, _)| *a >= caret).unwrap_or(0);
    s.find.current = idx;
    if let Some((a, b)) = s.find.results.get(idx).cloned() {
        s.sel = Selection { anchor: a, focus: b };
    }
    Ok(json!({
        "count": s.find.results.len(),
        "matches": s.find.results.iter().take(200).map(|(a, b)| json!({"start": pos_json(a), "end": pos_json(b)})).collect::<Vec<_>>(),
    }))
}

/// The status line after Find In: how many matches it selected.
pub fn find_in_message(count: usize) -> String {
    format!("Found {count} items matching this criterion.")
}

/// Find and Replace › Find In: every match of Find what (with the current options) in the main
/// document or in the headers and footers, selected as separate pieces, as in Word.
fn find_select_all(s: &mut Session, v: &Value) -> CmdResult {
    need_query(s, v)?;
    let headers_footers = match p::str(v, "story").unwrap_or("main") {
        "main" => false,
        "headersFooters" => true,
        other => return Err(CmdError::Params(format!("`story` is main or headersFooters, not `{other}`"))),
    };
    read_opts(s, v)?;
    let (found, others) = if headers_footers {
        use wordcraft_doc::PartKind;
        let mut per_story = Vec::new();
        for (id, part) in &s.doc.parts {
            if matches!(part.kind, PartKind::Header | PartKind::Footer) {
                let found = search(s, StoryRef::Part(*id))?;
                if !found.is_empty() {
                    per_story.push((StoryRef::Part(*id), found));
                }
            }
        }
        // The header or footer being edited, else the first with a match.
        let at = per_story.iter().position(|(story, _)| *story == s.sel.focus.story).unwrap_or(0);
        let others: usize = per_story.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, (_, f))| f.len()).sum();
        let found = if per_story.is_empty() { Vec::new() } else { per_story.swap_remove(at).1 };
        (found, others)
    } else {
        (search(s, StoryRef::Body)?, 0)
    };
    let count = found.len();
    super::multisel::set_pieces(s, found)?;
    s.status = find_in_message(count);
    let mut out = json!({"count": count});
    if others > 0
        && let Value::Object(m) = &mut out
    {
        m.insert("inOtherStories".into(), json!(others));
    }
    Ok(out)
}

/// Find in the classic dialog: every match in the body or the selection, optionally highlighted while you read.
fn advanced_find(s: &mut Session, v: &Value) -> CmdResult {
    if !searches(v) && v.get("highlight").is_none() && v.get("format").is_none() {
        s.push_ui_request(json!({"open": "find"}));
        return Ok(json!({"count": s.find.results.len()}));
    }
    read_opts(s, v)?;
    let within = match p::str(v, "in").unwrap_or("main") {
        "main" => None,
        "selection" if !s.sel.is_collapsed() => Some(s.sel.ordered()),
        "selection" => return Err(CmdError::Params("`in: selection` needs a selection".into())),
        other => return Err(CmdError::Params(format!("`in` is main or selection, not `{other}`"))),
    };
    let story = within.as_ref().map(|(a, _)| a.story).unwrap_or(StoryRef::Body);
    let mut found = search(s, story)?;
    if let Some((a, b)) = &within {
        found.retain(|(x, y)| x >= a && y <= b);
    }
    if let Some(h) = p::bool(v, "highlight") {
        s.find.highlight = h;
        s.find.highlights = None;
    }
    s.find.from_pane = false;
    let n = found.len();
    let matches: Vec<Value> = found.iter().take(200).map(|(a, b)| json!({"start": pos_json(a), "end": pos_json(b)})).collect();
    s.find.current = 0;
    // Advanced Find owns the scope it just searched (#3270): Find Next keeps following it after
    // its query changes, instead of a `edit.find` scope that may be stale by now.
    s.find.scope = Some(vec![story]);
    s.find.results = found;
    s.find.results_revision = Some((s.rev(), vec![story]));
    s.find.results_selection = within;
    Ok(json!({"count": n, "matches": matches, "highlight": s.find.highlight}))
}

/// Find Next (`dir` 1) or Find Previous (-1) with the current options: Next / Previous when
/// browsing by Find.
pub(super) fn find_step(s: &mut Session, dir: i64) -> CmdResult {
    read_opts(s, &Value::Null)?;
    step(s, dir)
}

/// Go To: opens the dialog without params.
pub(super) fn goto_command(s: &mut Session, v: &Value) -> CmdResult {
    goto(s, v)
}

fn step(s: &mut Session, dir: i64) -> CmdResult {
    // Find Next/Previous keep the scope of the last `edit.find`: an explicit `story` search
    // stays in that story, a reach search from a note also covers the body (#3270). With no
    // Find of its own, a Find Next searches the caret's story only, as before.
    step_in(s, dir, &s.find.scope.clone().unwrap_or(vec![s.sel.focus.story]))
}

/// Find Next/Previous over the given stories, in document order.
fn step_in(s: &mut Session, dir: i64, stories: &[StoryRef]) -> CmdResult {
    s.find.results = search_stories(s, stories)?;
    s.find.results_revision = Some((s.rev(), stories.to_vec()));
    s.find.results_selection = None;
    let n = s.find.results.len();
    if n == 0 {
        return Err(CmdError::Failed("no matches".into()));
    }
    let caret = if dir > 0 { s.sel.ordered().1 } else { s.sel.ordered().0 };
    let idx = if dir > 0 {
        s.find.results.iter().position(|(a, _)| *a >= caret).unwrap_or(0)
    } else {
        s.find.results.iter().rposition(|(_, b)| *b <= caret).unwrap_or(n - 1)
    };
    s.find.current = idx;
    if let Some((a, b)) = s.find.results.get(idx).cloned() {
        s.sel = Selection { anchor: a, focus: b };
    }
    Ok(json!({"index": idx, "count": n}))
}

/// Replace needs something to look for: the `text` given, or the last search's (Find then Replace
/// with just a `with`). Neither is a call that would silently replace nothing (a misspelt `text`).
fn need_query(s: &Session, v: &Value) -> Result<(), CmdError> {
    if !searches(v) && s.find.query.is_empty() && s.find.format.is_none() {
        return Err(CmdError::Params("`text` (string) is required".into()));
    }
    Ok(())
}

/// Replace the selected match and advance through the story without changing Navigation's
/// results. An unmatched selection only advances; the count covers the whole story.
fn replace(s: &mut Session, v: &Value) -> CmdResult {
    need_query(s, v)?;
    read_opts(s, v)?;
    let story = s.sel.focus.story;
    let results = search_full(s, story, true)?;
    let (a, b) = s.sel.ordered();
    // Replace the current match if selected, then move to the next. A match in a field's text
    // is only found: replacing it would delete the field (#5552). The result says which
    // happened (#6877): a first call that only selects a match reads as `replaced: 0`.
    let mut replaced = 0;
    // A match already curled as the replacement would curl it is left as it is (#7307).
    if let Some(f) = results.into_iter().find(|f| f.a == a && f.b == b && !f.field && !f.keep) {
        let rf = s.find.replace_format.clone();
        replace_match(s, f.a, f.b, &f.rep.unwrap_or_default(), rf.as_ref(), false)?;
        replaced = 1;
    }
    // Replace keeps the caret's story: its stepping (Word's Replace All covers every story,
    // a separate tracked matter) must not cross into the scope a Find last searched (#3300).
    // Navigation keeps its own results, scope or cleared state; their revision is already stale.
    let navigation = (std::mem::take(&mut s.find.results), s.find.results_revision.take(), s.find.results_selection.take(), s.find.current);
    let stepped = step_in(s, 1, &[story]);
    (s.find.results, s.find.results_revision, s.find.results_selection, s.find.current) = navigation;
    let selected = match stepped {
        Ok(_) => {
            let (start, end) = s.sel.ordered();
            json!({"start": pos_json(&start), "end": pos_json(&end)})
        }
        Err(_) => Value::Null,
    };
    Ok(json!({"replaced": replaced, "remaining": search(s, story)?.len(), "selected": selected}))
}

/// Replace one match `a..b` with `with`, then give the new text Replace with's formatting `rf`.
/// With a format and no replacement text the match keeps its text and only takes the format, as
/// in Word. `direct` edits the document without the typing path (Replace All without Track
/// Changes); otherwise the replacement is pasted, so it is a tracked revision when tracking.
fn replace_match(s: &mut Session, a: Pos, b: Pos, with: &str, rf: Option<&crate::session::FindFormat>, direct: bool) -> Result<(), CmdError> {
    if let Some(rf) = rf
        && with.is_empty()
    {
        super::find_format::apply(s, &a, &b, rf)?;
        s.sel = Selection { anchor: a, focus: b };
        return Ok(());
    }
    if !direct {
        s.sel = Selection { anchor: a.clone(), focus: b };
        super::paste_text(s, with)?;
        if let Some(rf) = rf {
            let end = s.sel.focus.clone();
            // The pasted text ends at the caret; tracked, the deleted match stays before it.
            let start = if with.contains(['\r', '\u{2029}']) || end.path != a.path || end.story != a.story {
                a
            } else {
                Pos { off: end.off.saturating_sub(with.len()).max(a.off), ..end.clone() }
            };
            super::find_format::apply(s, &start, &end, rf)?;
        }
        return Ok(());
    }
    // Replacing a symbol gives the new text the symbol's formatting, not its own font.
    let props = s.doc.para_at(&a).map(|p| p.props_of_char(a.off).clone().without_symbol()).unwrap_or_default();
    let mut at = s.doc.delete_range(&a, &b)?;
    for (k, part) in with.split(['\r', '\u{2029}']).enumerate() {
        if k > 0 {
            at = s.doc.split_paragraph(&at)?;
        }
        if !part.is_empty() {
            at = s.doc.insert_text(&at, part, &props)?;
        }
    }
    if let Some(rf) = rf {
        super::find_format::apply(s, &a, &at, rf)?;
    }
    Ok(())
}

/// The stories Replace All covers, as in Word: the main text, then the headers, footers,
/// footnotes, endnotes and text boxes the document shows. Hidden stories (a removed header, a
/// deleted note's text) and comments keep their words.
fn replace_stories(s: &Session) -> Vec<StoryRef> {
    s.doc.shown_stories()
}

/// Every match in every story replaced (wherever the caret is), last first so earlier positions
/// stay valid (one undo step). A `\r` in the replacement (`^p`) splits the paragraph. Replace
/// with's formatting goes on each replacement (or each match, when Replace with is empty).
/// Locked content in any story stops it before anything changes.
fn replace_all(s: &mut Session, v: &Value) -> CmdResult {
    need_query(s, v)?;
    read_opts(s, v)?;
    let rf = s.find.replace_format.clone();
    let mut found = Vec::new();
    let mut skipped = 0usize;
    // A protected document only lets the editable regions change: matches elsewhere (in a header,
    // say) stay as they are, so they don't make the whole command fail.
    let editable = super::protect::editable_ranges(s);
    for story in replace_stories(s) {
        // Matches in fields' text are left as they are: replacing one would delete its field (#5552).
        // Matches already curled as the replacement would curl them are left and not counted (#7307).
        let (mut results, in_fields): (Vec<Found>, Vec<Found>) =
            search_matches(s, story, true, true)?.into_iter().filter(|f| !f.keep).partition(|f| !f.field);
        skipped += in_fields.len();
        if let Some(ranges) = &editable {
            results.retain(|f| ranges.iter().any(|(from, to)| f.a.story == from.story && f.a >= *from && f.b <= *to));
        }
        if results.is_empty() {
            continue;
        }
        // Only formatting changes when Replace with is empty and has a format: nothing is deleted.
        let deletes = rf.is_none() || results.iter().any(|f| f.rep.as_deref().is_some_and(|r| !r.is_empty()));
        if deletes {
            super::controls::check_deletions(s, story, results.iter().map(|f| (&f.a, &f.b)))?;
        }
        found.push(results);
    }
    let n: usize = found.iter().map(Vec::len).sum();
    let direct = !s.doc.settings.track_changes;
    let saved_sel = s.sel.clone();
    let orig_story_matched = found.iter().any(|r| r.first().is_some_and(|m| m.a.story == saved_sel.focus.story));
    // The main text comes last, so under Track Changes the caret ends where it did before;
    // when the original story had no match, restore the selection so it stays there.
    for results in found.into_iter().rev() {
        replace_found(s, results, rf.as_ref(), direct)?;
    }
    if s.doc.settings.track_changes && !orig_story_matched {
        s.sel = saved_sel;
    }
    s.status = replace_all_message(n, skipped);
    Ok(json!({"replaced": n, "skippedInFields": skipped}))
}

/// Replace the matches of one story, last first.
fn replace_found(s: &mut Session, results: Vec<Found>, rf: Option<&crate::session::FindFormat>, direct: bool) -> Result<(), CmdError> {
    for Found { a, b, rep, .. } in results.into_iter().rev() {
        // Tracked, it takes the same path as a single replace, so the change is a reviewable revision.
        replace_match(s, a, b, &rep.unwrap_or_default(), rf, direct)?;
    }
    Ok(())
}

/// What Replace All reports: how many matches it replaced and, when some were in fields' text,
/// that those were left alone, so a count that Find gave isn't left unexplained (#5552).
pub fn replace_all_message(replaced: usize, skipped_in_fields: usize) -> String {
    match skipped_in_fields {
        0 => format!("All done. We made {replaced} replacements."),
        1 => format!("All done. We made {replaced} replacements. 1 match is in a field and was left as it is."),
        k => format!("All done. We made {replaced} replacements. {k} matches are in fields and were left as they are."),
    }
}

pub(super) fn goto(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(what) = p::str(v, "what") {
        return goto_what(s, v, what);
    }
    if let Some(text) = p::str(v, "location") {
        return goto_location(s, text);
    }
    // Relative pages, Go To's "+2" / "-1": from the page the caret is on.
    let by = v.get("pageBy").and_then(Value::as_i64);
    let rel = by.map(|by| {
        let here = s.layout().caret_on(&s.sel.focus, s.page_hint).map_or(0, |c| c.page) as i64;
        (here + 1).saturating_add(by).max(1) as u64
    });
    if let Some(pg) = rel.or_else(|| p::u64(v, "page")) {
        let l = s.layout();
        let idx = crate::p::page_index(pg).min(l.pages.len().saturating_sub(1));
        let target = l.pages.get(idx).and_then(|page| {
            page.items.iter().find_map(|it| match it {
                wordcraft_layout::Placed::Lines { story, path, para, l0, .. } if *story == StoryRef::Body => {
                    para.lines.get(*l0).map(|ln| Pos { story: *story, path: path.clone(), off: ln.start })
                }
                _ => None,
            })
        });
        if let Some(t) = target {
            s.sel = Selection::caret(t);
            s.page_hint = idx;
        }
        s.push_ui_request(json!({"scrollTo": "caret"}));
        return sel_result(s);
    }
    if let Some(name) = p::str(v, "bookmark") {
        // Word's built-in bookmark: the top of the document.
        if name == "_top" {
            s.sel = Selection::caret(Pos::body(0, 0));
            return sel_result(s);
        }
        // As in Word, the bookmark's text is selected (a caret for an empty bookmark).
        let (from, to) = super::insert::bookmark_range(&s.doc, name).ok_or_else(|| CmdError::Failed(format!("no bookmark `{name}`")))?;
        s.sel = Selection { anchor: from, focus: to };
        return sel_result(s);
    }
    if let Some(n) = p::u64(v, "paragraph") {
        let paths = s.doc.para_paths(StoryRef::Body);
        if let Some(path) = paths.get((n.max(1) - 1) as usize) {
            s.sel = Selection::caret(Pos { story: StoryRef::Body, path: path.clone(), off: 0 });
        }
        return sel_result(s);
    }
    s.push_ui_request(json!({"open": "goto"}));
    sel_result(s)
}

/// The longest Go To location accepted, in characters after trimming.
const MAX_LOCATION_CHARS: usize = 64;

/// Where a Go To location code points.
#[derive(Debug, PartialEq)]
enum Location {
    /// Nothing typed: open the Go To dialog.
    Empty,
    /// A physical page (1-based).
    Page(u32),
    /// Pages on (or back, when negative) from the caret's page.
    By(i64),
    /// Section `section`'s first page whose displayed number is `page` (both 1-based).
    SectionPage { section: u32, page: u32 },
    /// The start of a section (1-based).
    Section(u32),
    /// A line of the main text (1-based).
    Line(u32),
}

/// Parses Word's Go To location codes: `N` / `pN` (page N), `+N` / `-N` (pages from the
/// caret), `pNsM` / `sMpN` (the page numbered N in section M), `sM` (section M) and `lN`
/// (line N). Letters are case-insensitive and whitespace is ignored. `None` isn't a location.
fn parse_location(text: &str) -> Option<Location> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_ascii_lowercase()).collect();
    let number = |d: &str| -> Option<u32> { (!d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).then(|| d.parse().ok()).flatten() };
    if t.is_empty() {
        return Some(Location::Empty);
    }
    if let Some(d) = t.strip_prefix('+') {
        return number(d).map(|n| Location::By(i64::from(n)));
    }
    if let Some(d) = t.strip_prefix('-') {
        return number(d).map(|n| Location::By(-i64::from(n)));
    }
    if t.bytes().all(|b| b.is_ascii_digit()) {
        return number(&t).filter(|n| *n > 0).map(Location::Page);
    }
    // Letter-number pairs, each letter at most once.
    let (mut p, mut s, mut l) = (None, None, None);
    let mut rest = t.as_str();
    while let Some(letter) = rest.chars().next() {
        let tail = &rest[letter.len_utf8()..];
        let end = tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len());
        let n = number(&tail[..end])?;
        let slot = match letter {
            'p' => &mut p,
            's' => &mut s,
            'l' => &mut l,
            _ => return None,
        };
        if slot.replace(n).is_some() {
            return None;
        }
        rest = &tail[end..];
    }
    match (p, s, l) {
        (Some(n), None, None) if n > 0 => Some(Location::Page(n)),
        (Some(n), Some(m), None) if n > 0 => Some(Location::SectionPage { section: m, page: n }),
        (None, Some(m), None) => Some(Location::Section(m)),
        (None, None, Some(n)) if n > 0 => Some(Location::Line(n)),
        _ => None,
    }
}

/// Go To a location code typed in the Go To box or named by a GOTOBUTTON field (see
/// [`parse_location`]); a failure leaves the caret where it is.
fn goto_location(s: &mut Session, text: &str) -> CmdResult {
    let text = text.trim();
    if text.chars().count() > MAX_LOCATION_CHARS {
        return Err(CmdError::Params(format!("a Go To location is at most {MAX_LOCATION_CHARS} characters")));
    }
    let loc = parse_location(text).ok_or_else(|| CmdError::Failed(format!("`{text}` isn't a location")))?;
    // Each section's last body block.
    let sections: Vec<usize> = s.doc.sections().iter().map(|(end, _)| *end).collect();
    let section = |m: u32| -> Result<usize, CmdError> {
        usize::try_from(m).ok().filter(|m| (1..=sections.len()).contains(m)).ok_or_else(|| {
            CmdError::Failed(format!(
                "section {m} doesn't exist; the document has {} section{}",
                sections.len(),
                if sections.len() == 1 { "" } else { "s" }
            ))
        })
    };
    match loc {
        Location::Empty => goto(s, &json!({})),
        Location::Page(n) => goto(s, &json!({"page": n})),
        Location::By(by) => goto(s, &json!({"pageBy": by})),
        Location::Line(n) => goto_line(s, Some(u64::from(n)), None),
        Location::SectionPage { section: m, page: n } => {
            let m = section(m)?;
            let ids = crate::print::page_ids(&s.layout());
            let idx = crate::print::first_page_numbered(&ids, m, n).ok_or_else(|| CmdError::Failed(format!("section {m} has no page {n}")))?;
            goto(s, &json!({"page": idx + 1}))
        }
        Location::Section(m) => {
            let m = section(m)?;
            // Section m's first block follows the paragraph that ends section m - 1.
            let start = if m == 1 { 0 } else { sections.get(m - 2).map_or(0, |end| end + 1) };
            let path = s.doc.para_paths(StoryRef::Body).into_iter().find(|p| p.0.first().is_some_and(|top| *top as usize >= start));
            let Some(path) = path else { return Err(CmdError::Failed(format!("section {m} has no text"))) };
            let page = s.layout().pages.iter().position(|pg| pg.section + 1 == m);
            s.sel = Selection::caret(Pos { story: StoryRef::Body, path, off: 0 });
            s.goal_x = None;
            if let Some(page) = page {
                s.page_hint = page;
            }
            s.push_ui_request(json!({"scrollTo": "caret"}));
            sel_result(s)
        }
    }
}

/// Go To's "Go to what": the `n`-th object of a kind (clamped to the document's), or `by` objects
/// on from the selection; neither is Next. Pages and bookmarks go through the old parameters.
fn goto_what(s: &mut Session, v: &Value, what: &str) -> CmdResult {
    use super::browse::{BrowseObject, Target};
    let n = p::u64(v, "n");
    let by = v.get("by").and_then(Value::as_i64).or_else(|| n.is_none().then_some(1));
    let name = p::str(v, "name").unwrap_or("").trim();
    let target = match what {
        "page" => {
            let page = match n {
                Some(n) => json!({"page": n.max(1)}),
                None => json!({"pageBy": by.unwrap_or(1)}),
            };
            return goto(s, &page);
        }
        "line" => return goto_line(s, n, by),
        "bookmark" if name.is_empty() => return Err(CmdError::Params("`name` (the bookmark) is required".into())),
        "bookmark" => return goto(s, &json!({"bookmark": name})),
        "section" => Target::SectionStarts,
        "comment" => Target::CommentBy(name),
        "field" => Target::FieldType(name),
        "equation" => Target::Equation,
        "object" => Target::Object,
        "footnote" => Target::Browse(BrowseObject::Footnote),
        "endnote" => Target::Browse(BrowseObject::Endnote),
        "table" => Target::Browse(BrowseObject::Table),
        "graphic" => Target::Browse(BrowseObject::Graphic),
        "heading" => Target::Browse(BrowseObject::Heading),
        _ => return Err(CmdError::Params(format!("no Go To kind `{what}`"))),
    };
    let list = super::browse::goto_targets(s, &target);
    if list.is_empty() {
        return Err(CmdError::Failed(match target {
            Target::CommentBy(who) if !who.is_empty() => format!("No comments by {who}."),
            Target::FieldType(kind) if !kind.is_empty() => format!("No {kind} fields in this document."),
            _ => format!("This document has no {what}s."),
        }));
    }
    let count = list.len();
    let idx = match (n, by) {
        (Some(n), _) => Some(usize::try_from(n).unwrap_or(usize::MAX).clamp(1, count) - 1),
        (None, Some(0)) => return Ok(json!({"found": false, "what": what, "count": count})),
        (None, Some(k)) => {
            let (from, to) = s.sel.ordered();
            let steps = usize::try_from(k.unsigned_abs()).unwrap_or(usize::MAX);
            if k > 0 {
                let first = list.iter().position(|t| *t > to);
                first.map(|i| i.saturating_add(steps - 1).min(count - 1))
            } else {
                let last = list.iter().rposition(|t| *t < from);
                last.map(|i| i.saturating_sub(steps - 1))
            }
        }
        (None, None) => None,
    };
    let Some((idx, at)) = idx.and_then(|i| list.get(i).map(|t| (i, t.clone()))) else {
        s.status = format!("No further {what} in the document.");
        return Ok(json!({"found": false, "what": what, "count": count}));
    };
    s.sel = Selection::caret(at);
    s.goal_x = None;
    s.push_ui_request(json!({"scrollTo": "caret"}));
    let mut r = sel_result(s)?;
    if let Some(o) = r.as_object_mut() {
        o.insert("found".into(), json!(true));
        o.insert("what".into(), json!(what));
        o.insert("index".into(), json!(idx + 1));
        o.insert("count".into(), json!(count));
    }
    Ok(r)
}

/// Go To › Line: the start of the `n`-th layout line of the main text (counted over every page),
/// or `by` lines down (up when negative) from the caret's line, clamped to the document.
fn goto_line(s: &mut Session, n: Option<u64>, by: Option<i64>) -> CmdResult {
    let focus = s.sel.focus.clone();
    let l = s.layout();
    // (page, start of the line); `here` is the caret's line.
    let mut lines: Vec<(usize, Pos)> = Vec::new();
    let mut here = None;
    for (pi, page) in l.pages.iter().enumerate() {
        for it in &page.items {
            let wordcraft_layout::Placed::Lines { story: StoryRef::Body, path, para, l0, l1, .. } = it else { continue };
            let caret_line = (focus.story == StoryRef::Body && focus.path == *path).then(|| para.line_of(focus.off));
            for li in *l0..*l1 {
                let Some(ln) = para.lines.get(li) else { break };
                if here.is_none() && caret_line == Some(li) {
                    here = Some(lines.len());
                }
                lines.push((pi, Pos { story: StoryRef::Body, path: path.clone(), off: ln.start }));
            }
        }
    }
    let count = lines.len();
    if count == 0 {
        return Err(CmdError::Failed("This document has no lines.".into()));
    }
    let idx = match (n, by) {
        (Some(n), _) => usize::try_from(n).unwrap_or(usize::MAX).clamp(1, count) - 1,
        (None, Some(0)) | (None, None) => return Ok(json!({"found": false, "what": "line", "count": count})),
        (None, Some(k)) => {
            let here = here.unwrap_or(0);
            let steps = usize::try_from(k.unsigned_abs()).unwrap_or(usize::MAX);
            if k > 0 { here.saturating_add(steps).min(count - 1) } else { here.saturating_sub(steps) }
        }
    };
    let Some((page, at)) = lines.into_iter().nth(idx) else {
        return Ok(json!({"found": false, "what": "line", "count": count}));
    };
    s.sel = Selection::caret(at);
    s.goal_x = None;
    s.page_hint = page;
    s.push_ui_request(json!({"scrollTo": "caret"}));
    let mut r = sel_result(s)?;
    if let Some(o) = r.as_object_mut() {
        o.insert("found".into(), json!(true));
        o.insert("what".into(), json!("line"));
        o.insert("index".into(), json!(idx + 1));
        o.insert("count".into(), json!(count));
    }
    Ok(r)
}

/// What the Format Painter copies from a shape or text box: its fill, outline and effects. Its
/// kind, size, position, wrapping, name, text and arrowheads stay with each shape.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeFormat {
    fill: Option<wordcraft_doc::fill::Fill>,
    stroke: Option<wordcraft_doc::props::Rgb>,
    stroke_width: f32,
    effects: wordcraft_doc::effects::ShapeEffects,
    outline_fill: Option<wordcraft_doc::fill::Fill>,
    dash: wordcraft_doc::line_dash::LineDash,
    cap: wordcraft_doc::connector::LineCap,
}

impl ShapeFormat {
    fn of(o: &InlineObject) -> Option<Self> {
        let InlineObject::Shape { fill, stroke, stroke_width, effects, extra, .. } = o else { return None };
        Some(Self {
            fill: fill.clone(),
            stroke: *stroke,
            stroke_width: *stroke_width,
            effects: *effects,
            outline_fill: extra.outline_fill.clone(),
            dash: extra.dash.clone(),
            cap: extra.cap,
        })
    }

    fn apply(&self, o: &mut InlineObject) {
        if let InlineObject::Shape { fill, stroke, stroke_width, effects, extra, .. } = o {
            fill.clone_from(&self.fill);
            *stroke = self.stroke;
            *stroke_width = self.stroke_width;
            *effects = self.effects;
            extra.outline_fill.clone_from(&self.outline_fill);
            extra.dash.clone_from(&self.dash);
            extra.cap = self.cap;
        }
    }
}

impl Session {
    /// Whether the Format Painter holds formatting (text or a shape's) to paste.
    pub fn painter_armed(&self) -> bool {
        self.painter.is_some() || self.shape_painter.is_some()
    }

    /// Whether the Format Painter stays on after a paste (a double-click on its button).
    pub fn painter_sticky(&self) -> bool {
        matches!(self.painter, Some((_, _, true))) || matches!(self.shape_painter, Some((_, true)))
    }

    /// Turn the Format Painter off (Esc).
    pub fn clear_painter(&mut self) {
        self.painter = None;
        self.shape_painter = None;
    }
}

/// The selected shape or text box the painter works on: not a picture, and not a member of a
/// drawing canvas.
fn painter_shape(s: &Session) -> Option<(Pos, InlineObject)> {
    if crate::cmd::canvas::selected_member(s).is_some() {
        return None;
    }
    crate::cmd::objects::selected(s).filter(|(_, o)| matches!(o, InlineObject::Shape { .. }))
}

fn painter_pick(s: &mut Session) {
    if let Some(format) = painter_shape(s).and_then(|(_, o)| ShapeFormat::of(&o)) {
        s.painter = None;
        s.shape_painter = Some((format, false));
        return;
    }
    s.shape_painter = None;
    let (chr, para) = picked_format(s);
    // One format buffer, as in Word: the pick is also what the next Paste Formatting applies,
    // and stays after the brush is used up or cancelled.
    s.copied_format = Some((chr.clone(), para.clone()));
    s.painter = Some((chr, para, false));
}

/// The character and paragraph formatting at the start of the selection.
fn picked_format(s: &Session) -> (wordcraft_doc::props::CharProps, wordcraft_doc::props::ParaProps) {
    let f = s.sel.ordered().0;
    // A symbol's own font isn't formatting to paint onto text.
    // Formatting only: not the source's hyperlink or revision marks (#5616).
    let chr = s.doc.para_at(&f).map(|p| p.props_of_char(f.off).clone().without_symbol().formatting()).unwrap_or_default();
    let para = s.doc.para_at(&f).map(|p| p.props.clone().formatting()).unwrap_or_default();
    (chr, para)
}

fn painter(s: &mut Session, v: &Value) -> CmdResult {
    if s.painter_armed() {
        s.clear_painter();
        return Ok(json!({"active": false}));
    }
    painter_pick(s);
    let sticky = p::bool(v, "sticky").unwrap_or(false);
    if let Some((_, _, on)) = s.painter.as_mut() {
        *on = sticky;
    }
    if let Some((_, on)) = s.shape_painter.as_mut() {
        *on = sticky;
    }
    Ok(json!({"active": true}))
}

/// Apply the format painter's formatting to the selection, or else what Copy Formatting picked
/// up (which stays for the next Paste Formatting).
fn paste_format(s: &mut Session, _: &Value) -> CmdResult {
    if let Some((format, sticky)) = s.shape_painter.clone() {
        let (pos, _) = painter_shape(s).ok_or_else(|| CmdError::Failed("select a shape to paste its formatting".into()))?;
        crate::cmd::objects::edit_obj(s, &pos, |o| format.apply(o))?;
        if !sticky {
            s.shape_painter = None;
        }
        return sel_result(s);
    }
    let (chr, para, sticky) = match (s.painter.clone(), s.copied_format.clone()) {
        (Some(brush), _) => brush,
        (None, Some((chr, para))) => (chr, para, true),
        (None, None) => return Err(CmdError::Failed("no formatting copied".into())),
    };
    let (a, b) = s.sel.ordered();
    if a == b {
        // No selection: apply paragraph formatting (and word formatting like Word).
        let f = s.sel.focus.clone();
        if let Some(pp) = s.doc.para_at(&f) {
            let (x, y) = pp.word_at(f.off);
            // Word selection includes trailing spaces; a painter click formats just the word,
            // matching the ordinary collapsed-caret formatting target.
            let word_end = pp.text.get(x..y).map(|word| x + word.trim_end().len()).unwrap_or(y);
            s.doc.format_range(&Pos { off: x, ..f.clone() }, &Pos { off: word_end, ..f.clone() }, &|c| *c = c.cleared().overlaid(&chr))?;
        }
        s.doc.format_paragraphs(&a, &b, &|p| *p = para.clone())?;
    } else {
        s.doc.format_range(&a, &b, &|c| *c = c.cleared().overlaid(&chr))?;
        if a.path != b.path || a.off == 0 {
            s.doc.format_paragraphs(&a, &b, &|p| *p = para.clone())?;
        }
    }
    if !sticky {
        s.painter = None;
    }
    sel_result(s)
}

#[cfg(test)]
mod shortcut_tests {
    #[test]
    fn repeat_or_redo_key_switches_after_redo_is_exhausted() {
        let mut s = crate::Session::new(wordcraft_doc::Document::new());
        s.run("text.insert", &serde_json::json!({"text": "a"})).unwrap();
        s.press_key("Mod+Z").unwrap().unwrap();
        assert!(s.can_redo());
        s.press_key("Mod+Y").unwrap().unwrap();
        assert!(!s.can_redo());
        let restored = s.doc.clone();

        // The separate Redo command stays Redo even after its history is exhausted.
        s.run("edit.redo", &serde_json::json!({})).unwrap();
        assert!(s.doc.same_content(&restored));
        s.press_key("Mod+Y").unwrap().unwrap();
        assert!(!s.doc.same_content(&restored));
        s.press_key("Mod+Z").unwrap().unwrap();
        assert!(s.doc.same_content(&restored));
    }

    #[test]
    fn repeat_or_redo_keeps_other_shortcuts() {
        let s = crate::Session::new(wordcraft_doc::Document::new());
        for (key, id) in [("Mod+Y", "edit.repeatOrRedo"), ("Mod+Shift+Z", "edit.redo"), ("F4", "edit.repeat")] {
            assert_eq!(s.keymap.resolve(&s.registry, key).map(|c| c.id), Some(id));
        }
        if !cfg!(target_os = "macos") {
            assert_eq!(s.keymap.resolve(&s.registry, "Alt+Shift+Backspace").map(|c| c.id), Some("edit.redo"));
            assert_eq!(s.keymap.resolve(&s.registry, "Alt+Enter").map(|c| c.id), Some("edit.repeat"));
        }
    }

    #[test]
    fn repeat_or_redo_repeats_bold_on_current_selection() {
        let mut s = crate::Session::new(wordcraft_doc::Document::new());
        s.run("text.insert", &serde_json::json!({"text": "one two"})).unwrap();
        s.run("select.text", &serde_json::json!({"text": "one"})).unwrap();
        s.run("format.bold", &serde_json::json!({})).unwrap();
        s.run("select.text", &serde_json::json!({"text": "two"})).unwrap();
        assert!(!s.can_redo());
        s.press_key("Mod+Y").unwrap().unwrap();
        assert_eq!(s.run("format.state", &serde_json::json!({})).unwrap()["bold"], true);
        s.run("edit.undo", &serde_json::json!({})).unwrap();
        assert_ne!(s.run("format.state", &serde_json::json!({})).unwrap()["bold"], true);
    }

    use super::*;
    use crate::{KeyMap, Registry};

    #[test]
    fn copy_format_web_alias_is_unique_and_keeps_existing_shortcuts() {
        for web in [false, true] {
            let mut commands = super::super::registry().all().to_vec();
            let copy = commands.iter_mut().find(|c| c.id == "edit.copyFormat").unwrap();
            copy.shortcut = copy_format_shortcut(web);
            let registry = Registry::new(commands);
            let mut seen = std::collections::BTreeSet::new();
            for command in registry.all() {
                for key in command.shortcut.split(" / ").filter_map(crate::keymap::normalize) {
                    assert!(seen.insert(key.clone()), "duplicate binding: {key}");
                }
            }
            let keys = KeyMap::default();
            let resolve = |key| keys.resolve(&registry, key).map(|c| c.id);
            assert_eq!(resolve("Mod+Shift+C"), Some("edit.copyFormat"));
            assert_eq!(resolve("Mod+Alt+Shift+C"), web.then_some("edit.copyFormat"));
            assert_eq!(resolve("Mod+Shift+V"), Some("edit.pasteFormat"));
            assert_eq!(resolve("Mod+Alt+Shift+V"), Some("edit.pasteText"));
            if !cfg!(target_os = "macos") {
                assert_eq!(resolve("Mod+Alt+C"), Some("text.copyright"));
            }
        }
    }

    #[test]
    fn copy_format_web_alias_respects_user_removal_and_reassignment() {
        let mut commands = super::super::registry().all().to_vec();
        commands.iter_mut().find(|c| c.id == "edit.copyFormat").unwrap().shortcut = copy_format_shortcut(true);
        let registry = Registry::new(commands);
        let mut keys = KeyMap::default();
        assert_eq!(keys.keys_for(&registry, "edit.copyFormat").first().map(String::as_str), Some("Mod+Alt+Shift+C"));
        assert!(keys.remove(&registry, "edit.copyFormat", "Mod+Alt+Shift+C").unwrap());
        assert!(keys.resolve(&registry, "Mod+Alt+Shift+C").is_none());
        keys.assign(&registry, "format.bold", "Mod+Alt+Shift+C").unwrap();
        let restored = KeyMap::from_value(&serde_json::to_value(&keys).unwrap());
        assert_eq!(restored.resolve(&registry, "Mod+Alt+Shift+C").map(|c| c.id), Some("format.bold"));
        assert_eq!(restored.resolve(&registry, "Mod+Shift+C").map(|c| c.id), Some("edit.copyFormat"));
    }
}

#[cfg(test)]
mod copy_list_tests {
    use serde_json::{Value, json};
    use wordcraft_doc::{Document, Pos};

    use crate::{Selection, Session};

    fn listed(text: &str, cmd: &str) -> Session {
        let mut s = Session::new(Document::new());
        s.run("document.setText", &json!({ "text": text })).unwrap();
        s.run("select.all", &json!({})).unwrap();
        if !cmd.is_empty() {
            s.run(cmd, &json!({})).unwrap();
        }
        s
    }

    fn copied(s: &mut Session, from: (usize, usize), to: (usize, usize)) -> String {
        s.sel = Selection { anchor: Pos::body(from.0, from.1), focus: Pos::body(to.0, to.1) };
        let r: Value = s.run("edit.copy", &json!({})).unwrap();
        r["html"].as_str().unwrap_or_default().replace('\n', "")
    }

    /// Items 3 and 4 of a decimal list copy as a list that starts at 3.
    #[test]
    fn a_copy_of_items_three_and_four_starts_at_three() {
        let mut s = listed("One\nTwo\nThree\nFour", "para.numbering");
        let html = copied(&mut s, (2, 0), (3, 4));
        assert!(html.contains("<ol start=\"3\"><li>Three</li><li>Four</li></ol>"), "{html}");
        assert_eq!(html.matches("<li>").count(), 2, "{html}");
    }

    /// Sub-items on a lowerLetter level copy as `<ol type="a">`.
    #[test]
    fn a_copy_of_lettered_sub_items_keeps_their_letters() {
        let mut s = listed("One\nSub A\nSub B", "para.numbering");
        for k in [1, 2] {
            s.sel = Selection::caret(Pos::body(k, 0));
            s.run("para.listLevel", &json!({"level": 1})).unwrap();
        }
        let html = copied(&mut s, (1, 0), (2, 5));
        assert!(html.contains("<ol type=\"a\"><li>Sub A</li><li>Sub B</li></ol>"), "{html}");
    }

    /// Bulleted items stay an unordered list.
    #[test]
    fn a_copy_of_bullets_is_an_unordered_list() {
        let mut s = listed("One\nTwo", "para.bullets");
        let html = copied(&mut s, (0, 0), (1, 3));
        assert!(html.contains("<ul><li>One</li><li>Two</li></ul>"), "{html}");
        assert!(!html.contains("<ol"), "{html}");
    }

    /// Plain paragraphs copy as paragraphs, no list.
    #[test]
    fn a_copy_of_plain_paragraphs_has_no_list() {
        let mut s = listed("One\nTwo", "");
        let html = copied(&mut s, (0, 0), (1, 3));
        assert!(html.contains("One") && html.contains("Two"), "{html}");
        assert!(!html.contains("<ol") && !html.contains("<ul"), "{html}");
    }
}
