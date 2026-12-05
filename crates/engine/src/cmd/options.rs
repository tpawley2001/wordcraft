//! File › Options (#485): the settings agents can read and change without the window — user
//! name and initials, typing (replace selection, overtype), measurement units, formatting marks
//! and proofing. The Options page in the app sets them through the same command.

use serde_json::{Value, json};

use crate::{CmdError, CmdResult, CommandSpec, DefaultSaveFormat, Prefs, Session, p};

/// Options panes, in the order the page lists them (the `pane` param of `file.options`).
pub const PANES: [&str; 8] = ["general", "display", "proofing", "save", "language", "accessibility", "advanced", "agents"];

/// Longest initials kept, in characters.
pub const MAX_INITIALS_CHARS: usize = 9;
/// Longest mailing address taken, in characters.
pub const MAX_MAILING_ADDRESS_CHARS: usize = 4096;
/// Longest folder path (dictionaries, user templates) taken, in characters.
const MAX_FOLDER_CHARS: usize = 4096;
/// Longest word the custom dictionary takes, in characters.
pub const MAX_WORD_CHARS: usize = 64;
/// Most words one call may add or remove.
const MAX_WORDS_PER_CALL: usize = 1000;

/// Command specifications for options commands.
pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("file.options", "Options", "File", options)
            .params(
                r#"{"pane"?: "general|display|proofing|save|language|accessibility|advanced|agents", "author"?: string, "initials"?: string, "mailingAddress"?: string (Advanced › General › Mailing address, which USERADDRESS shows; lines separated by \n, at most 4096 characters), "units"?: "inches|centimeters|millimeters|points|picas|auto" (auto: the region's), "region"?: string (a locale tag like pl-PL, saved: the paper File › New starts on, the default units and the decimal separator; auto: the system's), "typingReplacesSelection"?: bool, "insertKeyOvertype"?: bool, "insertKeyPaste"?: bool, "overtype"?: bool, "normalStyleForLists"?: bool (bulleted and numbered lists keep the Normal style instead of List Paragraph), "autoWordSelection"?: bool (a mouse drag into another word selects whole words), "smartParagraphSelection"?: bool (a drag over a whole paragraph takes its mark), "smartCursoring"?: bool (after scrolling the caret out of view, an arrow key puts it on the page in view), "promptUpdateStyle"?: bool (reapplying a paragraph style to reformatted paragraphs asks whether to update the style or reapply it), "marks"?: {"tabs"?: bool, "spaces"?: bool, "paragraphs"?: bool, "hidden"?: bool, "optionalHyphens"?: bool (shown as ¬), "objectAnchors"?: bool (every floating object's anchor)}, "showBookmarks"?: bool (grey brackets round bookmarks on screen), "checkSpelling"?: bool, "markGrammar"?: bool, "printProperties"?: bool, "printBackground"?: bool (print the page color and picture), "printDrawings"?: bool (print shapes, text boxes, Decorative Text and drawing canvases), "printHiddenText"?: bool, "printFieldCodes"?: bool, "printFormsData"?: bool (this document: print only the data from its form fields), "printReverse"?: bool, "printTrackedFields"?: bool (default true; allow fields containing tracked changes to update before printing), "printDraft"?: bool (use draft quality; stored, no output change), "printInBackground"?: bool (default true; stored, printing never blocks), "printPostScriptOverText"?: bool (this document: w:printPostScriptOverText; stored, no print effect), "printUpdateLinks"?: bool (update links to other files before printing), "printScaleA4Letter"?: bool (default true; scale between A4 and Letter printer paper), "printDuplexFront"?: bool, "printDuplexBack"?: bool, "ignoreUppercase"?: bool, "ignoreNumbers"?: bool, "ignoreInternet"?: bool, "spacesBetweenSentences"?: "one|two|dontCheck" (grammar: how many spaces may follow a sentence's end), "pasteWithin"?|"pasteBetween"?|"pasteOther"?: "keepSource|merge|textOnly" (what a plain Paste does with a copy from the same document, from another document, from another program), "alwaysCreateBackup"?: bool, "keepLastAutoRecovered"?: bool (Save pane, default true: closing without saving keeps the last recovery copy in File › Recover for 4 days), "wrapToWindow"?: bool (Draft and Outline wrap to the window, not the margins), "confirmConversions"?: bool (ask for a plain-text file's encoding before opening it, as Word's File Conversion on open), "dictionariesFolder"?: string (a folder of Hunspell .aff/.dic files searched first, saved; auto: clear the configured folder), "customDictionary"?: string (a custom-word dictionary file like custom.dic, saved; auto: the default custom-dictionary.txt in the settings folder), "userTemplatesFolder"?: string (the folder File › New lists personal templates from, saved; auto: the app's own Templates folder; not a network folder), "defaultSaveFormat"?: "docx|docm|odt|fodt|rtf|xml|json" (the format Save suggests for a new document), "addWords"?: [string], "removeWords"?: [string]} — with any setting it changes them and opens nothing; without, it opens File › Options (at `pane`). Returns the settings."#,
            )
            .pure(),
        CommandSpec::new("text.overtype", "Overtype", "File › Options › Advanced", |s, v| {
            s.prefs.overtype = p::toggle(v, s.prefs.overtype)?;
            Ok(json!({"value": s.prefs.overtype}))
        })
        .params(r#"{"value"?: bool (default: toggle)}"#)
        .pure(),
        CommandSpec::new("view.styleAreaWidth", "Style area pane width", "File › Options › Advanced", style_area_width)
            .params(r#"{"value"?: number (points, 0 to 1584; 0: no style area)} — the column of paragraph style names Draft and Outline views show at the left; without `value` it only reports. Returns {"styleAreaWidth"}."#)
            .pure(),
    ]
}

