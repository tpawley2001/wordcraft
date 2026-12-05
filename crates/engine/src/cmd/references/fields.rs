use super::numbers::{para_numbers, ref_paragraph_result};
use super::prompts::Prompts;
use super::properties::{
    BodyCounts, BookmarkTextIndex, all_bookmarks, bookmark_ends_in_its_paragraph, bookmark_text_at, count_text, date_field_result, date_picture,
    doc_property_arg, doc_property_names_pages, doc_property_names_text_count, doc_property_result, new_property_value, set_summary_property,
    summary_property, text_result, text_result_in,
};
use super::toc::{heading_style_level, update_toc, update_toc_pages};
use super::{
    Anchor, Block, CharProps, CmdError, CmdResult, FieldCode, Float, InlineObject, NumFormat, OBJ, Paragraph, PartKind, Path, Pos, Selection,
    Session, ShapeKind, StoryRef, Value, Wrap, p, para_block, sel_result,
};
use wordcraft_layout::hit::ObjectHit;

#[cfg(test)]
pub(super) use super::properties::BODY_RECOUNTS;

/// Date fields keep their cached result when the property cannot identify an instant.
/// `default_picture` is used when the field has no `\@` picture.
fn document_date_result(instr: &str, value: &str, default_picture: &str) -> Option<String> {
    let date = chrono::DateTime::parse_from_rfc3339(value).ok()?;
    let unix = u64::try_from(date.timestamp()).ok()?;
    Some(date_result_at(instr, unix, default_picture))
}

/// The result of a CREATEDATE, SAVEDATE or PRINTDATE field for the instant `value`. Word keeps
/// these times to the minute (its DTTM date-time, [MS-DOC] 2.9.65, has no seconds), so the
/// seconds always show `00`; with no `\@` picture the field shows the date and the time the way
/// Word does in the field's language `lang` ([`super::document_date_text`]).
/// `None` (keep the cached result) when `value` names no instant.
fn document_time_result(instr: &str, value: &str, lang: Option<&str>) -> Option<String> {
    let date = chrono::DateTime::parse_from_rfc3339(value).ok()?;
    let unix = u64::try_from(date.timestamp()).ok()?;
    let unix = unix - unix % 60;
    Some(document_time_at(instr, unix, crate::cmd::local_offset_secs(unix), lang))
}

/// A core-properties creation date as seconds since the epoch, to the minute, and the UTC offset
/// to show it at: an instant (`2019-05-05T12:00:00Z`, any offset or fraction, or without the
/// seconds, `2019-05-05T12:00Z`, as W3CDTF allows) at the local offset, or a calendar date
/// (`2019-05-05`) at its own midnight, whatever the time zone. `None` for another form or a date
/// before 1970.
fn created_at(stamp: &str) -> Option<(u64, i64)> {
    let instant = chrono::DateTime::parse_from_rfc3339(stamp).ok().or_else(|| {
        // `%:z` takes `+01:00` but not `Z`.
        let utc = stamp.strip_suffix(['Z', 'z']).map(|t| format!("{t}+00:00"));
        chrono::DateTime::parse_from_str(utc.as_deref().unwrap_or(stamp), "%Y-%m-%dT%H:%M%:z").ok()
    });
    if let Some(t) = instant {
        let unix = u64::try_from(t.timestamp()).ok()?;
        let unix = unix - unix % 60;
        return Some((unix, crate::cmd::local_offset_secs(unix)));
    }
    let day = chrono::NaiveDate::parse_from_str(stamp, "%Y-%m-%d").ok()?;
    Some((u64::try_from(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp()).ok()?, 0))
}

/// The result of a CREATEDATE field for the document's creation date `created`
/// (ECMA-376 §17.16.5.11); `None` (keep the cached result) when it can't be read.
fn created_date_result(instr: &str, created: &str, lang: Option<&str>) -> Option<String> {
    let (unix, offset) = created_at(created.trim())?;
    Some(document_time_at(instr, unix, offset, lang))
}

/// The result of a CREATEDATE, SAVEDATE or PRINTDATE field for the instant `unix` shown at
/// `offset` seconds east of UTC (see [`document_time_result`]).
fn document_time_at(instr: &str, unix: u64, offset: i64, lang: Option<&str>) -> String {
    if let Some(picture) = date_picture(instr) {
        return text_result(instr, crate::cmd::insert::format_date_at(&picture, unix, offset));
    }
    let (y, m, d, hms, days) = crate::cmd::local_civil(unix, offset);
    text_result(instr, super::document_date_text(lang, y, m as usize, d, hms, days))
}

/// `instr`'s `\@` picture (or `default_picture`) applied to `unix` in local time.
fn date_result_at(instr: &str, unix: u64, default_picture: &str) -> String {
    let picture = date_picture(instr).unwrap_or_else(|| default_picture.into());
    text_result(instr, crate::cmd::insert::format_date_at(&picture, unix, crate::cmd::local_offset_secs(unix)))
}

/// The result Update Field gives a CREATEDATE, NUMWORDS, NUMCHARS, REVNUM, EDITTIME or DOCPROPERTY field
/// (DOCPROPERTY <name>: a custom property first, then a built-in one, #1798), reading `core` for
/// the properties and `counts` for the body's counts. `None` keeps the stored result.
fn document_info_result(
    doc: &wordcraft_doc::Document,
    core: &wordcraft_doc::CoreProps,
    counts: &mut BodyCounts,
    name: &str,
    instr: &str,
    lang: Option<&str>,
) -> Option<String> {
    match name {
        "CREATEDATE" => created_date_result(instr, &core.created, lang),
        "NUMWORDS" => Some(count_text(instr, counts.words(doc))),
        "NUMCHARS" => Some(count_text(instr, counts.non_white_chars(doc))),
        "REVNUM" => Some(count_text(instr, core.revision as usize)),
        // The kept total editing time in minutes (`TotalTime`), 0 with none; `\#` as DOCPROPERTY counts.
        "EDITTIME" => {
            let minutes = wordcraft_doc::total_editing_minutes(&super::properties::kept_app_property(doc, "TotalTime")).unwrap_or(0);
            Some(super::properties::doc_property_count(instr, minutes as usize))
        }
        "DOCPROPERTY" => doc_property_result(doc, core, counts, |value: &str, pic: &str| document_date_result(instr, value, pic), instr),
        _ => None,
    }
}

/// `None` when no field among `paths` is a DOCPROPERTY field, else the laid-out page count when
/// one names `Pages` (the layout is taken only then).
fn doc_property_pages(s: &mut Session, paths: &[(StoryRef, Path)]) -> Option<Option<usize>> {
    let instrs = || {
        paths.iter().filter_map(|(st, p)| s.doc.para(*st, p)).flat_map(|p| p.objects.iter()).filter_map(|o| match o {
            InlineObject::Field { instr, locked: false, .. } => Some(instr.as_str()),
            _ => None,
        })
    };
    if !instrs().any(|i| wordcraft_layout::fields::field_name(i) == "DOCPROPERTY") {
        return None;
    }
    let needs_pages = instrs().any(doc_property_names_pages);
    Some(needs_pages.then(|| s.layout().pages.len()))
}

/// Is the object a DOCPROPERTY field naming one of the body's text counts that already shows a
/// result? The refresh after Insert › Field leaves it alone (a new count field has none yet).
fn shows_text_count(o: &InlineObject) -> bool {
    matches!(o, InlineObject::Field { instr, result, .. } if !result.is_empty() && doc_property_names_text_count(instr))
}

/// The `\*` format switch value for a caption's number format (OOXML names work too).
pub fn seq_format(name: &str) -> &'static str {
    match name {
        "alphabetic" | "lowerLetter" => "alphabetic",
        "ALPHABETIC" | "upperLetter" => "ALPHABETIC",
        "roman" | "lowerRoman" => "roman",
        "ROMAN" | "upperRoman" => "ROMAN",
        _ => "ARABIC",
    }
}

/// Separators Word offers between a chapter number and a caption number.
pub const CHAPTER_SEPARATORS: [&str; 5] = ["-", ".", ":", "\u{2014}", "\u{2013}"];

/// Insert a caption below (or above) the caret's paragraph, table or object: the label, a chapter
/// number (`STYLEREF n \s` and a separator) and a `SEQ label \* format \s n` number
/// (ECMA-376 §17.16.5.56, §17.16.5.59).
pub(super) fn caption(s: &mut Session, v: &Value) -> CmdResult {
    let text = p::str(v, "text").unwrap_or("");
    let (para, above) = caption_paragraph(s, v, text)?;
    // A selected floating picture or shape of the main text: in a text box under it (#3129).
    let floating = crate::cmd::objects::object_selection(s)
        .and_then(|(pos, o)| o.frame().map(|(_, _, f)| (pos, f.clone())))
        .filter(|(pos, f)| f.wrap != Wrap::Inline && pos.story == StoryRef::Body);
    if let Some((pos, float)) = floating
        && let Some(pic) = s.layout().object(&pos, s.page_hint)
    {
        return floating_caption(s, &pic, &float, para, above);
    }
    let (story, at) = caption_site(s, above);
    s.doc.insert_block(story, &at, Block::Para(para))?;
    update_seq(s)?;
    let off = s.doc.para(story, &at).map_or(0, |p| p.len());
    s.sel = Selection::caret(Pos { story, path: at, off });
    sel_result(s)
}

/// The number (label, chapter and sequence number) a caption made with `references.caption`'s
/// parameters `v` would get at its insertion site, without changing the document or selection:
/// Insert Caption's preview.
pub fn caption_preview(s: &Session, v: &Value) -> Result<String, CmdError> {
    let (para, above) = caption_paragraph(s, v, "")?;
    // A floating object's caption box is anchored in the object's paragraph, so it counts
    // there, like a caption paragraph next to it.
    let (story, at) = caption_site(s, above);
    let mut doc = s.doc.clone();
    doc.insert_block(story, &at, Block::Para(para))?;
    update_seq_in(&mut doc, s.body_hides_deleted(), None)?;
    Ok(doc.para(story, &at).map_or_else(String::new, Paragraph::plain_text))
}