/// Style area pane width in Draft and Outline views: a user preference in points.
fn style_area_width(s: &mut Session, v: &Value) -> CmdResult {
    match v.get("value") {
        None | Some(Value::Null) => {}
        Some(x) => {
            let w = x
                .as_f64()
                .filter(|w| w.is_finite() && (0.0..=f64::from(crate::prefs::MAX_STYLE_AREA_WIDTH)).contains(w))
                .ok_or_else(|| CmdError::Params(format!("`value` must be a width in points from 0 to {}", crate::prefs::MAX_STYLE_AREA_WIDTH)))?;
            s.prefs.style_area_width = w as f32;
        }
    }
    Ok(json!({"styleAreaWidth": s.prefs.style_area_width}))
}

/// The default paste choices by their `file.options` name.
pub fn paste_defaults() -> [(&'static str, fn(&mut Prefs) -> &mut crate::prefs::PasteDefault); 3] {
    [("pasteWithin", |p| &mut p.paste_within), ("pasteBetween", |p| &mut p.paste_between), ("pasteOther", |p| &mut p.paste_other)]
}

/// The default paste choices the params set.
fn paste_params(v: &Value) -> Result<Vec<(fn(&mut Prefs) -> &mut crate::prefs::PasteDefault, crate::prefs::PasteDefault)>, CmdError> {
    let mut out = Vec::new();
    for (k, f) in paste_defaults() {
        match v.get(k) {
            None | Some(Value::Null) => {}
            Some(x) => out.push((
                f,
                x.as_str()
                    .and_then(crate::prefs::PasteDefault::from_code)
                    .ok_or_else(|| CmdError::Params(format!("`{k}` is one of keepSource, merge, textOnly")))?,
            )),
        }
    }
    Ok(out)
}

/// The on/off settings by their `file.options` name.
fn flags() -> [(&'static str, fn(&mut Prefs) -> &mut bool); 33] {
    [
        ("typingReplacesSelection", |p| &mut p.typing_replaces_selection),
        ("insertKeyPaste", |p| &mut p.insert_key_paste),
        ("insertKeyOvertype", |p| &mut p.insert_key_overtype),
        ("autoWordSelection", |p| &mut p.auto_word_selection),
        ("smartParagraphSelection", |p| &mut p.smart_paragraph_selection),
        ("smartCursoring", |p| &mut p.smart_cursoring),
        ("overtype", |p| &mut p.overtype),
        ("normalStyleForLists", |p| &mut p.normal_style_for_lists),
        ("markGrammar", |p| &mut p.mark_grammar),
        ("printProperties", |p| &mut p.print_properties),
        ("printBackground", |p| &mut p.print_background),
        ("printDrawings", |p| &mut p.print_drawings),
        ("printHiddenText", |p| &mut p.print_hidden_text),
        ("printFieldCodes", |p| &mut p.print_field_codes),
        ("printReverse", |p| &mut p.print_reverse),
        ("printTrackedFields", |p| &mut p.print_tracked_fields),
        ("printDraft", |p| &mut p.print_draft),
        ("printInBackground", |p| &mut p.print_in_background),
        ("printScaleA4Letter", |p| &mut p.print_scale_a4_letter),
        ("printUpdateLinks", |p| &mut p.print_update_links),
        ("printDuplexFront", |p| &mut p.print_duplex_front),
        ("printDuplexBack", |p| &mut p.print_duplex_back),
        ("ignoreUppercase", |p| &mut p.ignore_uppercase),
        ("ignoreNumbers", |p| &mut p.ignore_numbers),
        ("ignoreInternet", |p| &mut p.ignore_internet),
        ("showBookmarks", |p| &mut p.show_bookmarks),
        ("alwaysCreateBackup", |p| &mut p.always_create_backup),
        ("keepLastAutoRecovered", |p| &mut p.keep_last_autorecovered),
        ("wrapToWindow", |p| &mut p.wrap_to_window),
        ("smartCutPaste", |p| &mut p.smart_cut_paste),
        ("pasteAdjustWordSpacing", |p| &mut p.paste_adjust_word_spacing),
        ("confirmConversions", |p| &mut p.confirm_conversions),
        ("promptUpdateStyle", |p| &mut p.prompt_update_style),
    ]
}

fn mark_flags() -> [(&'static str, fn(&mut wordcraft_layout::display::FormattingMarks) -> &mut bool); 6] {
    [
        ("tabs", |m| &mut m.tabs),
        ("spaces", |m| &mut m.spaces),
        ("paragraphs", |m| &mut m.paragraphs),
        ("hidden", |m| &mut m.hidden),
        ("optionalHyphens", |m| &mut m.optional_hyphens),
        ("objectAnchors", |m| &mut m.object_anchors),
    ]
}

fn bool_param(v: &Value, k: &str) -> Result<Option<bool>, CmdError> {
    match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(CmdError::Params(format!("`{k}` must be true or false"))),
    }
}

/// Words for the custom dictionary: trimmed, single words, at most [`MAX_WORD_CHARS`] long.
fn words_param(v: &Value, k: &str) -> Result<Vec<String>, CmdError> {
    let Some(x) = v.get(k).filter(|x| !x.is_null()) else { return Ok(Vec::new()) };
    let bad = || CmdError::Params(format!("`{k}` must be a list of words"));
    let list = x.as_array().ok_or_else(bad)?;
    if list.len() > MAX_WORDS_PER_CALL {
        return Err(CmdError::Params(format!("`{k}` takes at most {MAX_WORDS_PER_CALL} words")));
    }
    let mut out = Vec::new();
    for w in list {
        let w = w.as_str().ok_or_else(bad)?.trim();
        if w.is_empty() || w.chars().count() > MAX_WORD_CHARS || w.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CmdError::Params(format!("`{k}`: {w:?} isn't a single word of at most {MAX_WORD_CHARS} characters")));
        }
        out.push(w.to_string());
    }
    Ok(out)
}

/// The initials and mailing address a `file.options` call sets.
struct UserInfo {
    initials: Option<String>,
    mailing_address: Option<String>,
}

impl UserInfo {
    fn changes(&self) -> bool {
        self.initials.is_some() || self.mailing_address.is_some()
    }

    fn apply(self, s: &mut Session) {
        if let Some(i) = self.initials {
            s.initials = i;
        }
        if let Some(a) = self.mailing_address {
            s.prefs.mailing_address = a;
        }
    }
}

/// The `initials` param: trimmed, without control characters, at most [`MAX_INITIALS_CHARS`].
/// `None` without one.
fn initials_param(v: &Value) -> Result<Option<String>, CmdError> {
    match v.get("initials") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(i)) => Ok(Some(i.trim().chars().filter(|c| !c.is_control()).take(MAX_INITIALS_CHARS).collect())),
        Some(_) => Err(CmdError::Params("`initials` must be a string".into())),
    }
}

/// The `mailingAddress` param: its lines separated by `\n`, at most
/// [`MAX_MAILING_ADDRESS_CHARS`] characters. `None` without one.
fn mailing_address_param(v: &Value) -> Result<Option<String>, CmdError> {
    match v.get("mailingAddress") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(a)) => {
            let a = a.replace("\r\n", "\n").replace('\r', "\n");
            if a.chars().count() > MAX_MAILING_ADDRESS_CHARS {
                return Err(CmdError::Params(format!("`mailingAddress` takes at most {MAX_MAILING_ADDRESS_CHARS} characters")));
            }
            Ok(Some(a))
        }
        Some(_) => Err(CmdError::Params("`mailingAddress` must be a string".into())),
    }
}