/// The caption paragraph for `references.caption`'s parameters `v` and caption text `text`, and
/// whether it goes above its item.
fn caption_paragraph(s: &Session, v: &Value, text: &str) -> Result<(Paragraph, bool), CmdError> {
    let label: String = p::str(v, "label").unwrap_or("Figure").chars().filter(|c| !matches!(c, '"' | '\\') && !c.is_control()).take(40).collect();
    let label = if label.trim().is_empty() { "Figure".to_string() } else { label.trim().to_string() };
    // SEQ identifiers are one word: Word joins a multi-word label with underscores.
    let ident = label.split_whitespace().collect::<Vec<_>>().join("_");
    // Without a position, the label's own (Insert Caption › Position, AutoCaption), else below.
    let above = match p::str(v, "position") {
        Some(pos) => pos == "above",
        None => s.doc.settings.captions.label(&label).is_some_and(|l| l.above),
    };
    let format = seq_format(p::str(v, "format").unwrap_or("ARABIC"));
    let chapter = p::u64(v, "chapter").filter(|l| (1..=9).contains(l));
    let sep = p::str(v, "separator").and_then(|x| CHAPTER_SEPARATORS.iter().find(|s| **s == x)).copied().unwrap_or("-");
    let mut para = Paragraph::new().styled("Caption");
    let field = |instr: String| InlineObject::Field {
        instr,
        result: String::new(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    if !p::bool(v, "excludeLabel").unwrap_or(false) {
        para.insert_text(0, &format!("{label} "), &CharProps::default())?;
    }
    let mut seq = format!("SEQ {ident} \\* {format}");
    if let Some(l) = chapter {
        para.insert_object(para.len(), field(format!("STYLEREF {l} \\s")), &CharProps::default())?;
        para.insert_text(para.len(), sep, &CharProps::default())?;
        seq.push_str(&format!(" \\s {l}"));
    }
    para.insert_object(para.len(), field(seq), &CharProps::default())?;
    if !text.is_empty() {
        para.insert_text(para.len(), &format!(": {text}"), &CharProps::default())?;
    }
    Ok((para, above))
}

/// Where a caption paragraph goes: its story and block path.
fn caption_site(s: &Session, above: bool) -> (StoryRef, Path) {
    // A selected picture, shape or chart: next to the paragraph holding it, in the same cell or
    // text box (#1230). Otherwise next to the caret's top-level block: a paragraph, or the whole
    // table it is in.
    let f = &s.sel.focus;
    let at = match crate::cmd::objects::object_selection(s) {
        Some((pos, _)) => {
            let k = pos.path.last();
            pos.path.with_last(if above { k } else { k.saturating_add(1) })
        }
        None => {
            let top = f.path.0.first().copied().unwrap_or(0) as usize;
            Path::top(if above { top } else { top.saturating_add(1) })
        }
    };
    (f.story, at)
}

/// The caption of the floating picture or shape `pic`, as Word makes it: in a text box with no
/// fill, outline or margins that fits its text, as wide as the picture and right under it (over
/// it with `above`), wrapped like it and anchored in its paragraph.
fn floating_caption(s: &mut Session, pic: &ObjectHit, float: &Float, para: Paragraph, above: bool) -> CmdResult {
    let id = s.doc.try_add_part(PartKind::TextBox, vec![para_block(para)])?;
    if let Some(part) = s.doc.parts.get_mut(&id) {
        part.body.auto_fit = true;
        part.body.inset = Some([0; 4]);
    }
    let (x, top) = (pic.rect.x - pic.origin.x, pic.rect.y - pic.origin.y);
    let obj = InlineObject::Shape {
        kind: ShapeKind::TextBox,
        w: pic.rect.w,
        h: 18.0,
        fill: None,
        stroke: None,
        stroke_width: 0.0,
        float: Float {
            wrap: float.wrap,
            wrap_text: float.wrap_text,
            h_rel: Anchor::Column,
            v_rel: Anchor::Paragraph,
            x,
            y: top + pic.rect.h,
            dist: float.dist,
            dist_top: float.dist_top,
            dist_bottom: float.dist_bottom,
            ..Float::default()
        },
        story: Some(id),
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    };
    let pos = pic.pos();
    let at = Pos { off: pos.off + OBJ.len_utf8(), ..pos };
    s.doc.insert_object(&at, obj, &CharProps::default())?;
    update_seq(s)?;
    // Keep the height the box fits to; above the picture, its bottom meets the picture's top.
    s.touch();
    if let Some(h) = s.layout().object(&at, pic.page).map(|o| o.rect.h) {
        let p = s.doc.para_mut(at.story, &at.path)?;
        if let Some(o) = p.object_at_mut(at.off) {
            o.set_size(pic.rect.w, h);
            if above && let Some(f) = o.float_mut() {
                f.y = top - h;
            }
        }
        p.touch();
    }
    s.sel = Selection::caret(s.doc.end_of(StoryRef::Part(id)));
    sel_result(s)
}

/// Renumber the body's LISTNUM fields and SEQ fields in document order. SEQ honours
/// `\* format`, `\s level` (restart after each heading of that level), `\r n` (reset to n),
/// `\c` (repeat) and `\h` (hide). LISTNUM uses shared level counters and `\l` / `\s`. Also
/// fill the STYLEREF fields of the body and its text boxes ([`wordcraft_layout::styleref`]):
/// chapter numbers (`STYLEREF n \s`, the last level-n heading's number, or its count when the
/// heading isn't numbered) and the text or number of the nearest paragraph of a style, without
/// the deletions the view hides.
pub fn update_seq(s: &mut Session) -> Result<(), CmdError> {
    update_seq_of(s, None)
}

/// [`update_seq`], storing only the results of the fields in `only` when it is given (a text box
/// anchored in the body): they are numbered with the whole body, the body's own fields keep theirs.
fn update_seq_of(s: &mut Session, only: Option<StoryRef>) -> Result<(), CmdError> {
    let hides_deleted = s.body_hides_deleted();
    update_seq_in(&mut s.doc, hides_deleted, only)
}

/// [`update_seq_of`] on a document: `hides_deleted` when the view hides the body's deletions.
fn update_seq_in(doc: &mut wordcraft_doc::Document, hides_deleted: wordcraft_layout::HideDeleted, only: Option<StoryRef>) -> Result<(), CmdError> {
    let keep = |r: &FieldResult| only.is_none_or(|story| r.0 == story);
    // Numbers first: a STYLEREF to a heading that holds a SEQ field shows its new number.
    let mut numbers = seq_results(doc);
    numbers.retain(keep);
    apply_results(doc, numbers)?;
    let mut refs = styleref_results(doc, hides_deleted);
    refs.retain(keep);
    apply_results(doc, refs)
}

/// A field's fresh result: its story and paragraph, its object index there and the text.
type FieldResult = (StoryRef, Path, usize, String);

/// LISTNUM's shared multilevel counters, independent of SEQ identifiers and restarts.
#[derive(Default)]
struct ListNumCount {
    levels: [u32; 9],
    /// Whether each level's counter was set (by a field at that level, `\s` included) since it
    /// was last reset by a shallower field: a deeper field shows a level not set as 1 and keeps a
    /// set one as it is, 0 from `\s 0` included (measured in Word 365).
    started: [bool; 9],
    last_heading: u8,
}

impl ListNumCount {
    fn result(&mut self, field: &FieldCode, heading: Option<u8>) -> String {
        let level = field.arg('l').and_then(listnum_level).unwrap_or_else(|| heading.unwrap_or_else(|| self.last_heading.saturating_add(1).min(9)));
        let index = usize::from(level.saturating_sub(1));
        let start = field.arg('s').and_then(|v| v.parse::<u32>().ok());
        for (i, (n, started)) in self.levels.iter_mut().zip(self.started.iter_mut()).enumerate() {
            if i < index {
                if !*started {
                    *n = 1;
                    *started = true;
                }
            } else if i == index {
                *n = start.unwrap_or_else(|| n.saturating_add(1));
                *started = true;
            } else {
                *n = 0;
                *started = false;
            }
        }
        let name = field.args.first().map(String::as_str).unwrap_or("NumberDefault");
        if name.eq_ignore_ascii_case("LegalDefault") {
            let parts: Vec<String> = self.levels.iter().take(usize::from(level)).map(u32::to_string).collect();
            return format!("{}.", parts.join("."));
        }
        let (fmt, prefix, suffix) = if name.eq_ignore_ascii_case("OutlineDefault") {
            outline_format(level)
        } else {
            let fmt = match level {
                2 | 5 | 8 => NumFormat::LowerLetter,
                3 | 6 | 9 => NumFormat::LowerRoman,
                _ => NumFormat::Decimal,
            };
            let (prefix, suffix) = match level {
                4..=6 => ("(", ")"),
                7..=9 => ("", "."),
                _ => ("", ")"),
            };
            (fmt, prefix, suffix)
        };
        let n = self.levels.get(index).copied().unwrap_or(0);
        format!("{prefix}{}{suffix}", fmt.format(n))
    }
}

/// The level a LISTNUM `\l` argument numbers at, or `None` when it isn't an integer. Word
/// (measured in Microsoft 365) numbers `\l 0` at level 1 and any level above 9 at 9; a negative
/// level also numbers at 9, as if read as a very large number.
fn listnum_level(arg: &str) -> Option<u8> {
    let (negative, digits) = match arg.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, arg.strip_prefix('+').unwrap_or(arg)),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if negative {
        return Some(9);
    }
    let significant = digits.trim_start_matches('0');
    Some(match significant.parse::<u8>() {
        _ if significant.is_empty() => 1,
        Ok(l) => l.min(9),
        Err(_) => 9,
    })
}

/// The number format, prefix and suffix of a level in the outline style (`OutlineDefault`).
fn outline_format(level: u8) -> (NumFormat, &'static str, &'static str) {
    match level {
        1 => (NumFormat::UpperRoman, "", "."),
        2 => (NumFormat::UpperLetter, "", "."),
        3 => (NumFormat::Decimal, "", "."),
        4 => (NumFormat::LowerLetter, "", ")"),
        5 => (NumFormat::Decimal, "(", ")"),
        6 | 8 => (NumFormat::LowerLetter, "(", ")"),
        _ => (NumFormat::LowerRoman, "(", ")"),
    }
}

/// AUTONUM, AUTONUMLGL and AUTONUMOUT's shared counters (ECMA-376 §17.16.5.4-6), separate from
/// LISTNUM's and SEQ's. Only a heading that holds one of these fields moves them, as in Word: a
/// heading without one changes nothing.
#[derive(Default)]
struct AutoNumCount {
    /// One counter per heading level, counted by fields in headings.
    levels: [u32; 9],
    /// The one counter of fields in body (non-heading) paragraphs; a counted heading restarts it.
    body: u32,
    /// The level of the last heading whose field was counted (0 when none).
    last_heading: u8,
}

impl AutoNumCount {
    /// Count a field of `name` in a paragraph of heading level `heading` and give its result.
    fn result(&mut self, name: &str, field: &FieldCode, heading: Option<u8>) -> String {
        let (level, n) = match heading.map(|l| l.clamp(1, 9)) {
            Some(l) => {
                let index = usize::from(l.saturating_sub(1));
                for (i, n) in self.levels.iter_mut().enumerate() {
                    if i == index {
                        *n = n.saturating_add(1);
                    } else if i > index {
                        *n = 0;
                    }
                }
                self.body = 0;
                self.last_heading = l;
                (l, self.levels.get(index).copied().unwrap_or(0))
            }
            None => {
                self.body = self.body.saturating_add(1);
                (self.last_heading.saturating_add(1), self.body)
            }
        };
        match name {
            "AUTONUMLGL" => {
                let heads = usize::from(if heading.is_some() { level } else { self.last_heading });
                let mut parts: Vec<String> = self.levels.iter().take(heads).map(|n| n.max(&1).to_string()).collect();
                if heading.is_none() {
                    parts.push(n.to_string());
                }
                let sep = if field.has('e') { "" } else { "." };
                format!("{}{sep}", parts.join("."))
            }
            "AUTONUMOUT" => {
                let (fmt, prefix, suffix) = outline_format(level.min(9));
                format!("{prefix}{}{suffix}", fmt.format(n))
            }
            _ => {
                let sep = field.arg('s').and_then(|s| s.chars().next()).unwrap_or('.');
                format!("{n}{sep}")
            }
        }
    }
}

/// The SEQ numbering so far while the document is walked in order.
#[derive(Default)]
struct SeqCount {
    listnum: ListNumCount,
    autonum: AutoNumCount,
    /// How many headings of each level there have been (for `\s`).
    headings: [u32; 9],
    /// Per sequence: its number, and the heading count it was last restarted at.
    seq: std::collections::HashMap<String, (u32, u32)>,
    /// Text boxes already counted: a story shown twice, or inside itself, counts once.
    boxes: std::collections::HashSet<u32>,
    /// Per bookmark (lower-cased name): every sequence's number where the bookmark ends.
    marks: std::collections::HashMap<String, std::collections::HashMap<String, u32>>,
    /// The bookmark numbers of an earlier walk, for a SEQ naming a bookmark that ends after it.
    known: Option<std::collections::HashMap<String, std::collections::HashMap<String, u32>>>,
    /// Whether a SEQ named a bookmark, so the walk runs again with [`SeqCount::known`].
    wants_marks: bool,
    out: Vec<FieldResult>,
}

impl SeqCount {
    /// Count one SEQ field and give its new result (`None` when it is locked). Identifiers ignore
    /// case; `\r n` takes `n` without its sign or fraction; `\h` hides the result unless a `\*`
    /// number format is there; a bookmark argument gives the sequence's number at the end of that
    /// bookmark and doesn't count; no identifier gives [`NO_SEQUENCE`] (measured in Word 365).
    fn seq_result(&mut self, f: &FieldCode, instr: &str, locked: bool) -> Option<String> {
        let Some(id) = f.args.first().map(|a| a.to_lowercase()) else {
            return (!locked).then(|| NO_SEQUENCE.to_string());
        };
        let fmt = wordcraft_layout::fields::format_switch(instr);
        let show = |n: u32| match f.arg('#') {
            Some(picture) => crate::cmd::table_formula::format_picture(f64::from(n), picture),
            None => wordcraft_layout::fields::field_number(instr, fmt.unwrap_or_default(), n),
        };
        if let Some(mark) = f.args.get(1) {
            self.wants_marks = true;
            if locked {
                return None;
            }
            let Some(known) = &self.known else { return Some(String::new()) };
            return Some(match known.get(&mark.to_lowercase()) {
                Some(at) => show(at.get(&id).copied().unwrap_or(0)),
                None => BOOKMARK_NOT_DEFINED.to_string(),
            });
        }
        let restart = f.arg('s').and_then(|l| l.parse::<usize>().ok()).and_then(|l| l.checked_sub(1)).and_then(|l| self.headings.get(l)).copied();
        let n = self.seq.entry(id).or_insert((0, 0));
        if let Some(epoch) = restart
            && n.1 != epoch
        {
            *n = (0, epoch);
        }
        let reset = f.arg('r').and_then(|r| r.parse::<f64>().ok()).filter(|r| r.is_finite());
        if let Some(r) = reset {
            // In range after the clamp, so the cast neither wraps nor saturates unexpectedly.
            n.0 = r.abs().trunc().min(f64::from(u32::MAX)) as u32;
        } else if !f.has('c') {
            n.0 = n.0.saturating_add(1);
        }
        let value = n.0;
        if locked {
            return None;
        }
        Some(if f.has('h') && fmt.is_none() { String::new() } else { show(value) })
    }

    /// Record every sequence's number where bookmark `name` ends.
    fn mark(&mut self, name: &str) {
        let at = self.seq.iter().map(|(k, v)| (k.clone(), v.0)).collect();
        self.marks.insert(name.to_lowercase(), at);
    }
}

/// What Word shows for a SEQ field without a sequence identifier.
pub const NO_SEQUENCE: &str = "Error! No sequence specified.";

/// The fresh results of LISTNUM and AUTONUM* fields (locked or unlocked) and unlocked SEQ fields
/// in the body and in the text boxes anchored there
/// ([`update_seq`]). A text box's fields count where the box is anchored, before the fields after
/// the anchor in its paragraph and after those before it (measured in Word for Windows). A locked
/// SEQ keeps its result but still counts, `\r` included; a SEQ in a tracked deletion keeps its
/// result and doesn't count, with markup shown or not (measured in Word for Windows, exporting).
fn seq_results(doc: &wordcraft_doc::Document) -> Vec<FieldResult> {
    let first = seq_walk(doc, None);
    if !first.wants_marks {
        return first.out;
    }
    // A SEQ naming a bookmark shows the number where the bookmark ends, which may come later:
    // walk again with the first walk's bookmark numbers (such a SEQ doesn't count, so they hold).
    seq_walk(doc, Some(first.marks)).out
}

/// One walk of the body in order, numbering its SEQ, LISTNUM and AUTONUM fields ([`seq_results`]).
fn seq_walk(doc: &wordcraft_doc::Document, known: Option<std::collections::HashMap<String, std::collections::HashMap<String, u32>>>) -> SeqCount {
    let mut count = SeqCount { known, ..SeqCount::default() };
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        if let Some(l) = heading_style_level(p) {
            count.listnum.last_heading = l;
        }
        if let Some(l) = heading_style_level(p)
            && let Some(k) = (l as usize).checked_sub(1)
            && let Some(n) = count.headings.get_mut(k)
        {
            *n = n.saturating_add(1);
        }
        count_seq(doc, StoryRef::Body, &path, p, &mut count);
    }
    count
}

/// Number the SEQ fields of paragraph `p` (at `path` in `story`) and of the text boxes anchored in it.
fn count_seq(doc: &wordcraft_doc::Document, story: StoryRef, path: &Path, p: &Paragraph, count: &mut SeqCount) {
    // The runs come in order and the objects by offset, so one cursor walks the deleted ranges.
    let mut deleted = p.deleted_ranges().into_iter().peekable();
    for (k, (off, o)) in p.objects_with_offsets().enumerate() {
        while deleted.next_if(|r| r.end <= off).is_some() {}
        let in_deletion = deleted.peek().is_some_and(|r| r.contains(&off));
        for id in o.text_boxes() {
            if count.boxes.insert(id) {
                let part = StoryRef::Part(id);
                for bp in doc.para_paths(part) {
                    if let Some(boxed) = doc.para(part, &bp) {
                        count_seq(doc, part, &bp, boxed, count);
                    }
                }
            }
        }
        if let InlineObject::BookmarkEnd { name } = o {
            count.mark(name);
        }
        let InlineObject::Field { instr, locked, .. } = o else { continue };
        let f = FieldCode::parse(instr);
        if f.name == "LISTNUM" {
            // A LISTNUM in a tracked deletion keeps its result and doesn't count, as SEQ does.
            if in_deletion {
                continue;
            }
            let result = count.listnum.result(&f, heading_style_level(p));
            count.out.push((story, path.clone(), k, result));
            continue;
        }
        if matches!(f.name.as_str(), "AUTONUM" | "AUTONUMLGL" | "AUTONUMOUT") {
            let result = count.autonum.result(&f.name, &f, heading_style_level(p));
            count.out.push((story, path.clone(), k, result));
            continue;
        }
        if f.name != "SEQ" || in_deletion {
            continue;
        }
        if let Some(r) = count.seq_result(&f, instr, *locked) {
            count.out.push((story, path.clone(), k, r));
        }
    }
}