/// Open File › Options (or change settings programmatically via `file.options`).
fn options(s: &mut Session, v: &Value) -> CmdResult {
    let pane = match p::str(v, "pane") {
        Some(name) if PANES.contains(&name) => name,
        Some(name) => return Err(CmdError::Params(format!("unknown pane `{name}`; one of {}", PANES.join(", ")))),
        None => "general",
    };
    // Read every setting first, so a bad one changes nothing.
    let author = match v.get("author") {
        None | Some(Value::Null) => None,
        Some(Value::String(n)) => Some(n.clone()),
        Some(_) => return Err(CmdError::Params("`author` must be a string".into())),
    };
    let user = UserInfo { initials: initials_param(v)?, mailing_address: mailing_address_param(v)? };
    let units = match v.get("units") {
        None | Some(Value::Null) => None,
        // `auto` forgets the choice: lengths follow the region again (#838).
        Some(Value::String(a)) if a == "auto" => Some(None),
        Some(u) => Some(Some(
            serde_json::from_value::<wordcraft_geom::Unit>(u.clone())
                .map_err(|_| CmdError::Params("`units` is one of inches, centimeters, millimeters, points, picas, auto".into()))?,
        )),
    };
    let region = match v.get("region") {
        None | Some(Value::Null) => None,
        // `auto` (or an empty tag) forgets the choice: the system's region again.
        Some(Value::String(t)) if t.trim().is_empty() || t.trim().eq_ignore_ascii_case("auto") => Some(None),
        // Kept as the tag (normalised, short), so it is saved and read back as chosen.
        Some(Value::String(t)) => {
            let r = wordcraft_geom::Region::from_tag(t);
            Some(Some(if r.territory.is_empty() { r.language } else { format!("{}-{}", r.language, r.territory) }))
        }
        Some(_) => return Err(CmdError::Params("`region` must be a locale tag like pl-PL, or auto".into())),
    };
    let folder = match v.get("dictionariesFolder") {
        None | Some(Value::Null) => None,
        Some(Value::String(f)) => Some(folder_setting("dictionariesFolder", f, false)?),
        Some(_) => return Err(CmdError::Params("`dictionariesFolder` must be a folder path, or auto".into())),
    };
    let custom_dictionary_state = custom_dictionary_param(s, v)?;
    let templates_folder = match v.get("userTemplatesFolder") {
        None | Some(Value::Null) => None,
        // Never a folder on another machine (#2852): listing it would make Windows authenticate there.
        Some(Value::String(f)) => Some(folder_setting("userTemplatesFolder", f, true)?),
        Some(_) => return Err(CmdError::Params("`userTemplatesFolder` must be a folder path, or auto".into())),
    };
    let default_save_format = match v.get("defaultSaveFormat") {
        None | Some(Value::Null) => None,
        Some(Value::String(f)) => Some(
            DefaultSaveFormat::from_ext(f)
                .ok_or_else(|| CmdError::Params("`defaultSaveFormat` must be one of docx, docm, odt, fodt, rtf, xml, json".into()))?,
        ),
        Some(_) => return Err(CmdError::Params("`defaultSaveFormat` must be a string (e.g. docx, odt)".into())),
    };
    let mut flag_values = Vec::new();
    for (k, f) in flags() {
        if let Some(b) = bool_param(v, k)? {
            flag_values.push((f, b));
        }
    }
    let mut mark_values = Vec::new();
    match v.get("marks") {
        None | Some(Value::Null) => {}
        Some(m @ Value::Object(_)) => {
            for (k, f) in mark_flags() {
                if let Some(b) = bool_param(m, k)? {
                    mark_values.push((f, b));
                }
            }
        }
        Some(_) => return Err(CmdError::Params("`marks` must be an object of true/false".into())),
    }
    let check_spelling = bool_param(v, "checkSpelling")?;
    // Per document (`w:printFormsData`, `w:printPostScriptOverText`), not preferences.
    let doc_flags = [bool_param(v, "printFormsData")?, bool_param(v, "printPostScriptOverText")?];
    let sentence_spaces = match v.get("spacesBetweenSentences") {
        None | Some(Value::Null) => None,
        Some(x) => Some(
            x.as_str()
                .and_then(wordcraft_layout::SentenceSpaces::from_code)
                .ok_or_else(|| CmdError::Params("`spacesBetweenSentences` is one of one, two, dontCheck".into()))?,
        ),
    };
    let paste_values = paste_params(v)?;
    let add = words_param(v, "addWords")?;
    let remove = words_param(v, "removeWords")?;

    let setting = author.is_some()
        || user.changes()
        || units.is_some()
        || region.is_some()
        || folder.is_some()
        || custom_dictionary_state.is_some()
        || templates_folder.is_some()
        || default_save_format.is_some()
        || !flag_values.is_empty()
        || !mark_values.is_empty()
        || check_spelling.is_some()
        || doc_flags.iter().any(Option::is_some)
        || sentence_spaces.is_some()
        || !paste_values.is_empty()
        || !add.is_empty()
        || !remove.is_empty();
    if let Some(name) = author {
        super::file::set_author(s, &json!({"name": name}))?;
    }
    user.apply(s);
    if let Some(u) = units {
        s.prefs.units = u;
    }
    if let Some(r) = region {
        s.prefs.region = r;
    }
    if let Some(f) = folder {
        use_dictionaries_folder(f.as_deref());
        s.prefs.dictionaries_folder = f;
    }
    if let Some(((new_path, new_words), setting)) = custom_dictionary_state {
        if s.user_dict_path.as_ref() != new_path.as_ref() {
            crate::custom_dict::clear_user_dictionary();
            for w in new_words {
                wordcraft_proof::add_word(&w);
            }
            s.user_dict_path = new_path;
        }
        s.prefs.custom_dictionary = setting;
    }
    if let Some(f) = templates_folder {
        s.prefs.user_templates_folder = f;
    }
    if let Some(fmt) = default_save_format {
        s.prefs.default_save_format = fmt;
    }
    for (f, b) in flag_values {
        *f(&mut s.prefs) = b;
    }
    for (f, b) in mark_values {
        *f(&mut s.prefs.marks) = b;
    }
    set_document_flags(s, doc_flags);
    if let Some(b) = check_spelling {
        s.view.proofing = b;
        s.prefs.check_spelling = b;
    }
    if let Some(x) = sentence_spaces {
        s.prefs.sentence_spaces = x;
    }
    for (f, x) in paste_values {
        *f(&mut s.prefs) = x;
    }
    for w in &add {
        wordcraft_proof::add_word(w);
    }
    for w in &remove {
        wordcraft_proof::remove_word(w);
    }
    if !add.is_empty() || !remove.is_empty() {
        s.persist_user_dictionary(&remove);
    }
    if setting {
        // Marks, hidden text and proofing change what is laid out.
        s.relayout();
    } else {
        s.push_ui_request(json!({"open": "options", "pane": pane}));
    }
    let mut r = current(s);
    if let Some(o) = r.as_object_mut() {
        o.insert("opened".into(), json!(!setting));
    }
    Ok(r)
}