/// The fresh results of the unlocked STYLEREF fields in the body and in the text boxes anchored
/// there, which look from their anchor's paragraph ([`update_seq`]), from the text `doc` holds
/// without the body text `hide` leaves out: the SEQ fields in the headings they find should
/// already show their numbers.
fn styleref_results(doc: &wordcraft_doc::Document, hide: wordcraft_layout::HideDeleted) -> Vec<FieldResult> {
    let mut out = Vec::new();
    // Built on the first STYLEREF.
    let mut styles: Option<wordcraft_layout::styleref::StyleIndex> = None;
    let mut body = Path::top(0);
    for (story, path) in doc.body_para_paths() {
        if story == StoryRef::Body {
            body = path.clone();
        }
        let Some(p) = doc.para(story, &path) else { continue };
        for (k, o) in p.objects.iter().enumerate() {
            let InlineObject::Field { instr, locked: false, .. } = o else { continue };
            if FieldCode::parse(instr).name != "STYLEREF" {
                continue;
            }
            let ix = styles.get_or_insert_with(|| wordcraft_layout::styleref::StyleIndex::build(doc, hide));
            if let Some(i) = ix.index_of(&body) {
                out.push((story, path.clone(), k, ix.eval(instr, wordcraft_layout::styleref::At::Body(i))));
            }
        }
    }
    out
}

/// What Word prints for a `REF` to a bookmark the document doesn't have.
pub const REFERENCE_NOT_FOUND: &str = "Error! Reference source not found.";

/// What Word shows for a `REF` that sits inside the bookmark it names.
pub const BOOKMARK_SELF_REFERENCE: &str = "Error! Not a valid bookmark self-reference.";

/// What Word shows for a `REF`, `PAGEREF` or `NOTEREF` that names no bookmark.
pub const NO_BOOKMARK_NAME: &str = "Error! No bookmark name given.";

/// What Word prints for a `DOCVARIABLE` field without a variable name.
pub const DOC_VARIABLE_NOT_DEFINED: &str = "Error! Document Variable not defined.";

/// What Word prints for a `DOCVARIABLE` field whose variable is missing or empty.
pub const NO_DOC_VARIABLE: &str = "Error! No document variable supplied.";

/// What Word shows for a `PAGEREF` or `NOTEREF` to a bookmark the document doesn't have.
pub const BOOKMARK_NOT_DEFINED: &str = "Error! Bookmark not defined.";

/// The fresh results of the body's unlocked REF fields as output shows them: the bookmark's
/// text, or Word's error when the document lacks the bookmark (measured in Word for Windows);
/// with `\r`, `\n` or `\w`, the number of the body paragraph the bookmark starts in, and with `\p`
/// "above" or "below" (after the number with a number switch), as F9 computes them (Word's output
/// computes them too, measured in Word for Windows; such a REF to a bookmark outside the body
/// keeps its stored result, see [`ref_paragraph_result`] for the others). A REF showing the
/// bookmark's text keeps its stored result when the bookmark ends in a later paragraph: Word shows such
/// a bookmark's paragraphs as paragraphs of the result, which a field's one-paragraph result
/// can't hold (measured in Word for Windows). A bookmark in a header, footer, footnote, endnote,
/// comment or text box is found too, and a REF to it shows that text as `stored` holds it, its
/// own fields not yet refreshed, as Word's output does (measured in Word for Windows). The
/// document's bookmarks are looked up once, and each bookmark's text read once, however many
/// fields refer to it. A REF inside the bookmark it names shows Word's self-reference error, and
/// one that names no bookmark Word's error for that, whatever the switches. `error` is what a REF to a missing bookmark shows
/// ([`REFERENCE_NOT_FOUND`] in English).
fn ref_results(doc: &wordcraft_doc::Document, stored: &wordcraft_doc::Document, error: &str) -> Vec<FieldResult> {
    let mut out = Vec::new();
    let mut starts: std::collections::HashMap<String, Pos> = std::collections::HashMap::new();
    for (name, start) in all_bookmarks(doc) {
        // The first of two bookmarks with one name, as `bookmark_text` takes.
        starts.entry(name).or_insert(start);
    }
    // A bookmark's text, `None` when it ends in a later paragraph.
    let mut texts: std::collections::HashMap<String, Option<String>> = std::collections::HashMap::new();
    let mut ranges = None;
    // Built once, when a paragraph number or position is asked for.
    let mut numbers = None;
    // Output reads SET's stored value, including results of nested fields, without evaluating it.
    // A REF before the first SET uses the final value; later REFs use the preceding SET.
    let mut last_set = std::collections::HashMap::new();
    for path in stored.para_paths(StoryRef::Body) {
        let Some(p) = stored.para(StoryRef::Body, &path) else { continue };
        for o in &p.objects {
            if let InlineObject::Field { instr, result, .. } = o
                && wordcraft_layout::fields::field_name(instr) == "SET"
                && let Some((name, _)) = set_args(instr)
                && (last_set.contains_key(&name) || last_set.len() < MAX_SET)
            {
                last_set.insert(name, result.clone());
            }
        }
    }
    let mut set = std::collections::HashMap::new();
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        let offsets: Vec<usize> = p.objects_with_offsets().map(|(off, _)| off).collect();
        for (k, o) in p.objects.iter().enumerate() {
            let InlineObject::Field { instr, result, locked, .. } = o else { continue };
            let name = wordcraft_layout::fields::field_name(instr);
            if name == "SET"
                && let Some((name, _)) = set_args(instr)
                && (set.contains_key(&name) || set.len() < MAX_SET)
            {
                set.insert(name, result.clone());
            }
            if *locked || name != "REF" {
                continue;
            }
            let f = FieldCode::parse(instr);
            let target = f.args.first().map(|s| s.split('\\').next().unwrap_or("").trim_matches('"')).unwrap_or("");
            if target.is_empty() {
                out.push((StoryRef::Body, path.clone(), k, NO_BOOKMARK_NAME.to_string()));
                continue;
            }
            if let Some(off) = offsets.get(k) {
                let ranges = ranges.get_or_insert_with(|| BookmarkRanges::build(doc));
                if let Some(err) = self_reference_error("REF", instr, target, (StoryRef::Body, &path, *off), ranges) {
                    out.push((StoryRef::Body, path.clone(), k, err.to_string()));
                    continue;
                }
            }
            let paragraph = paragraph_switches(instr);
            let key = target.to_lowercase();
            let set_value = || set.get(&key).or_else(|| last_set.get(&key)).cloned();
            let Some(start) = starts.get(target) else {
                // Word's SET creates its bookmark when it is updated: without a bookmark of that
                // name (any case), output shows the error rather than the SET's stored text.
                let bookmarked = || starts.keys().any(|b| b.to_lowercase() == key);
                let result = bookmarked().then(set_value).flatten().map(|r| text_result(instr, r)).unwrap_or_else(|| error.to_string());
                out.push((StoryRef::Body, path.clone(), k, result));
                continue;
            };
            if let Some((number, position)) = paragraph {
                // Never the paragraph's text: what this can't work out keeps the stored result.
                if start.story != StoryRef::Body || unsupported_number_switches(instr) {
                    continue;
                }
                let numbers = numbers.get_or_insert_with(|| para_numbers(doc));
                let from = offsets.get(k).map(|off| (&path, *off));
                if let Some(r) = from.and_then(|from| ref_paragraph_result(numbers, start, Some(from), number, position)) {
                    out.push((StoryRef::Body, path.clone(), k, text_result(instr, r)));
                }
                continue;
            }
            let text = texts.entry(target.to_string()).or_insert_with(|| {
                let source = if start.story == StoryRef::Body { doc } else { stored };
                bookmark_ends_in_its_paragraph(source, target, start).then(|| bookmark_text_at(source, target, start)).flatten()
            });
            if let Some(r) = text.clone() {
                // The reader places an empty bookmark before a SET whose result it encloses.
                let r = if r.is_empty() { set_value().unwrap_or(r) } else { r };
                out.push((StoryRef::Body, path.clone(), k, text_result(instr, r)));
            }
        }
    }
    out
}

/// Put `results` into their fields, clearing `w:dirty` (a computed result is no longer stale:
/// Word's F9 clears it too).
fn apply_results(doc: &mut wordcraft_doc::Document, results: Vec<FieldResult>) -> Result<(), CmdError> {
    for (story, path, k, r) in results {
        let para = doc.para_mut(story, &path)?;
        if let Some(InlineObject::Field { result, dirty, .. }) = para.objects.get_mut(k) {
            *result = r;
            *dirty = false;
        }
        para.touch();
    }
    Ok(())
}

/// `results` less those its fields already show.
fn changed(doc: &wordcraft_doc::Document, mut results: Vec<FieldResult>) -> Vec<FieldResult> {
    results.retain(|(story, path, k, r)| {
        !matches!(doc.para(*story, path).and_then(|p| p.objects.get(*k)), Some(InlineObject::Field { result, .. }) if result == r)
    });
    results
}

/// What output needs from the session to fill session-bound fields in headers and footers
/// (FILENAME, USERNAME, USERINITIALS, USERADDRESS); see [`output_fields_in`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputContext {
    /// The document's file name (`FILENAME`).
    pub file_name: String,
    /// The document's full path (`FILENAME \p`).
    pub file_path: String,
    /// The user's name (`USERNAME`).
    pub user_name: String,
    /// The user's initials (`USERINITIALS`).
    pub user_initials: String,
    /// The user's mailing address (`USERADDRESS`), lines separated by `\n`.
    pub user_address: String,
}

/// The document as Word prints and exports it (PDF, print jobs, page images). Laying a document
/// out for output, Word fills in the body's LISTNUM and AUTONUM* fields regardless of lock, and
/// unlocked SEQ, STYLEREF and REF fields, even with
/// "Update fields before printing" off, while NUMWORDS, FILENAME, the summary properties and
/// formulas keep their stored results (measured with Word for Windows, printing and exporting
/// fields whose stored results were wrong). Unlocked body IF fields, except the body's last
/// field, refresh when the body contains SEQ, REF, DATE, PRINTDATE, SAVEDATE, PAGE, NUMPAGES,
/// SECTION or SECTIONPAGES. Nested conditions use stored results, but an unlocked body IF
/// whose condition holds a nested PAGE, NUMPAGES or SECTIONPAGES compares that field's value on
/// its page, last field or not ([`page_if_fields`]); chosen branches containing nested fields
/// keep their result. In headers and footers,
/// the summary properties
/// (TITLE, AUTHOR ...), LASTSAVEDBY, DATE, TIME, a QUOTE of one quoted text, NUMWORDS, NUMCHARS,
/// REVNUM, CREATEDATE, DOCPROPERTY and INFO of these properties show their current
/// values too, while the same fields in the body and in notes keep theirs (measured with
/// Microsoft 365 Word's PDF export). The document itself keeps its stored results.
/// Unlocked PRINTDATE and SAVEDATE fields show the output time in every story: Word's PDF export
/// treats the output as a save, so SAVEDATE shows neither its stored result nor the last-saved date.
/// STYLEREF results here keep every tracked deletion; [`output_fields_in`] leaves out those the
/// output leaves out.
/// `None` when every such field already shows its fresh result, so nothing is copied then.
/// A `REF` to a missing bookmark shows Word's error in the interface language
/// ([`crate::set_reference_error`]).
pub fn output_fields(doc: &wordcraft_doc::Document) -> Option<wordcraft_doc::Document> {
    output_fields_in(doc, None, wordcraft_layout::HideDeleted::default())
}

/// [`output_fields`] with what the session knows (`ctx`): in headers and footers, FILENAME shows
/// the file's name (`\p`: its full path), USERNAME and USERINITIALS the user's, as in Word's PDF
/// export (measured with Microsoft 365 Word), and DOCVARIABLE its variable's value (empty when the
/// document has no such variable, not Update Field's error text). Without a context those keep
/// their results. STYLEREF results leave out the body deletions `hide` says the output leaves
/// out (as Word: hidden deletions are left out, those struck through are kept).
pub fn output_fields_in(
    doc: &wordcraft_doc::Document,
    ctx: Option<&OutputContext>,
    hide: wordcraft_layout::HideDeleted,
) -> Option<wordcraft_doc::Document> {
    let error = crate::locale::reference_error();
    output_fields_with(doc, ctx, error.as_deref().unwrap_or(REFERENCE_NOT_FOUND), hide)
}

/// [`output_fields_in`], with `ref_error` for a `REF` to a missing bookmark.
pub(crate) fn output_fields_with(
    doc: &wordcraft_doc::Document,
    ctx: Option<&OutputContext>,
    ref_error: &str,
    hide: wordcraft_layout::HideDeleted,
) -> Option<wordcraft_doc::Document> {
    // Numbers first, then the fields that read them: a STYLEREF to a heading holding a SEQ field,
    // and a REF to a bookmarked caption, show the new number.
    let seq = changed(doc, seq_results(doc));
    let mut out = (!seq.is_empty()).then(|| doc.clone());
    if let Some(d) = out.as_mut() {
        apply_results(d, seq).ok()?;
    }
    let styles = changed(out.as_ref().unwrap_or(doc), styleref_results(out.as_ref().unwrap_or(doc), hide));
    if !styles.is_empty() {
        apply_results(out.get_or_insert_with(|| doc.clone()), styles).ok()?;
    }
    let refs = changed(out.as_ref().unwrap_or(doc), ref_results(out.as_ref().unwrap_or(doc), doc, ref_error));
    if !refs.is_empty() {
        apply_results(out.get_or_insert_with(|| doc.clone()), refs).ok()?;
    }
    let parts = changed(out.as_ref().unwrap_or(doc), header_footer_results(out.as_ref().unwrap_or(doc), ctx));
    if !parts.is_empty() {
        apply_results(out.get_or_insert_with(|| doc.clone()), parts).ok()?;
    }
    let printed = changed(out.as_ref().unwrap_or(doc), printdate_results(out.as_ref().unwrap_or(doc)));
    if !printed.is_empty() {
        apply_results(out.get_or_insert_with(|| doc.clone()), printed).ok()?;
    }
    let conditions = changed(doc, output_if_results(doc, out.as_ref().unwrap_or(doc)));
    if !conditions.is_empty() {
        apply_results(out.get_or_insert_with(|| doc.clone()), conditions).ok()?;
    }
    let paged = changed(out.as_ref().unwrap_or(doc), page_if_results(out.as_ref().unwrap_or(doc)));
    if !paged.is_empty() {
        apply_results(out.get_or_insert_with(|| doc.clone()), paged).ok()?;
    }
    out
}

/// `doc` with each unlocked body IF field whose condition holds a nested PAGE, NUMPAGES or
/// SECTIONPAGES field showing the branch that field's value on the IF's page chooses, as Word
/// shows, prints and saves it as plain text without an update, the way a PAGE field always shows
/// its page (measured with Microsoft 365 Word). The other fields nested in the condition compare
/// as in [`output_fields`]. `None` when no such field changes.
pub fn page_if_fields(doc: &wordcraft_doc::Document) -> Option<wordcraft_doc::Document> {
    let results = changed(doc, page_if_results(doc));
    if results.is_empty() {
        return None;
    }
    let mut out = doc.clone();
    apply_results(&mut out, results).ok()?;
    Some(out)
}

/// Whether a nested field's text depends on the page it is on.
fn page_nested(instr: &str) -> bool {
    matches!(wordcraft_layout::fields::field_name(instr).as_str(), "PAGE" | "NUMPAGES" | "SECTIONPAGES")
}

/// The results of [`page_if_fields`]; the pages come from one layout of `doc`, made only when the
/// body has such a field.
fn page_if_results(doc: &wordcraft_doc::Document) -> Vec<FieldResult> {
    let mut found = Vec::new();
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        for ((off, o), k) in p.objects_with_offsets().zip(0usize..) {
            if let InlineObject::Field { instr, locked: false, code_paras: Some(cp), .. } = o
                && wordcraft_layout::fields::field_name(instr) == "IF"
                && cp.nested.iter().any(|n| page_nested(&n.instr))
            {
                found.push((path.clone(), k, off));
            }
        }
    }
    if found.is_empty() {
        return Vec::new();
    }
    let pages = crate::cmd::PageNumbers::of(doc);
    let mut out = Vec::new();
    for (path, k, off) in found {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        let Some(InlineObject::Field { instr, code_paras: Some(cp), .. }) = p.objects.get(k) else { continue };
        let Some(ctx) = pages.field_ctx(&Pos { story: StoryRef::Body, path: path.clone(), off }) else { continue };
        let mut on_page = false;
        let fresh = super::conditional::fresh_condition(instr, cp, false, &mut |nested| {
            if page_nested(&nested.instr) {
                on_page = true;
                return Some(wordcraft_layout::fields::field_text(&nested.instr, "", &ctx).0);
            }
            output_nested_text(doc, doc, p, k, nested)
        });
        if let Some((fresh, code)) = fresh.filter(|_| on_page)
            && let Some(result) = super::conditional::result(&fresh, Some(&code))
        {
            out.push((StoryRef::Body, path, k, result));
        }
    }
    out
}

/// Output is a print (and, for SAVEDATE, a save): use one instant for unlocked PRINTDATE and
/// SAVEDATE fields across all stories.
fn printdate_results(doc: &wordcraft_doc::Document) -> Vec<FieldResult> {
    let now = crate::cmd::now_iso();
    let mut out = Vec::new();
    for story in std::iter::once(StoryRef::Body).chain(doc.parts.keys().copied().map(StoryRef::Part)) {
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            for (k, o) in p.objects.iter().enumerate() {
                let InlineObject::Field { instr, locked: false, .. } = o else { continue };
                if matches!(wordcraft_layout::fields::field_name(instr).as_str(), "PRINTDATE" | "SAVEDATE")
                    && let Some(result) = document_time_result(instr, &now, field_lang(doc, p, k).as_deref())
                {
                    out.push((story, path.clone(), k, result));
                }
            }
        }
    }
    out
}

/// Whether a field of this name makes the output refresh the body's IF fields.
fn output_if_trigger(name: &str) -> bool {
    matches!(name, "SEQ" | "REF" | "DATE" | "PRINTDATE" | "SAVEDATE" | "PAGE" | "NUMPAGES" | "SECTION" | "SECTIONPAGES")
}

/// Read the original body, including table cells, so refreshed references cannot change the
/// stored values used in nested IF conditions. A range field also counts as the last field.
/// Under the same condition, an unlocked formula (`=`) holding nested REF fields shows the result
/// worked out from the bookmarks' text in `current` (the copy with the fields refreshed so far),
/// as Microsoft 365 Word's PDF export does; other formulas keep their stored results.
fn output_if_results(doc: &wordcraft_doc::Document, current: &wordcraft_doc::Document) -> Vec<FieldResult> {
    let mut candidates = Vec::new();
    let mut trigger = false;
    let mut last = None;
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        for (k, o) in p.objects.iter().enumerate() {
            let (InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. }) = o else { continue };
            last = Some((path.clone(), k));
            let name = wordcraft_layout::fields::field_name(instr);
            trigger |= output_if_trigger(&name);
            // A field nested in another field's code counts too (measured with Microsoft 365
            // Word), even when the outer code was edited since the nested fields were recorded.
            if let InlineObject::Field { code_paras: Some(cp), .. } = o {
                trigger |= cp.nested.iter().any(|n| output_if_trigger(&wordcraft_layout::fields::field_name(&n.instr)));
            }
            if let InlineObject::Field { locked: false, code_paras, .. } = o
                && name == "IF"
                && let Some(result) = match fresh_if_condition(doc, current, p, k, instr, code_paras.as_deref()) {
                    Some((fresh, code)) => super::conditional::result(&fresh, Some(&code)),
                    None => super::conditional::result(instr, code_paras.as_deref()),
                }
            {
                candidates.push((StoryRef::Body, path.clone(), k, result));
            }
            if let InlineObject::Field { locked: false, code_paras, .. } = o
                && let Some(result) = super::nested_ref_formula::result(current, &path, instr, code_paras.as_deref())
            {
                candidates.push((StoryRef::Body, path.clone(), k, result));
            }
        }
    }
    if !trigger {
        return Vec::new();
    }
    candidates.retain(|(_, path, k, _)| !last.as_ref().is_some_and(|(p, i)| p == path && i == k));
    candidates
}

/// An IF's code with each nested REF or DATE/TIME in its condition showing its value now, and a
/// copy of `code` matching it, or `None` when nothing changes (no lengths recorded, an edited code,
/// no such nested field). Word's PDF export compares a nested REF's bookmark text and a nested
/// DATE's current date (measured with Microsoft 365 Word); every other nested field (`=`,
/// DOCPROPERTY, MERGEFIELD, ...) and a missing bookmark keep their stored text.
fn fresh_if_condition(
    doc: &wordcraft_doc::Document,
    current: &wordcraft_doc::Document,
    p: &Paragraph,
    k: usize,
    instr: &str,
    code: Option<&wordcraft_doc::para::CodeParas>,
) -> Option<(String, wordcraft_doc::para::CodeParas)> {
    super::conditional::fresh_condition(instr, code?, true, &mut |nested| output_nested_text(doc, current, p, k, nested))
}

/// What output compares for a field nested in the condition of the IF at object `k` of `p`: a
/// REF's bookmark text in `current`, a DATE's or TIME's value now; `None` (the stored text) for
/// any other nested field.
fn output_nested_text(
    doc: &wordcraft_doc::Document,
    current: &wordcraft_doc::Document,
    p: &Paragraph,
    k: usize,
    nested: &wordcraft_doc::para::NestedCode,
) -> Option<String> {
    let name = wordcraft_layout::fields::field_name(&nested.instr);
    match name.as_str() {
        "REF" => super::nested_ref_formula::ref_text(current, &nested.instr),
        "DATE" | "TIME" => {
            let lang = field_lang(doc, p, k);
            let pic = date_picture(&nested.instr).unwrap_or_else(|| default_picture(&name, lang.as_deref()));
            Some(date_field_result(&nested.instr, &pic, lang.as_deref()))
        }
        _ => None,
    }
}

/// The fresh results output shows for the unlocked fields in every header and footer (each
/// section's default, first-page and even-page ones, table cells included): the summary
/// properties and LASTSAVEDBY, DATE and TIME, a QUOTE of one quoted text, and NUMWORDS,
/// NUMCHARS, REVNUM, EDITTIME, CREATEDATE and DOCPROPERTY (but `Pages`), and INFO of one of these
/// properties, each as Update Field in that header would store it (Word's PDF export shows them
/// current, measured with Microsoft 365 Word). With the session's `ctx`, FILENAME, USERNAME,
/// USERINITIALS, USERADDRESS and DOCVARIABLE too ([`session_result`]). A summary property field that gives
/// the property a new value keeps its result: output never changes a property. Every other field
/// keeps what it shows.
fn header_footer_results(doc: &wordcraft_doc::Document, ctx: Option<&OutputContext>) -> Vec<FieldResult> {
    use wordcraft_doc::PartKind;
    let mut out = Vec::new();
    // The body's counts, each taken once when a field needs it (no result is written here).
    let mut counts = BodyCounts::new(None);
    for (id, part) in &doc.parts {
        if !matches!(part.kind, PartKind::Header | PartKind::Footer) {
            continue;
        }
        let story = StoryRef::Part(*id);
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            for (k, o) in p.objects.iter().enumerate() {
                let InlineObject::Field { instr, locked: false, .. } = o else { continue };
                let name = wordcraft_layout::fields::field_name(instr);
                // `INFO Title` shows what `TITLE` would; the rest of the code reads as that field's.
                let (name, instr) = match name.as_str() {
                    "INFO" => match info_property(instr) {
                        Some(pair) => pair,
                        None => continue,
                    },
                    _ => (name, instr.as_str()),
                };
                let lang = field_lang(doc, p, k);
                let fresh = match name.as_str() {
                    "TITLE" | "SUBJECT" | "AUTHOR" | "KEYWORDS" | "COMMENTS" if new_property_value(instr).is_none() => {
                        Some(text_result_in(instr, summary_property(&doc.core, &name).to_string(), lang.as_deref()))
                    }
                    "LASTSAVEDBY" => Some(text_result_in(instr, doc.core.last_modified_by.clone(), lang.as_deref())),
                    "DATE" | "TIME" => {
                        let pic = date_picture(instr).unwrap_or_else(|| default_picture(&name, lang.as_deref()));
                        Some(date_field_result(instr, &pic, lang.as_deref()))
                    }
                    "QUOTE" => quote_literal(instr).map(|text| text_result_in(instr, text, lang.as_deref())),
                    // Output has no layout to count pages from: DOCPROPERTY Pages keeps its result.
                    "DOCPROPERTY" if doc_property_names_pages(instr) => None,
                    "CREATEDATE" | "NUMWORDS" | "NUMCHARS" | "REVNUM" | "EDITTIME" | "DOCPROPERTY" => {
                        document_info_result(doc, &doc.core, &mut counts, &name, instr, lang.as_deref())
                    }
                    _ => ctx.and_then(|ctx| session_result(doc, ctx, &name, instr)),
                };
                out.extend(fresh.map(|r| (story, path.clone(), k, r)));
            }
        }
    }
    out
}

/// The field an `INFO <Property>` field shows the result of, and the code read as that field's
/// (`INFO Title \* Upper` reads as `Title \* Upper`). `None` for a property output keeps.
fn info_property(instr: &str) -> Option<(String, &str)> {
    let rest = instr.trim_start().split_once(char::is_whitespace)?.1.trim_start();
    let name = wordcraft_layout::fields::field_name(rest);
    matches!(
        name.as_str(),
        "TITLE" | "SUBJECT" | "AUTHOR" | "KEYWORDS" | "COMMENTS" | "LASTSAVEDBY" | "NUMWORDS" | "NUMCHARS" | "REVNUM" | "EDITTIME" | "CREATEDATE"
    )
    .then_some((name, rest))
}

/// What output shows for a header or footer field that reads the session: FILENAME, USERNAME,
/// USERINITIALS, USERADDRESS (one with a quoted text keeps its result: output changes no setting) and
/// DOCVARIABLE (empty, not the error text, when the variable is not defined). `None` keeps the
/// stored result.
fn session_result(doc: &wordcraft_doc::Document, ctx: &OutputContext, name: &str, instr: &str) -> Option<String> {
    let text = match name {
        "FILENAME" if has_switch(instr, 'p') => ctx.file_path.clone(),
        "FILENAME" => ctx.file_name.clone(),
        "USERNAME" | "USERINITIALS" | "USERADDRESS" if new_property_value(instr).is_some() => return None,
        "USERNAME" => ctx.user_name.clone(),
        "USERINITIALS" => ctx.user_initials.clone(),
        "USERADDRESS" => return Some(address_result(instr, &ctx.user_address)),
        "DOCVARIABLE" => return Some(doc.doc_var(&doc_property_arg(instr)?).map_or_else(String::new, |v| text_result(instr, v.to_string()))),
        _ => return None,
    };
    Some(text_result(instr, text))
}

/// A USERADDRESS result: the address with its `\*` formats, each line ending in a line break
/// as ADDRESSBLOCK's lines do.
fn address_result(instr: &str, address: &str) -> String {
    text_result(instr, address.replace("\r\n", "\n").replace(['\r', '\n'], "\u{b}"))
}