/// Set the document's print settings (Print only the data from a form, Print PostScript over
/// text); a change marks the document changed.
fn set_document_flags(s: &mut Session, [forms_data, postscript]: [Option<bool>; 2]) {
    let settings = &mut s.doc.settings;
    for (new, old) in [(forms_data, &mut settings.print_forms_data), (postscript, &mut settings.print_postscript_over_text)] {
        if let Some(b) = new
            && b != *old
        {
            *old = b;
            s.dirty = true;
        }
    }
}

/// The settings `file.options` reads and sets.
pub fn current(s: &Session) -> Value {
    let pr = &s.prefs;
    let region = s.region();
    let mut v = json!({
        "author": s.author,
        "initials": s.user_initials(),
        "units": s.units(),
        "unitsFromRegion": pr.units.is_none(),
        "region": {"language": region.language, "territory": region.territory, "paper": region.paper().0, "decimal": region.decimal().to_string()},
        "regionFromSystem": pr.region.is_none(),
        "typingReplacesSelection": pr.typing_replaces_selection,
        "insertKeyPaste": pr.insert_key_paste,
        "insertKeyOvertype": pr.insert_key_overtype,
        "autoWordSelection": pr.auto_word_selection,
        "smartParagraphSelection": pr.smart_paragraph_selection,
        "smartCursoring": pr.smart_cursoring,
        "overtype": pr.overtype,
        "marks": pr.marks,
        "checkSpelling": s.view.proofing,
        "markGrammar": pr.mark_grammar,
        "printProperties": pr.print_properties,
        "printBackground": pr.print_background,
        "printDrawings": pr.print_drawings,
        "printHiddenText": pr.print_hidden_text,
        "printFieldCodes": pr.print_field_codes,
        "printFormsData": s.doc.settings.print_forms_data,
        "printReverse": pr.print_reverse,
        "printScaleA4Letter": pr.print_scale_a4_letter,
        "printUpdateLinks": pr.print_update_links,
        "printDuplexFront": pr.print_duplex_front,
        "printDuplexBack": pr.print_duplex_back,
        "ignoreUppercase": pr.ignore_uppercase,
        "ignoreNumbers": pr.ignore_numbers,
        "ignoreInternet": pr.ignore_internet,
        "alwaysCreateBackup": pr.always_create_backup,
        "smartCutPaste": pr.smart_cut_paste,
        "pasteAdjustWordSpacing": pr.paste_adjust_word_spacing,
        "confirmConversions": pr.confirm_conversions,
        "dictionary": wordcraft_proof::user_dictionary(),
        "dictionariesFolder": pr.dictionaries_folder,
        "userTemplatesFolder": pr.user_templates_folder,
        "dictionaries": wordcraft_proof::installed_dictionaries()
            .into_iter()
            .map(|(lang, dic)| json!({"language": lang.tag(), "file": dic.map(|d| d.to_string_lossy().into_owned())}))
            .collect::<Vec<_>>(),
    });
    // Set apart: one more key in the literal above passes `json!`'s macro recursion limit.
    v["normalStyleForLists"] = json!(pr.normal_style_for_lists);
    v["promptUpdateStyle"] = json!(pr.prompt_update_style);
    v["wrapToWindow"] = json!(pr.wrap_to_window);
    v["showBookmarks"] = json!(pr.show_bookmarks);
    v["spacesBetweenSentences"] = json!(pr.sentence_spaces.code());
    v["customDictionary"] = json!(pr.custom_dictionary);
    v["mailingAddress"] = json!(pr.mailing_address);
    v["pasteWithin"] = json!(pr.paste_within.code());
    v["pasteBetween"] = json!(pr.paste_between.code());
    v["pasteOther"] = json!(pr.paste_other.code());
    v["printTrackedFields"] = json!(pr.print_tracked_fields);
    v["printDraft"] = json!(pr.print_draft);
    v["keepLastAutoRecovered"] = json!(pr.keep_last_autorecovered);
    v["printInBackground"] = json!(pr.print_in_background);
    v["printPostScriptOverText"] = json!(s.doc.settings.print_postscript_over_text);
    v["defaultSaveFormat"] = json!(pr.default_save_format);
    v
}