/// A `QUOTE "text"` result: one quoted argument, optionally with a date picture.
/// Unsupported forms keep their cached result; callers apply `\*` formats afterwards.
fn quote_literal(instr: &str) -> Option<String> {
    let f = FieldCode::parse(instr);
    if f.name != "QUOTE" || f.switches.iter().any(|(c, _)| !matches!(c, '*' | '@')) {
        return None;
    }
    // Words after a switch's argument (`\@ yyyy MM`: an unquoted picture ends at the space) are
    // not more text to quote.
    let words = super::field_words(instr);
    let text = f.args.first()?;
    if words.get(2).is_some_and(|(w, quoted)| *quoted || !w.starts_with('\\')) {
        return None;
    }
    match words.get(1) {
        Some((w, true)) if w == text => {
            let Some((_, picture)) = f.switches.iter().find(|(c, _)| *c == '@') else { return Some(text.clone()) };
            let picture = picture.as_deref()?;
            // Unverified: most likely Word shares Sort by Date's date-text reader with QUOTE.
            // Only the date/time forms recorded in quote_date_picture were measured in Word.
            let date = crate::cmd::sort_keys::date_parts(text)?;
            let days = crate::cmd::controls::days_from_civil(date.year, date.month, date.day);
            Some(crate::cmd::insert::format_date_parts(picture, date.year, date.month as usize, date.day, date.time, days))
        }
        _ => None,
    }
}

/// For a REF that shows where its bookmark's paragraph is rather than its text: its paragraph
/// number switch (`\w`, `\r` or `\n`), if any, and whether it has `\p` (above or below). `None`
/// for a REF that shows the bookmark's text.
fn paragraph_switches(instr: &str) -> Option<(Option<char>, bool)> {
    let number = ['w', 'r', 'n'].into_iter().find(|c| has_switch(instr, *c));
    let position = has_switch(instr, 'p');
    (number.is_some() || position).then_some((number, position))
}

/// Whether a paragraph-number REF has `\d` (a separator) or `\t` (the number without its text),
/// which aren't supported: it keeps its stored result.
fn unsupported_number_switches(instr: &str) -> bool {
    has_switch(instr, 'd') || has_switch(instr, 't')
}

/// What Update Field gives a REF with a paragraph number switch or `\p` ([`paragraph_switches`])
/// to the body bookmark starting at `start`, from the field's body place `from`: `Some(None)` keeps
/// the stored result, as for a bookmark outside the body and the unsupported switches, never the
/// paragraph's text. `None` for any other field. `numbers` is built on first use.
fn paragraph_result(
    doc: &wordcraft_doc::Document,
    numbers: &mut Option<super::numbers::ParaNumbers>,
    (name, instr, start): (&str, &str, Option<&Pos>),
    from: Option<(&Path, usize)>,
) -> Option<Option<String>> {
    let (number, position) = paragraph_switches(instr).filter(|_| name == "REF")?;
    let Some(start) = start.filter(|_| !unsupported_number_switches(instr)) else { return Some(None) };
    let numbers = numbers.get_or_insert_with(|| para_numbers(doc));
    Some(ref_paragraph_result(numbers, start, from, number, position))
}

/// Whether `instr` has the one-letter switch `\sw`, also run together with another (`\p\h`).
pub(super) fn has_switch(instr: &str, sw: char) -> bool {
    instr.split('\\').skip(1).any(|s| {
        let mut chars = s.chars();
        chars.next().is_some_and(|c| c.eq_ignore_ascii_case(&sw)) && chars.next().is_none_or(|c| !c.is_alphanumeric())
    })
}

/// Update fields of the story being edited, as Word's F9 does: dates, REF/PAGEREF, the document
/// information fields (TITLE, SUBJECT, AUTHOR, KEYWORDS, COMMENTS, LASTSAVEDBY, REVNUM, NUMWORDS,
/// NUMCHARS, EDITTIME, FILENAME, DOCPROPERTY, DOCVARIABLE) in the body, or in the header, footer, note or text box the
/// caret is in (the body's fields stay as they are then). Citations and TOC are body-only, so they
/// run only when the caret is in the body; SEQ and LISTNUM numbering runs in the body and, for its
/// own fields, in a text box anchored there (not in headers, footers or notes).
pub fn update_fields(s: &mut Session) -> Result<(), CmdError> {
    update_fields_in(s, false, false)
}

/// Where `PAGEREF` reads bookmark `name` (starting at `pos`): a hidden `_Ref` bookmark from the
/// start of a heading that starts with page breaks reads the page its text is on, as when its
/// cross-reference was inserted.
pub(super) fn bookmark_page_pos(doc: &wordcraft_doc::Document, name: &str, pos: Pos) -> Pos {
    if pos.off == 0 && name.starts_with("_Ref") {
        let off = crate::cmd::citations::leading_breaks(doc, &pos);
        return Pos { off, ..pos };
    }
    pos
}

/// The page (number, format and chapter) of each bookmark in `marks`, the first of a name, for
/// F9's PAGEREF. A bookmark outside the body is on its text box's or note's anchor page
/// ([`body_anchors`]); a header's, footer's or comment's is on page 1.
fn bookmark_pages(s: &mut Session, marks: Vec<(String, Pos)>) -> std::collections::HashMap<String, (u32, NumFormat, String)> {
    let mut pages: std::collections::HashMap<String, (u32, NumFormat, String)> = Default::default();
    // No layout when there's nothing to look up.
    if marks.is_empty() {
        return pages;
    }
    let page_numbers = crate::cmd::PageNumbers::new(s);
    let anchors = body_anchors(&s.doc);
    for (name, pos) in marks {
        if pages.contains_key(&name) {
            continue;
        }
        let pos = match pos.story {
            StoryRef::Body => Some(bookmark_page_pos(&s.doc, &name, pos)),
            StoryRef::Part(id) => anchors.get(&id).cloned(),
        };
        let page_info = pos
            .and_then(|pos| page_numbers.page(&pos))
            .map_or((1, NumFormat::Decimal, String::new()), |(_, n, fmt, chapter)| (n, fmt, chapter.to_string()));
        pages.insert(name, page_info);
    }
    pages
}

/// Where in the body each text box and note is anchored, for F9's PAGEREF (measured in Word for
/// Windows): a text box's bookmarks are on the page of the box's anchor, a footnote's or
/// endnote's on the page of its reference mark, a box or note inside another one taking the
/// outer one's anchor. Headers, footers, comments and stories shown nowhere have none: Word's
/// F9 puts page 1 for their bookmarks, even for a header first shown on a later page.
fn body_anchors(doc: &wordcraft_doc::Document) -> std::collections::HashMap<u32, Pos> {
    let anchored = |o: &InlineObject| -> Vec<u32> {
        let mut ids = o.text_boxes();
        if let InlineObject::NoteRef { id, .. } = o {
            ids.push(*id);
        }
        ids
    };
    let mut todo: std::collections::VecDeque<(u32, Pos)> = Default::default();
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        for (off, o) in p.objects_with_offsets() {
            todo.extend(anchored(o).into_iter().map(|id| (id, Pos { story: StoryRef::Body, path: path.clone(), off })));
        }
    }
    // Breadth first, each story once: one shown twice, or inside itself, keeps its first anchor.
    let mut out = std::collections::HashMap::new();
    while let Some((id, at)) = todo.pop_front() {
        if out.contains_key(&id) {
            continue;
        }
        out.insert(id, at.clone());
        let story = StoryRef::Part(id);
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            for o in &p.objects {
                todo.extend(anchored(o).into_iter().map(|inner| (inner, at.clone())));
            }
        }
    }
    out
}

/// A textual REF's result: the text of bookmark `target` (starting at `start`), or for an empty or
/// missing one the value a SET gave it. `None` keeps the stored result, as for a bookmark ending
/// in a later paragraph: Word shows its paragraphs, which a one-paragraph result can't hold.
fn ref_text(
    doc: &wordcraft_doc::Document,
    target: &str,
    start: Option<&Pos>,
    index: &mut BookmarkTextIndex,
    (set, last_set): (&std::collections::HashMap<String, String>, &std::collections::HashMap<String, String>),
) -> Option<String> {
    if let Some(start) = start
        && index.spans_paragraphs(doc, target, start)
    {
        return None;
    }
    let text = start.and_then(|start| index.text_at(doc, target, start));
    if text.as_ref().is_none_or(String::is_empty) {
        let key = target.to_lowercase();
        set.get(&key).or_else(|| last_set.get(&key)).cloned().or(text)
    } else {
        text
    }
}

/// Bookmark name → where it starts (the first of a name).
fn bookmark_starts(marks: &[(String, Pos)]) -> std::collections::HashMap<String, Pos> {
    let mut at: std::collections::HashMap<String, Pos> = Default::default();
    for (name, pos) in marks {
        at.entry(name.clone()).or_insert_with(|| pos.clone());
    }
    at
}

/// The result of a NOTEREF: with `\\p`, where the bookmark is from the field `here` (ECMA-376
/// §17.16.5.40; body fields only), else the note's mark. `None` for any other field.
fn position_or_note(
    doc: &wordcraft_doc::Document,
    (name, instr, target): (&str, &str, &str),
    here: Option<Pos>,
    bookmark_at: &std::collections::HashMap<String, Pos>,
    note_marks: &mut Option<std::collections::HashMap<u32, String>>,
) -> Option<Option<String>> {
    // A REF's `\p` is worked out with its paragraph number ([`ref_paragraph_result`]).
    if name == "NOTEREF" && has_switch(instr, 'p') {
        let at = bookmark_at.get(target);
        return Some(match (at, here) {
            (Some(at), Some(here)) if here.story == StoryRef::Body => Some(if *at < here { "above" } else { "below" }.to_string()),
            _ => None,
        });
    }
    if name == "NOTEREF" {
        let marks = note_marks.get_or_insert_with(|| wordcraft_layout::note_marks(doc));
        return Some(bookmark_at.get(target).and_then(|at| noteref_mark(doc, at, marks)));
    }
    None
}

/// Word's error text for a REF, PAGEREF or NOTEREF whose bookmark `target` is in no story of the
/// document (`names`), or that names no bookmark, measured in Word: `None` when the bookmark
/// exists, or when a SET field gave the REF's name a value (`set`, `last_set`, keyed by
/// the lowercased name).
fn missing_bookmark_error(
    name: &str,
    target: &str,
    names: &std::collections::HashSet<String>,
    (set, last_set): (&std::collections::HashMap<String, String>, &std::collections::HashMap<String, String>),
) -> Option<&'static str> {
    if target.is_empty() {
        return Some(NO_BOOKMARK_NAME);
    }
    if names.contains(target) {
        return None;
    }
    if name != "REF" {
        return Some(BOOKMARK_NOT_DEFINED);
    }
    let key = target.to_lowercase();
    (!set.contains_key(&key) && !last_set.contains_key(&key)).then_some(REFERENCE_NOT_FOUND)
}

/// Where each bookmark lies, for [`self_reference_error`]: built once per update, however many
/// fields there are.
struct BookmarkRanges {
    /// Each story's paragraphs → their place in the story, in document order.
    order: std::collections::HashMap<StoryRef, std::collections::HashMap<Path, usize>>,
    /// Bookmark name (the first of a name, body first) → its story and the (paragraph, offset) of
    /// its `BookmarkStart` and of its matching `BookmarkEnd` (the end of the start paragraph when
    /// it has none).
    ranges: std::collections::HashMap<String, (StoryRef, (usize, usize), (usize, usize))>,
}

impl BookmarkRanges {
    fn build(doc: &wordcraft_doc::Document) -> BookmarkRanges {
        let mut order: std::collections::HashMap<StoryRef, std::collections::HashMap<Path, usize>> = Default::default();
        let mut ranges: std::collections::HashMap<String, (StoryRef, (usize, usize), (usize, usize))> = Default::default();
        let stories = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|id| StoryRef::Part(*id)));
        for story in stories {
            // Bookmarks started in this story whose end hasn't been seen yet.
            let mut open: std::collections::HashSet<String> = Default::default();
            let paras = order.entry(story).or_default();
            for (i, path) in doc.para_paths(story).into_iter().enumerate() {
                let Some(p) = doc.para(story, &path) else { continue };
                for (off, o) in p.objects_with_offsets() {
                    match o {
                        InlineObject::BookmarkStart { name } if !ranges.contains_key(name) => {
                            ranges.insert(name.clone(), (story, (i, off), (i, p.len())));
                            open.insert(name.clone());
                        }
                        InlineObject::BookmarkEnd { name } if open.remove(name) => {
                            if let Some(r) = ranges.get_mut(name) {
                                r.2 = (i, off);
                            }
                        }
                        _ => {}
                    }
                }
                paras.insert(path, i);
            }
        }
        BookmarkRanges { order, ranges }
    }
}

/// Word's error text for a `REF` at `here` (story, paragraph, offset) that sits inside the
/// bookmark `target` it names: after the bookmark's start and before its end, in the same story.
/// The paragraph number switches (`\n`, `\r`, `\w`) show the number instead, and PAGEREF and
/// NOTEREF are never self-references (measured in Word).
fn self_reference_error(name: &str, instr: &str, target: &str, here: (StoryRef, &Path, usize), ranges: &BookmarkRanges) -> Option<&'static str> {
    if name != "REF" || ['n', 'r', 'w'].iter().any(|&sw| has_switch(instr, sw)) {
        return None;
    }
    let (story, start, end) = ranges.ranges.get(target)?;
    if *story != here.0 {
        return None;
    }
    let at = (*ranges.order.get(&here.0)?.get(here.1)?, here.2);
    (*start < at && at < *end).then_some(BOOKMARK_SELF_REFERENCE)
}

/// Puts Word's self-reference error into every unlocked REF of `paths` that sits inside the
/// bookmark it names, before any other field is updated: a REF to that bookmark elsewhere then
/// shows the bookmark's text with the error in it, wherever it stands. Gives the bookmark ranges
/// when it needed them.
fn mark_self_references(doc: &mut wordcraft_doc::Document, paths: &[(StoryRef, Path)]) -> Result<Option<BookmarkRanges>, CmdError> {
    let mut ranges = None;
    let mut self_refs: Vec<FieldResult> = Vec::new();
    for (story, path) in paths {
        let Some(p) = doc.para(*story, path) else { continue };
        for ((k, o), (off, _)) in p.objects.iter().enumerate().zip(p.objects_with_offsets()) {
            let InlineObject::Field { instr, locked: false, .. } = o else { continue };
            let name = wordcraft_layout::fields::field_name(instr);
            if name != "REF" {
                continue;
            }
            let f = FieldCode::parse(instr);
            let target = f.args.first().map(|s| s.split('\\').next().unwrap_or("").trim_matches('"')).unwrap_or("");
            if target.is_empty() {
                continue;
            }
            let ranges = ranges.get_or_insert_with(|| BookmarkRanges::build(doc));
            if let Some(err) = self_reference_error(&name, instr, target, (*story, path, off), ranges) {
                self_refs.push((*story, path.clone(), k, err.to_string()));
            }
        }
    }
    apply_results(doc, self_refs)?;
    Ok(ranges)
}