/// A `customDictionary` param ready to apply: `((path, words), setting)`.
type CustomDictionaryState = ((Option<std::path::PathBuf>, Vec<String>), Option<String>);

/// What the custom dictionary becomes, or `None` without a `customDictionary` param. The file is checked and decoded while still only validating: a file
/// that passes the metadata and access checks but can't be decoded refuses the call before
/// `author`, `units`, `region` or any other setting changes.
fn custom_dictionary_param(s: &Session, v: &Value) -> Result<Option<CustomDictionaryState>, CmdError> {
    let setting = match v.get("customDictionary") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(f)) => file_setting("customDictionary", f)?,
        Some(_) => return Err(CmdError::Params("`customDictionary` must be a file path, or auto".into())),
    };
    Ok(Some((prepare_custom_dictionary(s, setting.as_deref())?, setting)))
}

/// The path the custom dictionary becomes and the words it holds, read before any setting is
/// applied. `None` (`auto`) means the default `custom-dictionary.txt` in the settings folder;
/// a missing default file is an empty dictionary, as it was before the setting was bound.
fn prepare_custom_dictionary(s: &Session, setting: Option<&str>) -> Result<(Option<std::path::PathBuf>, Vec<String>), CmdError> {
    match setting {
        Some(path_str) => {
            let path = std::path::PathBuf::from(path_str);
            let words = crate::custom_dict::read_custom_dictionary_words_checked(&path).map_err(CmdError::Failed)?;
            Ok((Some(path), words))
        }
        None => {
            let path = s.default_user_dict_path.clone();
            let words = match path.as_deref() {
                Some(def) if def.exists() => crate::custom_dict::read_custom_dictionary_words_checked(def).map_err(CmdError::Failed)?,
                _ => Vec::new(),
            };
            Ok((path, words))
        }
    }
}

/// The user's home folder: `USERPROFILE` first on Windows, `HOME` first elsewhere, skipping
/// empty values. The recent list reads it in the same order (#8865), so `~/…` means one folder.
fn home_dir() -> Option<std::path::PathBuf> {
    home_from(std::env::var_os("HOME"), std::env::var_os("USERPROFILE"))
}

/// [`home_dir`] without the environment: the order the two values are read in depends on the
/// platform, so it takes them as they are read.
fn home_from(home: Option<std::ffi::OsString>, userprofile: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    let set = |v: Option<std::ffi::OsString>| v.filter(|h| !h.is_empty()).map(std::path::PathBuf::from);
    let (first, second) = if cfg!(windows) { (userprofile, home) } else { (home, userprofile) };
    set(first).or_else(|| set(second))
}

/// Expand a folder path under the home folder with the saved settings' platform-specific prefix.
fn expand_home(key: &str, f: &str, home: Option<&std::path::Path>) -> Result<std::path::PathBuf, CmdError> {
    let prefix = if cfg!(windows) && f.starts_with("~\\") { "~\\" } else { "~/" };
    let Some(rest) = f.strip_prefix(prefix) else { return Ok(std::path::PathBuf::from(f)) };
    let Some(home) = home else {
        return Err(CmdError::Params(format!("`{key}`: cannot expand `{prefix}` because HOME or USERPROFILE is not set")));
    };
    // A Windows drive, device or root in the suffix would replace the home path on join.
    if prefix == "~\\"
        && matches!(std::path::Path::new(rest).components().next(), Some(std::path::Component::Prefix(_) | std::path::Component::RootDir))
    {
        return Err(CmdError::Params(format!("`{key}`: {f:?} must be relative to the home folder")));
    }
    Ok(home.join(rest))
}