/// The mark of the footnote or endnote whose reference starts the bookmark at `at` (NOTEREF's
/// result): its custom mark, or its number as shown.
fn noteref_mark(doc: &wordcraft_doc::Document, at: &Pos, marks: &std::collections::HashMap<u32, String>) -> Option<String> {
    let p = doc.para(at.story, &at.path)?;
    for (off, o) in p.objects_with_offsets() {
        if off < at.off {
            continue;
        }
        match o {
            InlineObject::NoteRef { id, custom, .. } => return if custom.is_empty() { marks.get(id).cloned() } else { Some(custom.clone()) },
            InlineObject::BookmarkStart { .. } | InlineObject::BookmarkEnd { .. } => {}
            _ => return None,
        }
    }
    None
}

/// [`update_fields`], or with `all` the whole document: the body (with SEQ, citations and TOC) and
/// every part story, wherever the caret is (what printing needs). With `toc_pages_only` the table
/// of contents keeps its entries and only its page numbers are updated ([`update_toc_pages`]).
pub fn update_fields_in(s: &mut Session, all: bool, toc_pages_only: bool) -> Result<(), CmdError> {
    update_fields_with(s, all, toc_pages_only, true, None, false)
}

/// [`update_fields_in`] as Update Field runs it: FILLIN and ASK fields take their answers from
/// `prompts`, which records the prompts reached.
pub(super) fn update_fields_answering(s: &mut Session, all: bool, toc_pages_only: bool, prompts: &mut Prompts) -> Result<(), CmdError> {
    update_fields_with(s, all, toc_pages_only, true, Some(prompts), false)
}

/// A `DOCVARIABLE` field's result: the variable its first argument names (quoted, or the first
/// word), with the field's case switch, or Word's error text, stored as is.
fn doc_variable_result(doc: &wordcraft_doc::Document, instr: &str) -> String {
    match doc_property_arg(instr) {
        None => DOC_VARIABLE_NOT_DEFINED.to_string(),
        Some(n) => match doc.doc_var(&n) {
            Some(v) => text_result(instr, v.to_string()),
            None => NO_DOC_VARIABLE.to_string(),
        },
    }
}

/// The refresh after Insert › Field: as [`update_fields`], except that `DOCVARIABLE` fields keep
/// their stored result. Only Update Field recomputes a document variable's result (Word keeps it
/// on open and on export too). DOCPROPERTY fields naming a text count (`Words`, `Characters` ...)
/// that already show a result keep it too: a count includes the field's own shown result, so
/// recounting on every insert would make it drift. A count field with no result yet (the one just
/// inserted) is counted, so it shows its number at once, as in Word; Update Field recounts.
pub fn update_fields_after_insert(s: &mut Session) -> Result<(), CmdError> {
    update_fields_with(s, false, false, false, None, false)
}

/// Update only the fields marked as out of date (`w:dirty`, ECMA-376 §17.16.5.35), in every
/// story, as a conversion does before it saves (#6771): an unlocked field with the mark gets its
/// result, and a table of contents with it is rebuilt; every other field keeps its stored result,
/// as Word shows a field without the mark. FILLIN and ASK keep theirs (nobody is there to ask).
pub fn update_dirty_fields(s: &mut Session) -> Result<(), CmdError> {
    update_fields_with(s, true, false, true, None, true)
}

/// The result of a `=` formula field: a table formula reads the cells around its own cell again;
/// a formula anywhere else reads numbers and bookmarks only. An error shows as `!<error>`.
fn formula_result(s: &Session, story: StoryRef, path: &Path, instr: &str) -> String {
    // Switches out of order (two pictures, or a picture after `\*`) show Word's error, whatever
    // the formula.
    if let Some(error) = wordcraft_layout::fields::switch_order_error(instr) {
        return error.to_string();
    }
    let default_lang = crate::cmd::default_lang(s);
    let result = match path.cell().and_then(|(tp, r, c)| s.doc.table(story, &tp).map(|t| (t, r, c))) {
        Some((t, r, c)) => crate::cmd::table_formula::evaluate_field_with(t, Some(&s.doc), default_lang.as_deref(), r, c, instr),
        None => crate::cmd::table_formula::evaluate_text_field(&s.doc, default_lang.as_deref(), instr),
    };
    result.unwrap_or_else(|e| format!("!{e}"))
}

/// The stories an update reaches: with `all` the body and every part story, otherwise the story
/// the caret is in.
pub(super) fn update_stories(s: &Session, all: bool) -> Vec<StoryRef> {
    if all { std::iter::once(StoryRef::Body).chain(s.doc.parts.keys().map(|k| StoryRef::Part(*k))).collect() } else { vec![s.sel.focus.story] }
}

/// The Update Field result of an IF or COMPARE field, each nested field in its condition showing
/// the text `fresh` gives for it; `None` keeps the stored result.
fn condition_result(
    name: &str,
    instr: &str,
    code: Option<&wordcraft_doc::para::CodeParas>,
    fresh: &mut dyn FnMut(&wordcraft_doc::para::NestedCode) -> Option<String>,
) -> Option<String> {
    if name == "COMPARE" { super::compare::result_with(instr, code, fresh) } else { super::conditional::result_with(instr, code, fresh) }
}

/// Whether an IF or COMPARE field among `paths` has a nested PAGE, NUMPAGES or SECTIONPAGES field,
/// so Update Field needs the pages to work out its condition.
fn condition_reads_pages(doc: &wordcraft_doc::Document, paths: &[(StoryRef, Path)]) -> bool {
    paths.iter().any(|(story, path)| {
        doc.para(*story, path).is_some_and(|p| {
            p.objects.iter().any(|o| {
                matches!(o, InlineObject::Field { instr, code_paras: Some(cp), .. }
                    if matches!(wordcraft_layout::fields::field_name(instr).as_str(), "IF" | "COMPARE")
                        && cp.nested.iter().any(|n| matches!(wordcraft_layout::fields::field_name(&n.instr).as_str(), "PAGE" | "NUMPAGES" | "SECTIONPAGES")))
            })
        })
    })
}

fn update_fields_with(
    s: &mut Session,
    all: bool,
    toc_pages_only: bool,
    explicit: bool,
    mut prompts: Option<&mut Prompts>,
    dirty_only: bool,
) -> Result<(), CmdError> {
    let in_body = all || s.sel.focus.story == StoryRef::Body;
    // Only the fields marked as out of date: SEQ and LISTNUM keep their numbers.
    if !dirty_only {
        number_sequences(s, in_body)?;
    }
    let stories = update_stories(s, all);
    // Only PAGEREF reads page information: keep its pre-update snapshot when one is there, without
    // finding every bookmark's page when no PAGEREF is updated.
    let needs_pages = stories.iter().any(|&story| {
        s.doc.para_paths(story).iter().any(|path| {
            s.doc.para(story, path).is_some_and(|p| {
                p.objects.iter().any(|o| matches!(o, InlineObject::Field { instr, .. } if wordcraft_layout::fields::field_name(instr) == "PAGEREF"))
            })
        })
    });
    // Every bookmark: the body's first, then those of headers, footers, notes, comments and
    // text boxes, which F9's REF and PAGEREF find too (measured in Word for Windows).
    let marks = all_bookmarks(&s.doc);
    // Where each body bookmark starts, for `\p` (above/below) and NOTEREF.
    let bookmark_at = bookmark_starts(&s.doc.bookmarks());
    // Where each bookmark of any story starts, for a textual REF.
    let ref_at = bookmark_starts(&marks);
    // Every bookmark name in any story, for the error of a reference whose bookmark is gone.
    let bookmark_names: std::collections::HashSet<String> = marks.iter().map(|(n, _)| n.clone()).collect();
    let mut note_marks = None;
    let pages = if needs_pages { bookmark_pages(s, marks) } else { Default::default() };
    let range_stories = stories.clone();
    // The document properties as the fields read and set them (`SUBJECT "New subject"`): a field
    // after one that sets a property shows the new value.
    let mut core = s.doc.core.clone();
    // Built once, only when a REF to a paragraph's number or position needs it.
    let mut numbers = None;
    let paths: Vec<(StoryRef, Path)> = stories.into_iter().flat_map(|st| s.doc.para_paths(st).into_iter().map(move |p| (st, p))).collect();
    // SET <name> "<text>" (ECMA-376 §17.16.5.58): the values it gives, which REF <name> shows; a
    // REF before the SET shows the last value set, as Word's bookmark does after an update.
    let last_set = set_values(s, &paths);
    // The pages an IF or COMPARE condition's nested PAGE, NUMPAGES or SECTIONPAGES field reads.
    let page_numbers = condition_reads_pages(&s.doc, &paths).then(|| crate::cmd::PageNumbers::new(s));
    // The body's counts (NUMWORDS, NUMCHARS, DOCPROPERTY Words ...), each taken once when a field
    // first needs it and kept current as each body paragraph's results are written, so a field sees
    // the results written before its paragraph. `Pages` stays as taken.
    let doc_property_pages = doc_property_pages(s, &paths);
    let mut counts = BodyCounts::new(doc_property_pages.flatten());
    // After Insert › Field, DOCPROPERTY's counts are of the body as it is before this pass.
    let mut counts_before = doc_property_pages.filter(|_| !explicit).map(|pages| BodyCounts::of(&s.doc, pages));
    let mut set: std::collections::HashMap<String, String> = Default::default();
    // A REF inside its own bookmark gets its error first, so a REF to that bookmark elsewhere
    // shows the bookmark's text with the error in it, wherever it stands.
    let mut ranges = mark_self_references(&mut s.doc, &paths)?;
    // LINK sources read during this update, each file once.
    let mut sources = super::link::Sources::default();
    // Where bookmark ends lie in the paragraphs textual REFs read, found once for this update;
    // the text itself is read when each field is updated, so it shows earlier results written.
    let mut bookmark_text = BookmarkTextIndex::default();
    for (story, path) in paths {
        let Some(p) = s.doc.para(story, &path) else { continue };
        if !p.objects.iter().any(|o| matches!(o, InlineObject::Field { .. })) {
            continue;
        }
        let mut updates: Vec<(usize, String)> = Vec::new();
        // The IF and COMPARE codes whose nested fields in the condition got fresh results.
        let mut codes: Vec<(usize, (String, wordcraft_doc::para::CodeParas))> = Vec::new();
        let offsets: Vec<usize> = p.objects_with_offsets().map(|(off, _)| off).collect();
        for (k, o) in p.objects.iter().enumerate() {
            let InlineObject::Field { instr, result, locked: false, dirty, .. } = o else { continue };
            if dirty_only && !dirty {
                continue;
            }
            // A table formula reads the cells around its own cell again; a formula anywhere
            // else reads numbers and bookmarks only.
            if instr.trim_start().starts_with('=') {
                updates.push((k, formula_result(s, story, &path, instr)));
                continue;
            }
            let name = wordcraft_layout::fields::field_name(instr);
            let first_update = updates.len();
            // The capitalization switches follow the field's language (Turkish i, Greek capitals).
            let lang = offsets.get(k).and_then(|&off| s.doc.styles.resolve_char(p.props.style.as_deref(), p.props_of_char(off)).lang);
            match name.as_str() {
                // Word works out the fields nested in the condition first: a formula, the page
                // fields, DOCPROPERTY and DOCVARIABLE as each is updated on its own; any other
                // nested field compares its stored text.
                "IF" | "COMPARE" => {
                    if let InlineObject::Field { code_paras, .. } = o {
                        let page = offsets.get(k).and_then(|&off| page_numbers.as_ref()?.field_ctx(&Pos { story, path: path.clone(), off }));
                        let mut fresh = |nested: &wordcraft_doc::para::NestedCode| -> Option<String> {
                            if nested.instr.trim_start().starts_with('=') {
                                return Some(formula_result(s, story, &path, &nested.instr));
                            }
                            let nested_name = wordcraft_layout::fields::field_name(&nested.instr);
                            match nested_name.as_str() {
                                "PAGE" | "NUMPAGES" | "SECTIONPAGES" => {
                                    page.as_ref().map(|ctx| wordcraft_layout::fields::field_text(&nested.instr, "", ctx).0)
                                }
                                "DOCPROPERTY" => {
                                    let counts = counts_before.as_mut().unwrap_or(&mut counts);
                                    document_info_result(&s.doc, &core, counts, &nested_name, &nested.instr, lang.as_deref())
                                }
                                "DOCVARIABLE" => explicit.then(|| doc_variable_result(&s.doc, &nested.instr)),
                                _ => None,
                            }
                        };
                        // Each nested field worked out once: for the result, and for the code,
                        // which keeps the nested results the update gives (output compares them).
                        let mut seen: Vec<(usize, Option<String>)> = Vec::new();
                        let mut once = |nested: &wordcraft_doc::para::NestedCode| -> Option<String> {
                            if let Some((_, v)) = seen.iter().find(|(at, _)| *at == nested.at) {
                                return v.clone();
                            }
                            let v = fresh(nested);
                            seen.push((nested.at, v.clone()));
                            v
                        };
                        updates.extend(condition_result(&name, instr, code_paras.as_deref(), &mut once).map(|text| (k, text)));
                        if let Some(cp) = code_paras.as_deref()
                            && let Some(new_code) = super::conditional::fresh_condition(instr, cp, true, &mut once)
                        {
                            codes.push((k, new_code));
                        }
                    }
                }
                "QUOTE" => updates.extend(quote_literal(instr).map(|text| (k, text_result_in(instr, text, lang.as_deref())))),
                // A font with no symbol table here keeps a stored result its code gives no character for.
                "SYMBOL" => updates.push((k, wordcraft_layout::fields::symbol_field_text(instr, result))),
                "DATE" | "TIME" => {
                    let pic = date_picture(instr).unwrap_or_else(|| default_picture(&name, lang.as_deref()));
                    updates.push((k, date_field_result(instr, &pic, lang.as_deref())));
                }
                // After Insert › Field only a count field with no result yet (the new one) is counted.
                "DOCPROPERTY" if !explicit && shows_text_count(o) => {}
                // CREATEDATE shows when the document was created (ECMA-376 §17.16.5.11). A new
                // document, never saved, has no creation date yet and saving stamps now. A file
                // opened without one, or with one that can't be read, keeps any result it already
                // has; inserted with none, it shows today's date (the date a save would stamp).
                // The refresh after Insert › Field keeps a result the new field was given.
                "CREATEDATE" => {
                    let created = core.created.trim();
                    let text = created_date_result(instr, created, lang.as_deref()).or_else(|| {
                        (result.is_empty() || (explicit && created.is_empty() && s.path.is_none())).then(|| {
                            let now = crate::cmd::now_unix();
                            let now = now - now % 60;
                            document_time_at(instr, now, crate::cmd::local_offset_secs(now), lang.as_deref())
                        })
                    });
                    updates.extend(text.map(|text| (k, text)));
                }
                "NUMWORDS" | "NUMCHARS" | "REVNUM" | "EDITTIME" | "DOCPROPERTY" => {
                    let counts = if name == "DOCPROPERTY" { counts_before.as_mut().unwrap_or(&mut counts) } else { &mut counts };
                    updates.extend(document_info_result(&s.doc, &core, counts, &name, instr, lang.as_deref()).map(|text| (k, text)));
                }
                "PRINTDATE" => updates.extend(document_time_result(instr, &core.last_printed, lang.as_deref()).map(|text| (k, text))),
                // When the document was last saved, in local time; not "now".
                "SAVEDATE" => updates.extend(document_time_result(instr, &core.modified, lang.as_deref()).map(|text| (k, text))),
                "REF" | "PAGEREF" | "NOTEREF" => {
                    let f = FieldCode::parse(instr);
                    let target = f.args.first().map(|s| s.split('\\').next().unwrap_or("").trim_matches('"')).unwrap_or("");
                    // A bookmark that is gone, or no name, gives Word's error text whatever the switches, stored
                    // as is (no `\*` format applied).
                    if let Some(err) = missing_bookmark_error(&name, target, &bookmark_names, (&set, &last_set)) {
                        updates.push((k, err.to_string()));
                        continue;
                    }
                    // A REF inside the bookmark it names: Word's error, stored as is.
                    let ranges = ranges.get_or_insert_with(|| BookmarkRanges::build(&s.doc));
                    if let Some(err) = offsets.get(k).and_then(|off| self_reference_error(&name, instr, target, (story, &path, *off), ranges)) {
                        updates.push((k, err.to_string()));
                        continue;
                    }
                    let here = offsets.get(k).map(|off| Pos { story, path: path.clone(), off: *off });
                    let from = offsets.get(k).filter(|_| story == StoryRef::Body).map(|off| (&path, *off));
                    let r = if let Some(r) = paragraph_result(&s.doc, &mut numbers, (&name, instr, bookmark_at.get(target)), from) {
                        r
                    } else if let Some(r) = position_or_note(&s.doc, (&name, instr, target), here, &bookmark_at, &mut note_marks) {
                        r
                    } else if name == "REF" {
                        ref_text(&s.doc, target, ref_at.get(target), &mut bookmark_text, (&set, &last_set))
                    } else if !has_switch(instr, 'p') {
                        pages.get(target).map(|(num, page_fmt, chapter)| {
                            let fmt = wordcraft_layout::fields::format_switch(instr).unwrap_or(*page_fmt);
                            wordcraft_layout::fields::page_label(instr, fmt, *num, chapter)
                        })
                    } else {
                        None
                    };
                    updates.extend(r.map(|r| (k, if name == "PAGEREF" { r } else { text_result_in(instr, r, lang.as_deref()) })));
                }
                // A value given a name (the layout draws nothing for it; its result stays).
                "SET" => {
                    if let Some((n, v)) = set_args(instr)
                        && set.len() < MAX_SET
                    {
                        set.insert(n, v);
                    }
                }
                // ASK and FILLIN take the user's answer, only on Update Field (ECMA-376 §17.16.5.4,
                // §17.16.5.20): ASK gives it to its name as SET does, FILLIN shows it.
                "ASK" | "FILLIN" => updates.extend(prompts.as_deref_mut().and_then(|pr| pr.answer(&name, instr, &mut set)).map(|t| (k, t))),
                // The summary properties; a quoted text after the name replaces the property.
                "TITLE" | "SUBJECT" | "AUTHOR" | "KEYWORDS" | "COMMENTS" => {
                    if let Some(v) = new_property_value(instr) {
                        set_summary_property(&mut core, &name, v);
                    }
                    updates.push((k, text_result_in(instr, summary_property(&core, &name).to_string(), lang.as_deref())));
                }
                "LASTSAVEDBY" => updates.push((k, text_result_in(instr, core.last_modified_by.clone(), lang.as_deref()))),
                // The user's name and initials (File › Options › General); a quoted text after
                // the name is shown instead.
                "USERNAME" | "USERINITIALS" => {
                    let v = match new_property_value(instr) {
                        Some(v) => v.to_string(),
                        None if name == "USERNAME" => s.author.clone(),
                        None => s.user_initials(),
                    };
                    updates.push((k, text_result_in(instr, v, lang.as_deref())));
                }
                // The user's mailing address (File › Options › Advanced); a quoted text after the
                // name is shown instead, and the option is kept.
                "USERADDRESS" => {
                    let v = new_property_value(instr).unwrap_or_else(|| s.prefs.mailing_address.clone());
                    updates.push((k, address_result(instr, &v)));
                }
                // DOCVARIABLE <name>: the document variable (names ignore case), or Word's error text.
                "DOCVARIABLE" => updates.extend(explicit.then(|| (k, doc_variable_result(&s.doc, instr)))),
                "FILENAME" => {
                    let (fn_name, fn_path) = s.resolved_filenames();
                    let text = if has_switch(instr, 'p') { fn_path } else { fn_name };
                    updates.push((k, text_result_in(instr, text, lang.as_deref())));
                }
                // The text of another local file, read only here, on an explicit update.
                "INCLUDETEXT" => updates.push((k, super::includetext::include_text(s, instr))),
                // The named AutoText entry's text; GLOSSARY is the same field.
                "AUTOTEXT" | "GLOSSARY" => updates.push((k, super::autotext::autotext_result(s, instr))),
                "AUTOTEXTLIST" => updates.push((k, super::autotext::autotext_list_result(instr))),
                // Converter data and printer instructions: nothing shows.
                "PRIVATE" | "PRINT" => updates.push((k, String::new())),
                // A link to a saved Word document: its source as it is now. A link that can't be
                // followed keeps its stored result; an equal result is not touched.
                "LINK" => updates.extend(super::link::new_simple_result(s, &mut sources, o).map(|r| (k, r))),
                // GOTOBUTTON and MACROBUTTON store the text their code shows.
                "GOTOBUTTON" | "MACROBUTTON" => {
                    if let Some(text) = wordcraft_layout::fields::button_display_text(instr) {
                        updates.push((k, text));
                    }
                }
                _ => {}
            }
            // A computed result whose formatting switches are out of order (two pictures, or a
            // picture after `\*`) is Word's error instead; fields that take no format keep theirs.
            if let Some(error) = wordcraft_layout::fields::switch_order_error(instr)
                && !matches!(name.as_str(), "SYMBOL" | "GOTOBUTTON" | "MACROBUTTON" | "PRIVATE" | "PRINT")
            {
                for (_, text) in updates.iter_mut().skip(first_update) {
                    *text = error.to_string();
                }
            }
        }
        if core != s.doc.core {
            s.doc.core.clone_from(&core);
        }
        write_codes(s, (story, &path), codes)?;
        write_results(s, (story, &path), updates, &mut counts)?;
    }
    if dirty_only {
        return if super::toc::toc_dirty(s) { update_toc(s) } else { Ok(()) };
    }
    update_button_ranges(s, &range_stories)?;
    super::link::update_link_ranges(s, &mut sources, &range_stories)?;
    if !in_body {
        return Ok(());
    }
    crate::cmd::citations::update_citations(s)?;
    update_body_toc(s, toc_pages_only)
}