/// A folder setting (`dictionariesFolder`, `userTemplatesFolder`): `auto` (or nothing) forgets
/// it; otherwise an existing folder, given as an absolute path or one starting with `~/` (`~\` also works on Windows).
/// With `local_only`, a network folder is refused before anything looks at it (#2852): even checking
/// that it exists would make Windows authenticate to that host.
fn folder_setting(key: &str, f: &str, local_only: bool) -> Result<Option<String>, CmdError> {
    let f = f.trim();
    if f.is_empty() || f.eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    if f.chars().count() > MAX_FOLDER_CHARS || f.chars().any(char::is_control) {
        return Err(CmdError::Params(format!("`{key}` isn't a folder path")));
    }
    let path = expand_home(key, f, home_dir().as_deref())?;
    if local_only && (super::templates::is_network_path(f) || super::templates::is_network_path(&path.to_string_lossy())) {
        return Err(CmdError::Params(format!("`{key}` can't be a network folder")));
    }
    if !path.is_absolute() {
        return Err(CmdError::Params(format!("`{key}`: {f:?} isn't a full path")));
    }
    // Its files are read from now on, and on every start: only from inside the read root (#3737).
    crate::file_access::check_read(&path.to_string_lossy()).map_err(CmdError::Failed)?;
    if !path.is_dir() {
        return Err(CmdError::Failed(format!("no folder at {}", path.display())));
    }
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// A file setting (`customDictionary`): `auto` (or nothing) forgets it; otherwise an existing
/// file, given as an absolute path or one starting with `~/`.
fn file_setting(key: &str, f: &str) -> Result<Option<String>, CmdError> {
    let f = f.trim();
    if f.is_empty() || f.eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    if f.chars().count() > MAX_FOLDER_CHARS || f.chars().any(char::is_control) {
        return Err(CmdError::Params(format!("`{key}` isn't a file path")));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).filter(|h| !h.is_empty()).map(std::path::PathBuf::from);
    let path = if let Some(rest) = f.strip_prefix("~/") {
        match home {
            Some(h) => h.join(rest),
            None => return Err(CmdError::Params(format!("`{key}`: cannot expand `~/` because HOME or USERPROFILE is not set"))),
        }
    } else {
        std::path::PathBuf::from(f)
    };
    if !path.is_absolute() {
        return Err(CmdError::Params(format!("`{key}`: {f:?} isn't a full path")));
    }
    match crate::io::check_regular_file_setting(&path, crate::custom_dict::MAX_CUSTOM_FILE_BYTES, key) {
        Ok(()) => {}
        Err(crate::io::FileCheckError::IsDirectory(msg) | crate::io::FileCheckError::IsSymlink(msg)) => return Err(CmdError::Params(msg)),
        Err(crate::io::FileCheckError::Access(msg) | crate::io::FileCheckError::NotFound(msg) | crate::io::FileCheckError::TooLarge(msg)) => {
            return Err(CmdError::Failed(msg));
        }
    }
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Search `folder` for Hunspell dictionaries before the system locations, from now on (the saved
/// setting, applied when the app starts and when it changes).
pub fn use_dictionaries_folder(folder: Option<&str>) {
    wordcraft_proof::set_dictionaries_folder(folder.map(std::path::PathBuf::from));
}

#[cfg(test)]
mod tests {
    use super::{expand_home, home_from};
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    fn os(s: &str) -> Option<OsString> {
        Some(OsString::from(s))
    }

    #[test]
    fn the_home_folder_is_the_profile_folder_on_windows_and_home_elsewhere() {
        let home = home_from(os("/home/u"), os("C:\\Users\\u"));
        let expected = if cfg!(windows) { PathBuf::from("C:\\Users\\u") } else { PathBuf::from("/home/u") };
        assert_eq!(home, Some(expected));
    }

    #[test]
    fn an_empty_home_folder_is_skipped_for_the_other_one() {
        assert_eq!(home_from(os(""), os("C:\\Users\\u")), Some(PathBuf::from("C:\\Users\\u")));
        assert_eq!(home_from(os(""), None), None);
    }

    #[test]
    fn no_home_folder_at_all_expands_to_nothing() {
        assert_eq!(home_from(None, None), None);
    }

    #[test]
    fn a_tilde_path_expands_under_the_home_folder() {
        let home = Path::new("/home/u");
        assert_eq!(expand_home("dictionariesFolder", "~/dic", Some(home)).unwrap(), PathBuf::from("/home/u/dic"));
        assert_eq!(expand_home("dictionariesFolder", "/abs/dic", Some(home)).unwrap(), PathBuf::from("/abs/dic"));
    }

    #[test]
    fn a_tilde_path_without_a_home_folder_is_refused() {
        let err = expand_home("dictionariesFolder", "~/dic", None).unwrap_err();
        assert!(format!("{err:?}").contains("cannot expand"), "{err:?}");
    }
}