/// The SEQ and LISTNUM numbering an update starts with: the body's when the update reaches the
/// body, or a text box's anchored in it.
fn number_sequences(s: &mut Session, in_body: bool) -> Result<(), CmdError> {
    let caret_story = s.sel.focus.story;
    if in_body {
        update_seq(s)?;
    } else if let StoryRef::Part(id) = caret_story
        && s.doc.parts.get(&id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::TextBox)
    {
        // A text box anchored in the body numbers its SEQ and LISTNUM fields with the body's
        // (a box anchored elsewhere gets no results); headers, footers and notes don't number them.
        update_seq_of(s, Some(caret_story))?;
    }
    Ok(())
}

/// Write the codes of an IF or COMPARE field whose nested fields in the condition were updated:
/// Word stores each nested field's new result in the code, which later output compares.
fn write_codes(
    s: &mut Session,
    (story, path): (StoryRef, &Path),
    codes: Vec<(usize, (String, wordcraft_doc::para::CodeParas))>,
) -> Result<(), CmdError> {
    if codes.is_empty() {
        return Ok(());
    }
    let para = s.doc.para_mut(story, path)?;
    for (k, (new_instr, new_code)) in codes {
        if let Some(InlineObject::Field { instr, code_paras: Some(cp), .. }) = para.objects.get_mut(k) {
            let mut new_code = new_code;
            // Paragraph marks in a code whose length changed no longer fall where they were:
            // the code is saved in one paragraph then, as an edited code is.
            if new_instr.len() != instr.len() {
                new_code.marks.clear();
            }
            *instr = new_instr;
            **cp = new_code;
        }
    }
    para.touch();
    Ok(())
}

/// Write one paragraph's field results, keeping the body's counts current: a body paragraph's
/// share is replaced by its share after the results, so a later paragraph's fields see them.
fn write_results(s: &mut Session, (story, path): (StoryRef, &Path), updates: Vec<(usize, String)>, counts: &mut BodyCounts) -> Result<(), CmdError> {
    if updates.is_empty() {
        return Ok(());
    }
    let before = if story == StoryRef::Body { s.doc.para(story, path).map(|p| counts.paragraph(p)) } else { None };
    let para = s.doc.para_mut(story, path)?;
    for (k, r) in updates {
        if let Some(InlineObject::Field { result, dirty, .. }) = para.objects.get_mut(k) {
            // A computed result is no longer stale: Word's F9 clears `w:dirty` too.
            *result = r;
            *dirty = false;
        }
    }
    para.touch();
    if let Some(before) = before {
        counts.replace_paragraph(before, para);
    }
    Ok(())
}

/// The table of contents at the end of a body update: its page numbers only, or rebuilt.
fn update_body_toc(s: &mut Session, pages_only: bool) -> Result<(), CmdError> {
    if pages_only { update_toc_pages(s) } else { update_toc(s) }
}

/// Whether `doc` has an unlocked field marked `w:dirty` (ECMA-376 §17.16.5.35) in any story: its
/// stored result is stale and should be updated before it is shown. Word asks to update the fields
/// when it opens such a document, as pandoc's `--toc` writes its empty table of contents (#6771).
pub fn has_dirty_fields(doc: &wordcraft_doc::Document) -> bool {
    std::iter::once(StoryRef::Body).chain(doc.parts.keys().copied().map(StoryRef::Part)).any(|story| {
        doc.para_paths(story).iter().filter_map(|path| doc.para(story, path)).any(|p| {
            p.objects.iter().any(|o| {
                matches!(o, InlineObject::Field { dirty: true, locked: false, .. } | InlineObject::FieldStart { dirty: true, locked: false, .. })
            })
        })
    })
}

/// Refresh every unlocked `DATE` and `TIME` field to now, as Word does whenever it shows,
/// prints or exports a document: a letter written from a template carries today's date, not the
/// date the template was last saved (#1672). Unlocked `SAVEDATE` fields show the document's
/// last-saved time (`core.modified`, in local time), as Word shows on open; one whose property
/// names no instant keeps its stored result.
///
/// Only those three. `CREATEDATE` and `PRINTDATE` keep their stored result (PRINTDATE and
/// SAVEDATE show the output time at output, see [`output_fields`]); `REF`, `PAGEREF`, `TOC` and
/// citations are refreshed on an explicit update (`fields.updateAll`) and not on open, again as Word does. A field carrying `w:fldLock` keeps
/// its stored result, which is what the lock is for.
pub fn refresh_date_fields(doc: &mut wordcraft_doc::Document) {
    let stories: Vec<StoryRef> = std::iter::once(StoryRef::Body).chain(doc.parts.keys().copied().map(StoryRef::Part)).collect();
    for story in stories {
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            let mut updates: Vec<(usize, String)> = Vec::new();
            for (k, o) in p.objects.iter().enumerate() {
                let InlineObject::Field { instr, locked: false, .. } = o else { continue };
                let name = wordcraft_layout::fields::field_name(instr);
                if name == "SAVEDATE" {
                    let lang = field_lang(doc, p, k);
                    updates.extend(document_time_result(instr, &doc.core.modified, lang.as_deref()).map(|text| (k, text)));
                    continue;
                }
                if !matches!(name.as_str(), "DATE" | "TIME") {
                    continue;
                }
                // Word's default picture when the code carries no `\@` switch.
                let lang = field_lang(doc, p, k);
                let pic = date_picture(instr).unwrap_or_else(|| default_picture(&name, lang.as_deref()));
                updates.push((k, date_field_result(instr, &pic, lang.as_deref())));
            }
            if updates.is_empty() {
                continue;
            }
            let Ok(para) = doc.para_mut(story, &path) else { continue };
            for (k, r) in updates {
                if let Some(InlineObject::Field { result, .. }) = para.objects.get_mut(k) {
                    *result = r;
                }
            }
            para.touch();
        }
    }
}

/// Resolve a field object's language through the paragraph and document defaults.
fn field_lang(doc: &wordcraft_doc::Document, p: &wordcraft_doc::Paragraph, k: usize) -> Option<String> {
    let off = p.object_offsets().get(k).copied()?;
    doc.styles.resolve_char(p.props.style.as_deref(), p.props_of_char(off)).lang
}

/// Word's default date or time picture when a field instruction carries no `\@` picture switch.
fn default_picture(name: &str, lang: Option<&str>) -> String {
    if name == "TIME" { crate::cmd::insert::default_time_picture(lang).into() } else { crate::cmd::insert::default_date_picture(lang).into() }
}
/// Most names SET fields give values.
pub(super) const MAX_SET: usize = 10_000;

/// A SET field's name (lower case: names are a bookmark's, which ignore case) and value.
fn set_args(instr: &str) -> Option<(String, String)> {
    let f = FieldCode::parse(instr);
    let name = f.args.first().map(|n| n.trim()).filter(|n| !n.is_empty() && n.chars().count() <= 40)?;
    let value: String = f.args.get(1..).map(|v| v.join(" ")).unwrap_or_default().chars().take(MAX_SET).collect();
    Some((name.to_lowercase(), value))
}

/// The value each name has after the last SET giving it one, in the stories at `paths`.
fn set_values(s: &Session, paths: &[(StoryRef, Path)]) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for (story, path) in paths {
        let Some(p) = s.doc.para(*story, path) else { continue };
        for o in &p.objects {
            if let InlineObject::Field { instr, .. } = o
                && wordcraft_layout::fields::field_name(instr) == "SET"
                && let Some((n, v)) = set_args(instr)
                && out.len() < MAX_SET
            {
                out.insert(n, v);
            }
        }
    }
    out
}

/// F9 on GOTOBUTTON and MACROBUTTON range fields (`FieldStart` … `FieldEnd`, as read from .docx):
/// the content between the markers becomes the text their code shows. Unlocked fields only; the
/// text takes the formatting of the field's first character.
fn update_button_ranges(s: &mut Session, stories: &[StoryRef]) -> Result<(), CmdError> {
    let width = wordcraft_doc::para::OBJ.len_utf8();
    for &story in stories {
        // Last first, so replacing one result never moves a field still to do; re-read after each
        // edit, as a replaced result may have held other fields.
        let mut i = s.doc.field_ranges(story).len();
        while i > 0 {
            i -= 1;
            let Some(r) = s.doc.field_ranges(story).into_iter().nth(i) else { continue };
            let name = wordcraft_layout::fields::field_name(&r.instr);
            if r.locked || (name != "GOTOBUTTON" && name != "MACROBUTTON") {
                continue;
            }
            let Some(text) = wordcraft_layout::fields::button_display_text(&r.instr) else { continue };
            let Some(inner) = r.start.off.checked_add(width) else { continue };
            let start = Pos { off: inner, ..r.start.clone() };
            if s.doc.copy_range(&start, &r.end).plain_text() == text {
                continue;
            }
            let props = s.doc.para_at(&r.start).map(|p| p.props_of_char(r.start.off).clone()).unwrap_or_default();
            let at = s.doc.delete_range(&start, &r.end)?;
            s.doc.insert_text(&at, &text, &props)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod listnum_tests {
    use super::*;

    #[test]
    fn a_fresh_nested_ref_with_spaces_or_quotes_stays_one_operand() {
        use wordcraft_doc::para::{CodeParas, NestedCode, code_hash};
        let props = CharProps::default();
        let mut p = Paragraph::default();
        p.insert_object(0, InlineObject::BookmarkStart { name: "x".into() }, &props).unwrap();
        p.insert_text(p.len(), "a \"b\" c", &props).unwrap();
        p.insert_object(p.len(), InlineObject::BookmarkEnd { name: "x".into() }, &props).unwrap();
        let mut doc = wordcraft_doc::Document::new();
        doc.body = vec![wordcraft_doc::para_block(p.clone())];
        let check = |before: &str, after: &str, want: &str| {
            let instr = format!("{before}OLD{after}");
            let code = CodeParas {
                code: code_hash(&instr),
                nested: vec![NestedCode { at: before.len(), instr: "REF x".into() }],
                nested_len: vec![3],
                ..Default::default()
            };
            let (fresh, code) = fresh_if_condition(&doc, &doc, &p, 0, &instr, Some(&code)).unwrap();
            assert_eq!(fresh, want);
            assert_eq!(code.code, code_hash(&fresh));
            assert_eq!(
                fresh.get(code.nested[0].at..code.nested[0].at + code.nested_len[0]),
                Some(want.get(before.len()..before.len() + code.nested_len[0]).unwrap())
            );
        };
        check("IF ", " = 1 yes no", "IF \"a b c\" = 1 yes no");
        check("IF \"", "\" = 1 yes no", "IF \"a b c\" = 1 yes no");
    }

    #[test]
    fn output_refreshes_numbering_fields_without_changing_stored_results() {
        for (instr, expected) in [
            ("LISTNUM", ["1)", "2)", "3)"]),
            ("AUTONUM", ["1.", "2.", "3."]),
            ("AUTONUMLGL", ["1.", "2.", "3."]),
            ("AUTONUMOUT", ["I.", "II.", "III."]),
        ] {
            let mut doc = wordcraft_doc::Document::from_text("Numbers");
            let path = Path::top(0);
            let para = doc.para_mut(StoryRef::Body, &path).unwrap();
            for locked in [false, true, false] {
                para.insert_object(
                    para.len(),
                    InlineObject::Field {
                        instr: instr.into(),
                        result: "stale".into(),
                        locked,
                        dirty: true,
                        code: false,
                        form: String::new(),
                        code_paras: None,
                    },
                    &CharProps::default(),
                )
                .unwrap();
            }
            let fresh = output_fields(&doc).unwrap();
            let results = |doc: &wordcraft_doc::Document| {
                doc.para(StoryRef::Body, &path)
                    .unwrap()
                    .objects
                    .iter()
                    .filter_map(|o| match o {
                        InlineObject::Field { result, dirty, .. } => Some((result.clone(), *dirty)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(results(&fresh), expected.map(|s| (s.to_owned(), false)), "{instr}");
            assert_eq!(results(&doc), vec![("stale".into(), true); 3]);
            assert!(output_fields(&fresh).is_none());
        }
    }

    #[test]
    fn listnum_default_formats_and_bounded_switches() {
        for (name, want) in [
            ("NumberDefault", ["1)", "a)", "i)", "(1)", "(a)", "(i)", "1.", "a.", "i."]),
            ("OutlineDefault", ["I.", "A.", "1.", "a)", "(1)", "(a)", "(i)", "(a)", "(i)"]),
        ] {
            for (index, expected) in want.iter().enumerate() {
                let mut count = ListNumCount::default();
                let code = FieldCode::parse(&format!("LISTNUM {name} \\l {}", index + 1));
                assert_eq!(&count.result(&code, None), expected);
            }
        }
        let mut count = ListNumCount { last_heading: 9, ..Default::default() };
        assert_eq!(count.result(&FieldCode::parse(r"LISTNUM \l 99999999999999999999"), None), "i.");
        assert_eq!(count.result(&FieldCode::parse(r"LISTNUM \l 9 \s 4294967295"), None), NumFormat::LowerRoman.format(u32::MAX) + ".");
        assert_eq!(count.result(&FieldCode::parse("LISTNUM"), None), NumFormat::LowerRoman.format(u32::MAX) + ".");
    }

    /// PR #5881 review: switch values out of range or not numbers fall back, each on a fresh
    /// counter set: `\l 0` takes level 1 and a level above 9 or below 0 takes level 9 (as in Word),
    /// a `\l` that isn't a number takes level 1 (no heading before it), `\s 0` starts at 0, and a
    /// `\s` that isn't a number is ignored.
    #[test]
    fn listnum_switch_fallbacks() {
        for (instr, want) in [
            (r"LISTNUM \l 10", "i."),
            (r"LISTNUM \l 0", "1)"),
            (r"LISTNUM \l -1", "i."),
            (r"LISTNUM \l x", "1)"),
            (r"LISTNUM \s 0", "0)"),
            (r"LISTNUM \s -3", "1)"),
        ] {
            let mut count = ListNumCount::default();
            assert_eq!(count.result(&FieldCode::parse(instr), None), want, "{instr}");
        }
    }
}

#[cfg(test)]
mod header_footer_output_tests {
    use super::*;
    use std::sync::Arc;
    use wordcraft_doc::{Document, PartKind};

    fn field(instr: &str, result: &str) -> InlineObject {
        InlineObject::Field {
            instr: instr.into(),
            result: result.into(),
            locked: false,
            dirty: false,
            code: false,
            form: String::new(),
            code_paras: None,
        }
    }

    fn para_with(fields: &[(&str, &str)]) -> Paragraph {
        let mut p = Paragraph::new();
        for (instr, result) in fields {
            let off = p.len();
            p.insert_object(off, field(instr, result), &CharProps::default()).unwrap();
        }
        p
    }

    fn doc() -> Document {
        let mut doc = Document::from_text("Body");
        doc.core.title = "Ada Notes".into();
        doc.core.creator = "Grace".into();
        doc.core.last_modified_by = "Linus".into();
        doc
    }

    /// The results output shows for `fields`, each stored as `stale`, in one header paragraph.
    fn shown(doc: &mut Document, fields: &[&str]) -> Vec<String> {
        let pairs: Vec<(&str, &str)> = fields.iter().map(|f| (*f, "stale")).collect();
        let id = doc.add_part(PartKind::Header, vec![Arc::new(Block::Para(para_with(&pairs)))]);
        let story = StoryRef::Part(id);
        let out = output_fields(doc).unwrap_or_else(|| doc.clone());
        out.para_paths(story)
            .iter()
            .flat_map(|path| out.para(story, path).unwrap().objects.clone())
            .filter_map(|o| match o {
                InlineObject::Field { result, .. } => Some(result),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn lastsavedby_and_summary_properties_with_case_switches() {
        let mut d = doc();
        assert_eq!(
            shown(&mut d, &["LASTSAVEDBY", r"TITLE \* Upper", r"AUTHOR \* Lower", r"title \* FirstCap", "SUBJECT"]),
            ["Linus", "ADA NOTES", "grace", "Ada Notes", ""]
        );
    }

    /// A summary property field that gives a new value keeps its result, and the property stays.
    #[test]
    fn property_with_a_new_value_keeps_its_result() {
        let mut d = doc();
        assert_eq!(shown(&mut d, &[r#"TITLE "Other""#, "TITLE"]), ["stale", "Ada Notes"]);
        assert_eq!(d.core.title, "Ada Notes");
    }

    #[test]
    fn quote_forms() {
        let mut d = doc();
        assert_eq!(
            shown(
                &mut d,
                &[
                    r#"QUOTE "fresh text""#,
                    r#"quote "Mixed" \* Upper"#,
                    r#"QUOTE """#,
                    "QUOTE fresh",
                    r#"QUOTE "a" "b""#,
                    r#"QUOTE "2024" \# "0""#,
                    r#"QUOTE "1/2/2024" \@ "yyyy""#,
                    "QUOTE",
                ]
            ),
            // A date picture formats the quoted date; `\#` is still not evaluated.
            ["fresh text", "MIXED", "", "stale", "stale", "stale", "2024", "stale"]
        );
    }

    #[test]
    fn other_fields_keep_their_results() {
        let mut d = doc();
        assert!(output_fields(&d).is_none());
        let id = d.add_part(PartKind::Footer, vec![Arc::new(Block::Para(para_with(&[("FILENAME", "old.docx"), ("FILESIZE", "9")])))]);
        assert!(output_fields(&d).is_none(), "FILENAME and FILESIZE keep their results in part {id}");
    }

    /// A header CREATEDATE shows what Update Field in that header stores: the created date in
    /// local time, in its picture or the default one; the body's keeps its result.
    #[test]
    fn header_createdate_matches_update_field() {
        let mut d = doc();
        d.core.created = "2024-03-05T14:07:00Z".into();
        let fields = [("CREATEDATE", "stale"), (r#"CREATEDATE \@ "yyyy-MM-dd""#, "stale")];
        let id = d.add_part(PartKind::Header, vec![Arc::new(Block::Para(para_with(&fields)))]);
        let story = StoryRef::Part(id);
        let results = |doc: &Document| -> Vec<String> {
            doc.para_paths(story)
                .iter()
                .flat_map(|p| doc.para(story, p).unwrap().objects.clone())
                .filter_map(|o| match o {
                    InlineObject::Field { result, .. } => Some(result),
                    _ => None,
                })
                .collect()
        };
        let mut s = Session::new(d.clone());
        let path = s.doc.para_paths(story).remove(0);
        s.sel = Selection::caret(Pos::new(story, path, 0));
        s.run("references.updateFields", &serde_json::json!({})).unwrap();
        let want = results(&s.doc);
        assert!(want.iter().all(|r| r != "stale"), "{want:?}");
        assert!(want[1].starts_with("2024-03-0"), "{want:?}");
        let out = output_fields(&d).expect("the header dates change");
        assert_eq!(results(&out), want);
    }

    /// DOCPROPERTY in a footer: Update Field's lookup and error text; `Pages` keeps its result
    /// (output has no layout to count them).
    #[test]
    fn footer_doc_property_forms() {
        let mut d = doc();
        assert_eq!(
            shown(&mut d, &[r#"DOCPROPERTY "Title" \* Upper"#, "DOCPROPERTY NoSuchName", "DOCPROPERTY Pages", r#"NUMWORDS \* roman"#]),
            ["ADA NOTES", super::super::properties::UNKNOWN_DOC_PROPERTY, "stale", "i"]
        );
    }

    #[test]
    fn field_in_a_header_table_cell() {
        let mut d = doc();
        let mut t = wordcraft_doc::Table::new(1, 2, 200.0);
        t.rows[0].cells[1].blocks = vec![Arc::new(Block::Para(para_with(&[("TITLE", "stale")])))];
        let id = d.add_part(PartKind::Footer, vec![Arc::new(Block::Table(t))]);
        let story = StoryRef::Part(id);
        let out = output_fields(&d).expect("the cell's field changes");
        let results: Vec<String> = out
            .para_paths(story)
            .iter()
            .flat_map(|p| out.para(story, p).unwrap().objects.clone())
            .filter_map(|o| match o {
                InlineObject::Field { result, .. } => Some(result),
                _ => None,
            })
            .collect();
        assert_eq!(results, ["Ada Notes"]);
    }

    #[test]
    fn quote_literal_parses_only_the_plain_form() {
        assert_eq!(quote_literal(r#"QUOTE "x \"y\"""#).as_deref(), Some(r#"x "y""#));
        assert_eq!(quote_literal(r#"QUOTE "x" \* MERGEFORMAT"#).as_deref(), Some("x"));
        assert_eq!(quote_literal(r#"QUOTE \* Upper "x""#), None);
        assert_eq!(quote_literal(r#"TITLE "x""#), None);
    }
}
