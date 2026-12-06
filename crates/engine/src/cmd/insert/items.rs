use super::PartKind;
use super::date_defaults::region_date_picture;
use super::header_footer::{hf_part, shown_or_create_hf_part};
use super::time_defaults::{region_am_pm, region_time_picture};
use super::{
    Align, Block, CharProps, CmdError, CmdResult, InlineObject, Paragraph, Rgb, Selection, Session, StoryRef, TabAlign, TabStop, TextColor, Value,
    delete_selection, json, p, para_block, sel_result, type_text, type_text_with_lang,
};
use std::collections::BTreeSet;
use wordcraft_doc::para::{Anchor, Float, FloatAlign, ShapeKind, Wrap};
use wordcraft_doc::{ContentControl, ControlKind, Path, Pos};

fn story_has_page_field(doc: &wordcraft_doc::Document, story: StoryRef, except: Option<usize>) -> bool {
    let Some(blocks) = doc.story(story) else { return false };
    let mut seen = BTreeSet::from([story]);
    // The Page Margins box is the menu's own and sits beside a Top of Page number, as in Word.
    let mut pending: Vec<&Block> = blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| Some(*i) != except && !matches!(&***b, Block::Para(para) if is_menu_margin_number(doc, para)))
        .map(|(_, b)| &**b)
        .collect();
    while let Some(block) = pending.pop() {
        let para = match block {
            Block::SubDocument(_) => continue,
            Block::Para(para) => para,
            Block::Table(table) => {
                pending.extend(table.rows.iter().flat_map(|r| &r.cells).flat_map(|c| &c.blocks).map(|b| &**b));
                continue;
            }
        };
        for object in &para.objects {
            if matches!(object, InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. } if instr.split_whitespace().next().is_some_and(|name| name.eq_ignore_ascii_case("PAGE")))
            {
                return true;
            }
            for id in object.text_boxes() {
                if let Some(part) = doc.parts.get(&id).filter(|part| part.kind == PartKind::TextBox)
                    && seen.insert(StoryRef::Part(id))
                {
                    pending.extend(part.blocks.iter().map(|b| &**b));
                }
            }
        }
    }
    false
}

fn page_number_paragraph(style: &str, align: Align, x_of_y: bool) -> Result<Paragraph, CmdError> {
    let field = InlineObject::Field {
        instr: "PAGE".into(),
        result: "1".into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    let mut para = Paragraph::new().styled(style);
    para.props.align = Some(align);
    para.props.tabs = Some(vec![TabStop { pos: 0.0, align: TabAlign::Clear, leader: Default::default() }]);
    if x_of_y {
        para.insert_text(0, "Page  of ", &CharProps::default())?;
        para.insert_object(5, field, &CharProps { bold: Some(true), ..Default::default() })?;
        let end = para.len();
        para.insert_object(
            end,
            InlineObject::Field {
                instr: "NUMPAGES".into(),
                result: "1".into(),
                locked: false,
                dirty: false,
                code: false,
                form: String::new(),
                code_paras: None,
            },
            &CharProps { bold: Some(true), ..Default::default() },
        )?;
    } else {
        para.insert_object(0, field, &CharProps::default())?;
    }
    Ok(para)
}

// Only cached display text is transferable; instructions, flags and formatting remain part of ownership.
fn copy_page_number_results(to: &mut Paragraph, from: &Paragraph) {
    for object in &mut to.objects {
        let InlineObject::Field { instr, result, .. } = object else { continue };
        if let Some(cached) = from.objects.iter().find_map(|object| match object {
            InlineObject::Field { instr: source, result, .. } if source.as_str() == instr.as_str() => Some(result),
            _ => None,
        }) {
            result.clone_from(cached);
        }
    }
}

/// Whether `existing` is a paragraph the Page Number menu made in a `style` (Header or Footer)
/// story: Left, Center or Right, plain or "Page X of Y", whatever its paragraph mark and cached
/// field results. Any other text, object, switch or formatting makes it the user's own.
fn is_menu_page_number(existing: &Paragraph, style: &str) -> bool {
    let Some(align @ (Align::Left | Align::Center | Align::Right)) = existing.props.align else { return false };
    [false, true].into_iter().any(|x_of_y| {
        page_number_paragraph(style, align, x_of_y).is_ok_and(|mut p| {
            if p.objects.len() != existing.objects.len() {
                return false;
            }
            p.mark = existing.mark.clone();
            copy_page_number_results(&mut p, existing);
            *existing == p
        })
    })
}

/// Width and height of the Page Margins box, points.
const MARGIN_BOX: (f32, f32) = (36.0, 28.0);

/// The floating text box Page Margins puts in the header: no fill or outline, in front of text,
/// centred in the left or right margin area and on the page (ECMA-376 §20.4.2.10, §20.4.2.11).
fn margin_box_shape(side: Anchor, story: u32) -> InlineObject {
    let float = Float {
        wrap: Wrap::InFrontOfText,
        h_rel: side,
        h_align: Some(FloatAlign::Center),
        v_rel: Anchor::Page,
        v_align: Some(FloatAlign::Center),
        ..Float::default()
    };
    InlineObject::Shape {
        kind: ShapeKind::TextBox,
        w: MARGIN_BOX.0,
        h: MARGIN_BOX.1,
        fill: None,
        stroke: None,
        stroke_width: 0.75,
        float,
        story: Some(story),
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    }
}

/// The Page Margins box's own story: one centred paragraph holding a PAGE field.
fn margin_box_paragraph() -> Result<Paragraph, CmdError> {
    let mut para = Paragraph::new();
    para.props.align = Some(Align::Center);
    para.insert_object(0, page_field(), &CharProps::default())?;
    Ok(para)
}

fn page_field() -> InlineObject {
    InlineObject::Field { instr: "PAGE".into(), result: "1".into(), locked: false, dirty: false, code: false, form: String::new(), code_paras: None }
}

/// The header paragraph holding a Page Margins box.
fn margin_number_paragraph(side: Anchor, story: u32) -> Result<Paragraph, CmdError> {
    let mut para = Paragraph::new().styled("Header");
    para.insert_object(0, margin_box_shape(side, story), &CharProps::default())?;
    Ok(para)
}

/// The text box id of `existing` when it is a header paragraph Page Margins made: exactly the
/// menu's box (left or right) holding exactly the menu's PAGE paragraph, whatever the field's
/// cached result and the paragraph marks. A user's own text box never matches.
fn menu_margin_box(doc: &wordcraft_doc::Document, existing: &Paragraph) -> Option<u32> {
    let [InlineObject::Shape { story: Some(id), float, .. }] = existing.objects.as_slice() else { return None };
    let side = float.h_rel;
    if !matches!(side, Anchor::LeftMargin | Anchor::RightMargin) {
        return None;
    }
    let mut para = margin_number_paragraph(side, *id).ok()?;
    para.mark = existing.mark.clone();
    if *existing != para {
        return None;
    }
    let part = doc.parts.get(id).filter(|part| part.kind == PartKind::TextBox)?;
    let [block] = part.blocks.as_slice() else { return None };
    let Block::Para(inner) = &**block else { return None };
    let mut expected = margin_box_paragraph().ok()?;
    expected.mark = inner.mark.clone();
    copy_page_number_results(&mut expected, inner);
    (*inner == expected).then_some(*id)
}

fn is_menu_margin_number(doc: &wordcraft_doc::Document, existing: &Paragraph) -> bool {
    menu_margin_box(doc, existing).is_some()
}

/// Insert › Page Number › Page Margins: the page number in a text box in the left or right margin,
/// anchored in the section's header so every page shows it. A box the menu put there before (either
/// side) is replaced; the header's other paragraphs stay.
fn margin_page_number(s: &mut Session, side: Anchor) -> CmdResult {
    let id = hf_part(s, true);
    let story = StoryRef::Part(id);
    let blocks = s.doc.story(story).ok_or_else(|| CmdError::Failed("header is missing".into()))?;
    let old: Vec<(usize, u32, Paragraph)> = blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| match &**b {
            Block::Para(para) => menu_margin_box(&s.doc, para).map(|box_id| (i, box_id, para.clone())),
            Block::Table(_) | Block::SubDocument(_) => None,
        })
        .collect();
    // Keep the old box's cached number so the change does not flash "1".
    let mut inner = margin_box_paragraph()?;
    if let Some(cached) = old.first().and_then(|(_, box_id, _)| s.doc.parts.get(box_id)).and_then(|part| part.blocks.first())
        && let Block::Para(cached) = &**cached
    {
        copy_page_number_results(&mut inner, cached);
    }
    let box_id = s.doc.try_add_part(PartKind::TextBox, vec![para_block(inner)])?;
    let mut para = margin_number_paragraph(side, box_id)?;
    let blocks = s.doc.story_mut(story)?;
    if let Some((at, _, existing)) = old.first() {
        para.mark = existing.mark.clone();
        let mut gone = old.iter().map(|(i, ..)| *i).peekable();
        let mut index = 0usize;
        blocks.retain(|_| {
            let keep = gone.peek() != Some(&index) || index == *at;
            if gone.peek() == Some(&index) {
                gone.next();
            }
            index += 1;
            keep
        });
        let block = blocks.get_mut(*at).ok_or_else(|| CmdError::Failed("page-number paragraph is missing".into()))?;
        *block = para_block(para);
    } else {
        // An untouched Header placeholder makes way, as Top of Page does.
        if let [block] = blocks.as_slice()
            && let Block::Para(existing) = &**block
        {
            let mut placeholder = Paragraph::new().styled("Header");
            placeholder.mark = existing.mark.clone();
            if *existing == placeholder {
                para.mark = existing.mark.clone();
                blocks.clear();
            }
        }
        blocks.push(para_block(para));
    }
    for (_, old_id, _) in &old {
        s.doc.parts.remove(old_id);
    }
    Ok(json!({"story": id}))
}

/// Insert › Page Number › Remove Page Numbers: take away the paragraphs the Page Number menu put
/// into the caret section's headers and footers (each slot the section shows). A PAGE field among
/// the user's own text stays, as in Word. Returns `{"removed": N}`.
pub(super) fn remove_page_numbers(s: &mut Session, _v: &Value) -> CmdResult {
    let section = crate::cmd::page::hf_section_of_focus(s);
    let mut parts: Vec<(u32, &'static str)> = Vec::new();
    {
        let sections = s.doc.sections();
        // A slot a section leaves unset shows the nearest earlier section's (linked to previous).
        let shown = |pick: fn(&wordcraft_doc::SectionProps) -> Option<u32>| {
            sections.iter().take(section.saturating_add(1)).rev().find_map(|(_, sp)| pick(sp))
        };
        let slots: [(fn(&wordcraft_doc::SectionProps) -> Option<u32>, &'static str); 6] = [
            (|sp| sp.headers.default, "Header"),
            (|sp| sp.headers.first, "Header"),
            (|sp| sp.headers.even, "Header"),
            (|sp| sp.footers.default, "Footer"),
            (|sp| sp.footers.first, "Footer"),
            (|sp| sp.footers.even, "Footer"),
        ];
        for (pick, style) in slots {
            if let Some(id) = shown(pick)
                && s.doc.parts.contains_key(&id)
                && !parts.iter().any(|(p, _)| *p == id)
            {
                parts.push((id, style));
            }
        }
    }
    let mut removed = 0usize;
    for (id, style) in parts {
        let story = StoryRef::Part(id);
        let Some(blocks) = s.doc.story(story) else { continue };
        let mut boxes = Vec::new();
        let matches: Vec<bool> = blocks
            .iter()
            .map(|b| {
                let Block::Para(para) = &**b else { return false };
                if style == "Header"
                    && let Some(box_id) = menu_margin_box(&s.doc, para)
                {
                    boxes.push(box_id);
                    return true;
                }
                is_menu_page_number(para, style)
            })
            .collect();
        let count = matches.iter().filter(|m| **m).count();
        if count == 0 {
            continue;
        }
        removed += count;
        for box_id in boxes {
            s.doc.parts.remove(&box_id);
        }
        let blocks = s.doc.story_mut(story)?;
        let mut last_mark = None;
        let mut flags = matches.into_iter();
        blocks.retain(|b| {
            let gone = flags.next().unwrap_or(false);
            if gone && let Block::Para(para) = &**b {
                last_mark = Some(para.mark.clone());
            }
            !gone
        });
        if blocks.is_empty() {
            let mut para = Paragraph::new().styled(style);
            if let Some(mark) = last_mark {
                para.mark = mark;
            }
            blocks.push(para_block(para));
        }
    }
    Ok(json!({"removed": removed}))
}

pub(super) fn page_number(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(name) = p::str(v, "entry") {
        return page_number_entry(s, p::str(v, "position").unwrap_or("current"), name);
    }
    let position = p::str(v, "position").unwrap_or("bottom");
    let align = match p::str(v, "align").unwrap_or("center") {
        "left" => Align::Left,
        "right" => Align::Right,
        _ => Align::Center,
    };
    let x_of_y = p::str(v, "format").is_some_and(|f| f.contains("of"));
    let field = page_field();
    if position == "margins" {
        let side = if p::str(v, "align") == Some("left") { Anchor::LeftMargin } else { Anchor::RightMargin };
        return margin_page_number(s, side);
    }
    if position == "current" {
        let props = s.typing_props();
        let at = delete_selection(s)?;
        let end = s.doc.insert_object(&at, field, &props)?;
        s.sel = Selection::caret(end);
        return sel_result(s);
    }
    let header = position == "top";
    let id = shown_or_create_hf_part(s, header);
    let story = StoryRef::Part(id);
    let style = if header { "Header" } else { "Footer" };
    let mut para = page_number_paragraph(style, align, x_of_y)?;
    // Replace only a top-level paragraph matching our generated structure. User text,
    // field switches/metadata and paragraph/run formatting must not be mistaken for a gallery number.
    // Cached field results and paragraph-mark formatting survive gallery changes and identical requests.
    if story_has_page_field(&s.doc, story, None) {
        let generated = s.doc.story(story).and_then(|blocks| {
            blocks.iter().enumerate().find_map(|(i, block)| {
                let Block::Para(existing) = &**block else { return None };
                is_menu_page_number(existing, style).then_some((i, existing))
            })
        });
        // More than one PAGE makes ownership ambiguous, including in tables or anchored text
        // boxes. The traversal visits each story once so cycles cannot hang insertion.
        if let Some((i, existing)) = generated
            && !story_has_page_field(&s.doc, story, Some(i))
        {
            para.mark = existing.mark.clone();
            copy_page_number_results(&mut para, existing);
            let replacement = para_block(para);
            if s.doc.story(story).and_then(|blocks| blocks.get(i)) != Some(&replacement) {
                let block = s.doc.story_mut(story)?.get_mut(i).ok_or_else(|| CmdError::Failed("page-number paragraph is missing".into()))?;
                *block = replacement;
            }
        }
        return Ok(json!({"story": id}));
    }
    let blocks = s.doc.story_mut(story)?;
    // A DOCX round trip can add paragraph-mark formatting to the otherwise untouched
    // Header/Footer placeholder. Reuse it without losing that formatting or adding a blank line.
    if let [block] = blocks.as_slice()
        && let Block::Para(existing) = &**block
    {
        let mut placeholder = Paragraph::new().styled(style);
        placeholder.mark = existing.mark.clone();
        if *existing == placeholder {
            para.mark = existing.mark.clone();
            blocks.clear();
        }
    }
    blocks.push(para_block(para));
    Ok(json!({"story": id}))
}

/// Insert › Page Number › … with one of the document's own page-number building blocks: a Top of
/// Page or Page Margins entry replaces the section's header, a Bottom of Page entry its footer
/// (as `insert.header`/`insert.footer` `{"entry"}`), a Current Position entry goes in at the caret
/// (as Quick Parts inserts it). The gallery follows the position (ST_DocPartGallery).
fn page_number_entry(s: &mut Session, position: &str, name: &str) -> CmdResult {
    let (gallery, header) = match position {
        "top" => ("pgNumT", Some(true)),
        "bottom" => ("pgNumB", Some(false)),
        "margins" => ("pgNumMargins", Some(true)),
        "current" => ("pgNum", None),
        _ => return Err(CmdError::Params(format!("unknown position `{position}`"))),
    };
    let e =
        crate::cmd::tools::gallery_entry(&s.doc, name, gallery).ok_or_else(|| CmdError::Params(format!("no {gallery} gallery entry `{name}`")))?;
    let (frag, behavior) = crate::cmd::tools::entry_fragment(&s.doc, e);
    match header {
        Some(header) => {
            let id = super::header_footer::entry_into_hf(s, frag, header)?;
            Ok(json!({"story": id}))
        }
        None => {
            crate::cmd::tools::insert_with_behavior(s, &frag, &behavior)?;
            sel_result(s)
        }
    }
}

/// Insert date and time at the caret or selection, formatted with a Word picture or default format.
pub(super) fn date_time(s: &mut Session, v: &Value) -> CmdResult {
    let language = p::str(v, "language");
    if language.is_some_and(|l| !matches!(l, "en-US" | "pt-BR" | "pt-PT")) {
        return Err(CmdError::Params("language must be en-US, pt-BR or pt-PT".into()));
    }
    let mut props = s.typing_props();
    if let Some(lang) = language {
        props.lang = Some(lang.to_string());
    }
    // Resolve the same run language used by refresh_date_fields on subsequent updates.
    // Resolving language from the selection start ordered().0 is intentional for the fixed-text path
    // so the typed text takes the character/paragraph styling where the insertion begins.
    let effective_language = s.doc.para_at(&s.sel.ordered().0).and_then(|p| s.doc.styles.resolve_char(p.props.style.as_deref(), &props).lang);
    // A missing picture follows the selected or inherited language, just like a DATE field
    // without a \\@ switch; an explicitly supplied picture is never overridden.
    let fmt = p::str(v, "format").unwrap_or_else(|| default_date_picture(effective_language.as_deref()));
    if fmt.is_empty() || fmt.len() > 120 || fmt.contains('"') || fmt.contains('\\') {
        return Err(CmdError::Params("invalid date picture".into()));
    }
    let text = format_date_in(fmt, effective_language.as_deref());
    if p::bool(v, "update").unwrap_or(false) {
        let at = delete_selection(s)?;
        let end = s.doc.insert_object(
            &at,
            InlineObject::Field {
                instr: format!("DATE \\@ \"{fmt}\""),
                result: text,
                locked: false,
                dirty: false,
                code: false,
                form: String::new(),
                code_paras: None,
            },
            &props,
        )?;
        s.sel = Selection::caret(end);
    } else {
        type_text_with_lang(s, &text, language)?;
    }
    sel_result(s)
}

/// Format today's date with a Word picture (`M/d/yyyy`, `MMMM d, yyyy`, `yyyy-MM-dd`, `dddd`…),
/// in English.
pub fn format_date(fmt: &str) -> String {
    format_date_in(fmt, None)
}

/// Format today's date with a Word picture, month and weekday names in the language `lang` (a
/// tag such as `pt-BR`; English when `None` or a language without names here).
pub fn format_date_in(fmt: &str, lang: Option<&str>) -> String {
    let now = crate::cmd::now_unix();
    format_date_at_in(fmt, lang, now, crate::cmd::local_offset_secs(now))
}

/// Format the instant `unix` (seconds since the epoch, UTC) with a Word picture, in the zone
/// `offset_secs` east of UTC.
pub fn format_date_at(fmt: &str, unix: u64, offset_secs: i64) -> String {
    format_date_at_in(fmt, None, unix, offset_secs)
}

/// Format the instant `unix` (seconds since the epoch, UTC) with a Word picture, in the zone
/// `offset_secs` east of UTC, with language `lang`.
pub fn format_date_at_in(fmt: &str, lang: Option<&str>, unix: u64, offset_secs: i64) -> String {
    let (y, m, d, hms, days) = crate::cmd::local_civil(unix, offset_secs);
    format_date_parts_in(fmt, lang, y, m as usize, d, hms, days)
}

/// Month and weekday names of a language, as Word writes them in date fields. Weekdays start on
/// Thursday (1970-01-01).
struct DateNames {
    /// Full month names (January through December).
    months: [&'static str; 12],
    /// `MMM` month names; `None` takes the first three letters of the full name.
    short_months: Option<[&'static str; 12]>,
    /// Month names Word writes for `MMMM` when the picture also holds a day number (`d MMMM`):
    /// the genitive in Polish and Russian. `None` keeps `months`.
    genitive_months: Option<[&'static str; 12]>,
    /// Weekday names starting on Thursday (1970-01-01).
    days: [&'static str; 7],
    /// `ddd` weekday names; `None` takes the first three letters of the full name.
    short_days: Option<[&'static str; 7]>,
    /// The picture of a `DATE` field without `\@`.
    default: &'static str,
}

const ENGLISH: DateNames = DateNames {
    months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    short_months: None,
    genitive_months: None,
    days: ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"],
    short_days: None,
    default: "M/d/yyyy",
};

/// Portuguese (observed in Word for Mac with a pt-BR document): lower-case names, `MMM` = `out`,
/// `ddd` = `qui`, and `dd/MM/yyyy` for a field without a picture. Portugal (`pt-PT`) uses the same
/// names, written in lower case there too since the 1990 spelling agreement, and the same picture.
const PORTUGUESE: DateNames = DateNames {
    months: ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
    short_months: None,
    genitive_months: None,
    days: ["quinta-feira", "sexta-feira", "sábado", "domingo", "segunda-feira", "terça-feira", "quarta-feira"],
    short_days: None,
    default: "dd/MM/yyyy",
};

/// French (`fr`), measured in Word (16.0.20625) on 2026-11-25.
const FRENCH: DateNames = DateNames {
    months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    short_months: Some(["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."]),
    genitive_months: None,
    days: ["jeudi", "vendredi", "samedi", "dimanche", "lundi", "mardi", "mercredi"],
    short_days: Some(["jeu.", "ven.", "sam.", "dim.", "lun.", "mar.", "mer."]),
    default: "dd/MM/yyyy",
};

/// Spanish (`es`), measured in Word (16.0.20625) on 2026-11-25.
const SPANISH: DateNames = DateNames {
    months: ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
    short_months: Some(["ene.", "feb.", "mar.", "abr.", "may.", "jun.", "jul.", "ago.", "sep.", "oct.", "nov.", "dic."]),
    genitive_months: None,
    days: ["jueves", "viernes", "sábado", "domingo", "lunes", "martes", "miércoles"],
    short_days: Some(["ju.", "vi.", "sá.", "do.", "lu.", "ma.", "mi."]),
    default: "dd/MM/yyyy",
};

/// Dutch (`nl`), measured in Word (16.0.20625) on 2026-11-25.
const DUTCH: DateNames = DateNames {
    months: ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"],
    short_months: Some(["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"]),
    genitive_months: None,
    days: ["donderdag", "vrijdag", "zaterdag", "zondag", "maandag", "dinsdag", "woensdag"],
    short_days: Some(["do", "vr", "za", "zo", "ma", "di", "wo"]),
    default: "dd-MM-yyyy",
};

/// Swedish (`sv`), measured in Word (16.0.20625) on 2026-11-25.
const SWEDISH: DateNames = DateNames {
    months: ["januari", "februari", "mars", "april", "maj", "juni", "juli", "augusti", "september", "oktober", "november", "december"],
    short_months: Some(["jan", "feb", "mar", "apr", "maj", "jun", "jul", "aug", "sep", "okt", "nov", "dec"]),
    genitive_months: None,
    days: ["torsdag", "fredag", "lördag", "söndag", "måndag", "tisdag", "onsdag"],
    short_days: Some(["tor", "fre", "lör", "sön", "mån", "tis", "ons"]),
    default: "yyyy-MM-dd",
};

/// Polish (`pl`), measured in Word (16.0.20625) on 2026-11-25.
const POLISH: DateNames = DateNames {
    months: ["styczeń", "luty", "marzec", "kwiecień", "maj", "czerwiec", "lipiec", "sierpień", "wrzesień", "październik", "listopad", "grudzień"],
    short_months: Some(["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"]),
    genitive_months: Some([
        "stycznia",
        "lutego",
        "marca",
        "kwietnia",
        "maja",
        "czerwca",
        "lipca",
        "sierpnia",
        "września",
        "października",
        "listopada",
        "grudnia",
    ]),
    days: ["czwartek", "piątek", "sobota", "niedziela", "poniedziałek", "wtorek", "środa"],
    short_days: Some(["czw.", "pt.", "sob.", "niedz.", "pon.", "wt.", "śr."]),
    default: "dd.MM.yyyy",
};

/// Russian (`ru`), measured in Word (16.0.20625) on 2026-11-25.
const RUSSIAN: DateNames = DateNames {
    months: ["январь", "февраль", "март", "апрель", "май", "июнь", "июль", "август", "сентябрь", "октябрь", "ноябрь", "декабрь"],
    short_months: Some(["янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"]),
    genitive_months: Some(["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"]),
    days: ["четверг", "пятница", "суббота", "воскресенье", "понедельник", "вторник", "среда"],
    short_days: Some(["чт", "пт", "сб", "вс", "пн", "вт", "ср"]),
    default: "dd.MM.yyyy",
};

/// Turkish (`tr`): capitalised, as Word writes them, measured in Word (16.0.20625) on 2026-11-25.
const TURKISH: DateNames = DateNames {
    months: ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"],
    short_months: Some(["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"]),
    genitive_months: None,
    days: ["Perşembe", "Cuma", "Cumartesi", "Pazar", "Pazartesi", "Salı", "Çarşamba"],
    short_days: Some(["Per", "Cum", "Cmt", "Paz", "Pzt", "Sal", "Çar"]),
    default: "dd.MM.yyyy",
};

/// Danish (`da`), measured in Word (16.0.20625) on 2026-11-25.
const DANISH: DateNames = DateNames {
    months: ["januar", "februar", "marts", "april", "maj", "juni", "juli", "august", "september", "oktober", "november", "december"],
    short_months: Some(["jan", "feb", "mar", "apr", "maj", "jun", "jul", "aug", "sep", "okt", "nov", "dec"]),
    genitive_months: None,
    days: ["torsdag", "fredag", "lørdag", "søndag", "mandag", "tirsdag", "onsdag"],
    short_days: Some(["to", "fr", "lø", "sø", "ma", "ti", "on"]),
    default: "dd-MM-yyyy",
};

/// Norwegian Bokmål (`nb`, also `no` and `nn`), measured in Word (16.0.20625) on 2026-11-25.
const NORWEGIAN: DateNames = DateNames {
    months: ["januar", "februar", "mars", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "desember"],
    short_months: Some(["jan", "feb", "mar", "apr", "mai", "jun", "jul", "aug", "sep", "okt", "nov", "des"]),
    genitive_months: None,
    days: ["torsdag", "fredag", "lørdag", "søndag", "mandag", "tirsdag", "onsdag"],
    short_days: Some(["tor.", "fre.", "lør.", "søn.", "man.", "tir.", "ons."]),
    default: "dd.MM.yyyy",
};

/// Finnish (`fi`), measured in Word (16.0.20625) on 2026-11-25.
const FINNISH: DateNames = DateNames {
    months: [
        "tammikuu",
        "helmikuu",
        "maaliskuu",
        "huhtikuu",
        "toukokuu",
        "kesäkuu",
        "heinäkuu",
        "elokuu",
        "syyskuu",
        "lokakuu",
        "marraskuu",
        "joulukuu",
    ],
    short_months: Some(["tammi", "helmi", "maalis", "huhti", "touko", "kesä", "heinä", "elo", "syys", "loka", "marras", "joulu"]),
    genitive_months: None,
    days: ["torstai", "perjantai", "lauantai", "sunnuntai", "maanantai", "tiistai", "keskiviikko"],
    short_days: Some(["to", "pe", "la", "su", "ma", "ti", "ke"]),
    default: "d.M.yyyy",
};

/// Hungarian (`hu`, #7652), measured in Word (16.0.20625) on 2026-11-25.
const HUNGARIAN: DateNames = DateNames {
    months: ["január", "február", "március", "április", "május", "június", "július", "augusztus", "szeptember", "október", "november", "december"],
    short_months: Some(["jan.", "febr.", "márc.", "ápr.", "máj.", "jún.", "júl.", "aug.", "szept.", "okt.", "nov.", "dec."]),
    genitive_months: None,
    days: ["csütörtök", "péntek", "szombat", "vasárnap", "hétfő", "kedd", "szerda"],
    short_days: Some(["Cs", "P", "Szo", "V", "H", "K", "Sze"]),
    default: "yyyy. MM. dd.",
};

/// German (Word's Windows NLS forms): `MMMM` = `März`, `MMM` = `Mrz`, `ddd` = `Fr` (two
/// letters), and `dd.MM.yyyy` for a field without a picture. Covers de-DE, de-CH and bare `de`.
const GERMAN: DateNames = DateNames {
    months: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    short_months: Some(["Jan", "Feb", "Mrz", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"]),
    genitive_months: None,
    days: ["Donnerstag", "Freitag", "Samstag", "Sonntag", "Montag", "Dienstag", "Mittwoch"],
    short_days: Some(["Do", "Fr", "Sa", "So", "Mo", "Di", "Mi"]),
    default: "dd.MM.yyyy",
};

/// Austrian Standard German: January is `Jänner`, abbreviated `Jän` (Österreichisches
/// Wörterbuch; Windows NLS `de-AT`). Every other month and weekday matches [`GERMAN`].
const GERMAN_AUSTRIA: DateNames = DateNames {
    months: ["Jänner", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    short_months: Some(["Jän", "Feb", "Mrz", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"]),
    genitive_months: None,
    days: ["Donnerstag", "Freitag", "Samstag", "Sonntag", "Montag", "Dienstag", "Mittwoch"],
    short_days: Some(["Do", "Fr", "Sa", "So", "Mo", "Di", "Mi"]),
    default: "dd.MM.yyyy",
};

/// Choose month and weekday names from the language tag: the primary subtag picks the language,
/// and a region subtag refines it (`de-AT` writes `Jänner`). Tags compare case-insensitively, as
/// `w:lang` values do.
fn date_names(lang: Option<&str>) -> &'static DateNames {
    let mut subtags = lang.unwrap_or("").trim().split(['-', '_']);
    let primary = subtags.next().unwrap_or("").to_ascii_lowercase();
    match primary.as_str() {
        // Austria keeps `Jänner` / `Jän`; Germany and Switzerland keep `Januar` / `Jan`.
        "de" if subtags.any(|region| region.eq_ignore_ascii_case("AT")) => &GERMAN_AUSTRIA,
        "de" => &GERMAN,
        "pt" => &PORTUGUESE,
        "fr" => &FRENCH,
        "es" => &SPANISH,
        "nl" => &DUTCH,
        "sv" => &SWEDISH,
        "pl" => &POLISH,
        "ru" => &RUSSIAN,
        "tr" => &TURKISH,
        "da" => &DANISH,
        "nb" | "no" | "nn" => &NORWEGIAN,
        "fi" => &FINNISH,
        "hu" => &HUNGARIAN,
        _ => &ENGLISH,
    }
}

/// The primary subtag of a language tag (`sv` in `sv-FI`), as written.
fn primary_subtag(lang: Option<&str>) -> &str {
    lang.and_then(|l| l.trim().split(['-', '_']).next()).unwrap_or("")
}

/// The picture Word gives a `TIME` field that has no `\@` switch, in the field's language
/// (Word-measured: Swedish and Finnish use a dot, Hungarian puts the designator first).
pub fn default_time_picture(lang: Option<&str>) -> &'static str {
    if let Some(picture) = lang.and_then(region_time_picture) {
        return picture;
    }
    let primary = primary_subtag(lang).to_ascii_lowercase();
    match primary.as_str() {
        "sv" | "fi" => "h.mm am/pm",
        "hu" => "am/pm h:mm",
        _ => "h:mm am/pm",
    }
}

/// The morning and afternoon designators Word writes for `am/pm` and `a/p` in a language, in
/// that language's own case (Word-measured). Some languages have none: Word writes nothing.
fn am_pm_designators(lang: Option<&str>) -> (&'static str, &'static str) {
    if let Some(designators) = lang.and_then(region_am_pm) {
        return designators;
    }
    let primary = primary_subtag(lang).to_ascii_lowercase();
    match primary.as_str() {
        "tr" => ("ÖÖ", "ÖS"),
        "nb" | "no" | "nn" => ("a.m.", "p.m."),
        "fi" => ("ap.", "ip."),
        "hu" => ("de.", "du."),
        "el" => ("πμ", "μμ"),
        "ja" => ("午前", "午後"),
        "zh" => ("上午", "下午"),
        "ko" => ("오전", "오후"),
        "fr" | "es" | "nl" | "sv" | "ru" | "da" | "pt" => ("", ""),
        _ => ("AM", "PM"),
    }
}

/// The picture Word gives a `DATE` field that has no `\@` switch, in the field's language.
pub fn default_date_picture(lang: Option<&str>) -> &'static str {
    lang.and_then(region_date_picture).unwrap_or_else(|| date_names(lang).default)
}

/// Format a date and time with a Word picture; `days_since` (days since 1970-01-01) gives the weekday.
pub fn format_date_parts(fmt: &str, y: i64, m: usize, d: u32, hms: (u32, u32, u32), days_since: i64) -> String {
    format_date_parts_in(fmt, None, y, m, d, hms, days_since)
}

/// [`format_date_parts`] with month and weekday names in `lang`. Text between single quotes is
/// copied as it is (`'de'`), while doubled apostrophes emit one literal quote anywhere.
#[allow(clippy::too_many_arguments)]
pub fn format_date_parts_in(fmt: &str, lang: Option<&str>, y: i64, m: usize, d: u32, hms: (u32, u32, u32), days_since: i64) -> String {
    format_date_parts_checked(fmt, lang, y, m, d, hms, days_since).0
}

/// Format today's date with a Word picture in `lang`, as a DATE or TIME field shows it: `None`
/// when the picture holds an item Word rejects (`yyy`), which the field reports as an error.
pub fn format_date_field_in(fmt: &str, lang: Option<&str>) -> Option<String> {
    let now = crate::cmd::now_unix();
    let (y, m, d, hms, days) = crate::cmd::local_civil(now, crate::cmd::local_offset_secs(now));
    let (text, valid) = format_date_parts_checked(fmt, lang, y, m as usize, d, hms, days);
    valid.then_some(text)
}

/// [`format_date_parts_in`], also saying whether every picture item is one Word accepts. A run of
/// `d`, `M` or `y` reads in pieces of at most four letters (`MMMMM` is `MMMM` then `M`); a piece
/// of exactly three `y`s is not an item (written as the two-digit year, and reported invalid).
/// Runs of `h`, `H`, `m` or `s` read in pieces of at most two letters (`hhh` is `hh` then `h`).
/// Lowercase `a` runs show `a` for 1–3 letters, `aa` for more, or AM/PM when followed by `/p`.
/// Lowercase `a/p`, like `am/pm`, shows the language's morning designator before noon and its
/// afternoon one from noon on (`AM`/`PM` in English; nothing in French). Japanese items
/// (from storytold/wordcraft#2643, results as Word shows them in any language): `g`/`gg`/`ggg` the
/// era initial, first kanji and name; `e`/`n` the era year (`ee`/`nn` two digits; a single `e`
/// before `年` in the era's first year is `元`); `A`, `O`, `I`, `C` the day, month, minutes and
/// seconds in Japanese numerals. A bare uppercase `A` is the day, not AM/PM.
#[allow(clippy::too_many_arguments)]
fn format_date_parts_checked(
    fmt: &str,
    lang: Option<&str>,
    y: i64,
    m: usize,
    d: u32,
    (hh, mm, ss): (u32, u32, u32),
    days_since: i64,
) -> (String, bool) {
    let mut valid = true;
    let names = date_names(lang);
    let mi = m.saturating_sub(1).min(11);
    let di = days_since.rem_euclid(7) as usize;
    let full_months = match names.genitive_months {
        Some(genitive) if picture_has_day_number(fmt) => genitive,
        _ => names.months,
    };
    let month = full_months.get(mi).copied().unwrap_or(names.months[0]);
    let short_month: String = match names.short_months {
        Some(short) => short.get(mi).copied().unwrap_or_default().to_string(),
        None => names.months.get(mi).copied().unwrap_or_default().chars().take(3).collect(),
    };
    let day = names.days.get(di).copied().unwrap_or(names.days[0]);
    let short_day: String = match names.short_days {
        Some(short) => short.get(di).copied().unwrap_or_default().to_string(),
        None => day.chars().take(3).collect(),
    };
    let (morning, afternoon) = am_pm_designators(lang);
    let designator = if hh < 12 { morning } else { afternoon };
    let mut out = String::new();
    let chars: Vec<char> = fmt.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars.get(i).copied().unwrap_or(' ');
        // Text in single quotes is shown as it is; two quotes in a row are one, inside quoted
        // text or out of it.
        if c == '\'' && chars.get(i + 1) == Some(&'\'') {
            out.push('\'');
            i += 2;
            continue;
        }
        if c == '\'' {
            i += 1;
            while let Some(&q) = chars.get(i) {
                i += 1;
                if q != '\'' {
                    out.push(q);
                } else if chars.get(i) == Some(&'\'') {
                    out.push('\'');
                    i += 1;
                } else {
                    break;
                }
            }
            continue;
        }
        // `am/pm` (any case) is one token: the language's designator, in capitals when the
        // token is all capitals and otherwise in the language's own case.
        if let Some(word) = chars.get(i..i + 5).map(|w| w.iter().collect::<String>()).filter(|w| w.eq_ignore_ascii_case("am/pm")) {
            if word == "AM/PM" {
                out.push_str(&designator.to_uppercase())
            } else {
                out.push_str(designator)
            }
            i += 5;
            continue;
        }
        // Day and year letters group in either case (`Yyyy`, `Dd`); other letters only with
        // the same letter (`M` months, `m` minutes).
        let same = |x: char| x == c || (matches!(c, 'd' | 'D' | 'y' | 'Y') && x.eq_ignore_ascii_case(&c));
        let mut n = 1;
        while chars.get(i + n).copied().is_some_and(same) {
            n += 1;
        }
        if c == 'a' {
            i += n;
            if chars.get(i) == Some(&'/') && chars.get(i + 1) == Some(&'p') {
                out.push_str(designator);
                i += 2;
            } else {
                out.push_str(if n <= 3 { "a" } else { "aa" });
            }
            continue;
        }
        if let Some(used) = japanese_item(&mut out, &chars, i, n, (y, m, d), (mm, ss)) {
            i += used;
            continue;
        }
        if matches!(c, 'd' | 'D' | 'M' | 'y' | 'Y') {
            n = n.min(4);
            if matches!(c, 'y' | 'Y') && n == 3 {
                valid = false;
            }
        } else if matches!(c, 'h' | 'H' | 'm' | 's') {
            n = n.min(2);
        }
        match (c, n) {
            ('y' | 'Y', 4..) => out.push_str(&format!("{y:04}")),
            ('y' | 'Y', _) => out.push_str(&format!("{:02}", y % 100)),
            ('M', 4..) => out.push_str(month),
            ('M', 3) => out.push_str(&short_month),
            ('M', 2) => out.push_str(&format!("{m:02}")),
            ('M', 1) => out.push_str(&m.to_string()),
            ('d' | 'D', 4..) => out.push_str(day),
            ('d' | 'D', 3) => out.push_str(&short_day),
            ('d' | 'D', 2) => out.push_str(&format!("{d:02}")),
            ('d' | 'D', 1) => out.push_str(&d.to_string()),
            ('H', 2..) => out.push_str(&format!("{hh:02}")),
            ('H', _) => out.push_str(&hh.to_string()),
            ('h', 2..) => out.push_str(&format!("{:02}", if hh.is_multiple_of(12) { 12 } else { hh % 12 })),
            ('h', _) => out.push_str(&(if hh.is_multiple_of(12) { 12 } else { hh % 12 }).to_string()),
            ('m', 2..) => out.push_str(&format!("{mm:02}")),
            ('m', _) => out.push_str(&mm.to_string()),
            ('s', 2..) => out.push_str(&format!("{ss:02}")),
            ('s', _) => out.push_str(&ss.to_string()),
            _ => {
                for _ in 0..n {
                    out.push(c);
                }
            }
        }
        i += n;
    }
    (out, valid)
}

/// Whether a date picture holds a day-of-month item (`d` or `dd`, not `ddd`/`dddd`) outside quoted
/// text. Day runs read in pieces of at most four letters, as in [`format_date_parts_checked`].
fn picture_has_day_number(fmt: &str) -> bool {
    let chars: Vec<char> = fmt.chars().collect();
    let mut i = 0;
    let mut quoted = false;
    while let Some(&c) = chars.get(i) {
        if c == '\'' {
            quoted = !quoted;
            i += 1;
            continue;
        }
        if quoted || !c.eq_ignore_ascii_case(&'d') {
            i += 1;
            continue;
        }
        let mut n = 1;
        while chars.get(i + n).is_some_and(|x| x.eq_ignore_ascii_case(&'d')) {
            n += 1;
        }
        if matches!(n % 4, 1 | 2) {
            return true;
        }
        i += n;
    }
    false
}

/// Write the Japanese picture item at `chars[i]` (a run of `n` equal letters), returning how many
/// letters it used, or `None` when the letter is not a Japanese item. `A`, `O`, `I` and `C` are
/// one numeral per letter; `g` runs read as `ggg` pieces then `gg` or `g`; `e`/`n` runs as `ee`
/// pieces then `e`. An uppercase `A` before `M` is not an item (it stays literal).
fn japanese_item(out: &mut String, chars: &[char], i: usize, n: usize, (y, m, d): (i64, usize, u32), (mm, ss): (u32, u32)) -> Option<usize> {
    let c = chars.get(i).copied()?;
    if matches!(c, 'A' | 'O' | 'I' | 'C') && (c != 'A' || chars.get(i + 1) != Some(&'M')) {
        let value = match c {
            'A' => d,
            'O' => u32::try_from(m).unwrap_or(0),
            'I' => mm,
            _ => ss,
        };
        out.push_str(&japanese_numeral(value));
        return Some(1);
    }
    if c == 'g' {
        let piece = n.min(3);
        if let Some(era) = japanese_era(y, m, d) {
            match piece {
                3 => out.push_str(era.name),
                2 => out.extend(era.name.chars().take(1)),
                _ => out.push(era.initial),
            }
        }
        return Some(piece);
    }
    if matches!(c, 'e' | 'n') {
        let piece = n.min(2);
        if let Some(era) = japanese_era(y, m, d) {
            let year = y.saturating_sub(era.start.0).saturating_add(1);
            if piece == 1 && year == 1 && chars.get(i + 1) == Some(&'年') {
                out.push('元');
            } else if piece == 2 {
                out.push_str(&format!("{year:02}"));
            } else {
                out.push_str(&year.to_string());
            }
        }
        return Some(piece);
    }
    None
}

/// A Japanese era as date pictures show it: Latin initial (`g`), name (`ggg`, its first kanji
/// being `gg`) and first day (year, month, day).
struct JapaneseEra {
    initial: char,
    name: &'static str,
    start: (i64, usize, u32),
}

/// The modern Japanese eras, newest first.
const JAPANESE_ERAS: [JapaneseEra; 5] = [
    JapaneseEra { initial: 'R', name: "令和", start: (2019, 5, 1) },
    JapaneseEra { initial: 'H', name: "平成", start: (1989, 1, 8) },
    JapaneseEra { initial: 'S', name: "昭和", start: (1926, 12, 25) },
    JapaneseEra { initial: 'T', name: "大正", start: (1912, 7, 30) },
    JapaneseEra { initial: 'M', name: "明治", start: (1868, 1, 25) },
];

/// The era a date falls in; `None` before Meiji.
fn japanese_era(y: i64, m: usize, d: u32) -> Option<&'static JapaneseEra> {
    JAPANESE_ERAS.iter().find(|e| (y, m, d) >= e.start)
}

/// A number in Japanese numerals (counting form: 十五, 二十五, 三十一); zero is `○`.
fn japanese_numeral(n: u32) -> String {
    const DIGITS: [char; 10] = ['\u{25CB}', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    let digit = |k: u32| DIGITS.get(k as usize).copied().unwrap_or('\u{25CB}');
    if n == 0 {
        return digit(0).to_string();
    }
    let mut out = String::new();
    let mut rest = n;
    for (unit, mark) in [(1000, Some('千')), (100, Some('百')), (10, Some('十')), (1, None)] {
        let k = rest / unit;
        rest %= unit;
        if k == 0 {
            continue;
        }
        if k > 1 || mark.is_none() {
            if k >= 10 {
                // Out of the range dates use; write the digits plainly.
                out.extend(k.to_string().chars().filter_map(|c| c.to_digit(10)).map(digit));
            } else {
                out.push(digit(k));
            }
        }
        if let Some(mark) = mark {
            out.push(mark);
        }
    }
    out
}

/// Insert › Symbol: the character at the caret, in its own font when `font` names one (the rest of
/// the text keeps the caret's font).
pub(super) fn symbol(s: &mut Session, v: &Value) -> CmdResult {
    let c = p::req_str(v, "char")?;
    if c.is_empty() || c.chars().count() > 64 {
        return Err(CmdError::Params("char: 1–64 characters".into()));
    }
    let font = p::str(v, "font").map(str::trim).filter(|f| !f.is_empty());
    let Some(font) = font else {
        type_text(s, c)?;
        return sel_result(s);
    };
    if font.len() > 256 {
        return Err(CmdError::Params("font: a family name".into()));
    }
    let base = s.typing_props();
    // A symbol font's character remembers it as its own font (`w:sym`), so changing the text's
    // font later keeps the symbol; other fonts are ordinary run formatting. `w:sym` holds a 16-bit
    // code, so a character beyond the Basic Multilingual Plane stays ordinary text in that font.
    // Each character decides for itself, so a mixed string keeps its symbols and its text apart.
    let font_is_symbol = wordcraft_doc::symbol_fonts::is_symbol_font(font);
    let mut r = Ok(());
    let mut buf = [0u8; 4];
    for ch in c.chars() {
        let mut props = base.clone();
        let private_use = ('\u{F020}'..='\u{F0FF}').contains(&ch);
        if u32::from(ch) <= 0xFFFF && (font_is_symbol || private_use) {
            props.sym_font = Some(font.to_string());
        } else {
            props.font = Some(font.to_string());
        }
        s.pending = Some(props);
        r = type_text(s, ch.encode_utf8(&mut buf));
        if r.is_err() {
            break;
        }
    }
    // Typing on after the symbol goes on in the text's own font.
    s.pending = Some(base);
    r?;
    sel_result(s)
}

pub(super) fn field(s: &mut Session, v: &Value) -> CmdResult {
    let instr = p::req_str(v, "instr")?.trim().to_string();
    if instr.is_empty() || instr.len() > 4096 {
        return Err(CmdError::Params("bad field code".into()));
    }
    let result = p::str(v, "result").unwrap_or("").to_string();
    let props = s.typing_props();
    let at = delete_selection(s)?;
    let end = s.doc.insert_object(
        &at,
        InlineObject::Field { instr, result, locked: false, dirty: false, code: false, form: String::new(), code_paras: None },
        &props,
    )?;
    s.sel = Selection::caret(end);
    let _ = crate::cmd::references::update_fields_after_insert(s);
    sel_result(s)
}

pub(super) fn cover_page(s: &mut Session, v: &Value) -> CmdResult {
    use crate::cmd::controls::bound::{DocProperty, bound_control, one_line};
    // The title, subtitle and author are controls bound to the Title, Subject and Author
    // properties, as on Word's cover pages: a value given here sets the property, and a new
    // cover takes the user's name as Author when the document has none.
    let items = [
        (DocProperty::Title, "title", "Document Title"),
        (DocProperty::Subject, "subtitle", "Document subtitle"),
        (DocProperty::Author, "author", "Author"),
    ];
    for (prop, param, _) in items {
        if let Some(value) = p::str(v, param)
            && prop.get(&s.doc) != value
        {
            prop.set(&mut s.doc, value);
        }
    }
    if p::str(v, "author").is_none() && DocProperty::Author.get(&s.doc).is_empty() && !s.author.is_empty() {
        let user = s.author.clone();
        DocProperty::Author.set(&mut s.doc, &user);
    }
    // (block index in the cover, control, value: empty while the placeholder shows)
    let mut controls: Vec<(usize, ContentControl, String)> = Vec::new();
    let mut bound = |i: usize, (prop, _, placeholder): (DocProperty, &str, &str), doc: &wordcraft_doc::Document| {
        let value = one_line(&prop.get(doc));
        let text = if value.is_empty() { placeholder.to_string() } else { value.clone() };
        let mut ctl = bound_control(prop, placeholder);
        // Word titles the Subject control on its covers "Subtitle".
        if prop == DocProperty::Subject {
            ctl.title = "Subtitle".into();
        }
        controls.push((i, ctl, value));
        text
    };
    let [title_item, subtitle_item, author_item] = items;
    let accent = Rgb(0x15, 0x60, 0x82);
    let mut blocks = Vec::new();
    for _ in 0..8 {
        blocks.push(Block::Para(Paragraph::new()));
    }
    let title = bound(blocks.len(), title_item, &s.doc);
    let mut t =
        Paragraph::with_text(&title, CharProps { size: Some(44.0), color: Some(TextColor::Rgb(accent)), ..Default::default() }).styled("Title");
    t.props.borders = Some(wordcraft_doc::props::Borders {
        bottom: Some(wordcraft_doc::props::Border { style: wordcraft_doc::props::BorderStyle::Single, width: 2.0, color: Some(accent), space: 6.0 }),
        ..Default::default()
    });
    blocks.push(Block::Para(t));
    let subtitle = bound(blocks.len(), subtitle_item, &s.doc);
    blocks.push(Block::Para(Paragraph::with_text(&subtitle, CharProps::default()).styled("Subtitle")));
    for _ in 0..14 {
        blocks.push(Block::Para(Paragraph::new()));
    }
    let author = bound(blocks.len(), author_item, &s.doc);
    blocks
        .push(Block::Para(Paragraph::with_text(&author, CharProps { bold: Some(true), color: Some(TextColor::Rgb(accent)), ..Default::default() })));
    // The date is a date control showing today.
    let date_format = "MMMM d, yyyy";
    let today = format_date(date_format);
    let mut date_ctl = ContentControl::new(ControlKind::Date {
        full_date: format!("{}T00:00:00Z", format_date("yyyy-MM-dd")),
        format: date_format.into(),
        lid: "en-US".into(),
        calendar: "gregorian".into(),
        store_as: "dateTime".into(),
    });
    date_ctl.title = "Date".into();
    controls.push((blocks.len(), date_ctl, today.clone()));
    let mut date = Paragraph::with_text(&today, CharProps::default());
    date.insert_text(date.len(), "\u{000C}", &CharProps::default())?;
    blocks.push(Block::Para(date));
    let frag = wordcraft_doc::edit::Fragment { blocks, ..Default::default() };
    let n = frag.blocks.len();
    // Another cover page replaces the one there, in its place, as in Word.
    let mut first = 0;
    if let Some(old) = crate::cmd::controls::gallery_block(s, COVER_PAGES) {
        first = crate::cmd::controls::delete_block_control(s, &old)?;
    }
    // The fragment goes into an empty paragraph there (before a table, a new one).
    let blocks = s.doc.story_mut(StoryRef::Body)?;
    let first = first.min(blocks.len());
    let at_para = blocks.get(first).is_some_and(|b| matches!(**b, Block::Para(_)));
    if !at_para {
        blocks.insert(first, std::sync::Arc::new(Block::Para(Paragraph::new())));
    }
    let start = Pos::new(StoryRef::Body, Path::top(first), 0);
    if at_para {
        s.doc.split_paragraph(&start)?;
    }
    super::super::outline::open_for_insert(s, &start, n);
    s.doc.insert_fragment(&start, &frag)?;
    // The controls inside their paragraphs, last first; the text there is what each shows.
    for (i, ctl, value) in controls.into_iter().rev() {
        let path = start.path.with_last(start.path.last() + i);
        let len = if value.is_empty() { ctl.placeholder_shown().len() } else { value.len() };
        let (a, b) = (Pos::new(StoryRef::Body, path.clone(), 0), Pos::new(StoryRef::Body, path, len));
        crate::cmd::controls::wrap_inline(s, ctl, &a, &b, &value)?;
    }
    // The cover page is one Cover Pages content control, from its first paragraph through the
    // one ending in the page break.
    let last = Pos::new(StoryRef::Body, start.path.with_last(start.path.last() + n - 1), 0);
    crate::cmd::controls::wrap_blocks(s, cover_kind(), &start, &last)?;
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    sel_result(s)
}

/// `insert.coverPage {"entry"}`: the document's own Cover Pages gallery entry (`coverPg`) goes at the
/// start of the body, wherever the selection is, in place of the cover page there, as in Word. It
/// is one Cover Pages content control, like the built-in cover, so Remove Current Cover Page takes
/// it away; an entry that goes on its own page (`pg`) is followed by a page break.
pub(super) fn cover_page_entry(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "entry")?;
    let e = crate::cmd::tools::gallery_entry(&s.doc, name, "coverPg").ok_or_else(|| CmdError::Params(format!("no Cover Pages entry `{name}`")))?;
    let (mut frag, behavior) = crate::cmd::tools::entry_fragment(&s.doc, e);
    if frag.blocks.is_empty() {
        return Err(CmdError::Params(format!("the Cover Pages entry `{name}` is empty")));
    }
    // The content ends in a paragraph, so the control ends where the cover does (and a page
    // break has a paragraph to go in).
    if !matches!(frag.blocks.last(), Some(Block::Para(_))) {
        frag.blocks.push(Block::Para(Paragraph::new()));
    }
    if behavior == "pg"
        && let Some(Block::Para(last)) = frag.blocks.last_mut()
    {
        let end = last.len();
        last.insert_text(end, "\u{000C}", &CharProps::default())?;
    }
    if let Some(old) = crate::cmd::controls::gallery_block(s, COVER_PAGES) {
        crate::cmd::controls::delete_block_control(s, &old)?;
    }
    // The fragment goes into an empty paragraph at the start (before a table, a new one).
    let blocks = s.doc.story_mut(StoryRef::Body)?;
    let at_para = blocks.first().is_some_and(|b| matches!(**b, Block::Para(_)));
    if !at_para {
        blocks.insert(0, std::sync::Arc::new(Block::Para(Paragraph::new())));
    }
    let start = Pos::new(StoryRef::Body, Path::top(0), 0);
    if at_para {
        s.doc.split_paragraph(&start)?;
    }
    let before = s.doc.story(StoryRef::Body).map_or(0, |b| b.len());
    super::super::outline::open_for_insert(s, &start, frag.blocks.len());
    s.doc.insert_fragment(&start, &frag)?;
    // The blocks the entry became: the empty paragraph it went into and the ones it added.
    let after = s.doc.story(StoryRef::Body).map_or(0, |b| b.len());
    let last = Pos::new(StoryRef::Body, Path::top(after.saturating_sub(before)), 0);
    crate::cmd::controls::wrap_blocks(s, cover_kind(), &start, &last)?;
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    s.goal_x = None;
    sel_result(s)
}

/// The building block gallery Word's cover pages come from (`w:docPartGallery`).
const COVER_PAGES: &str = "Cover Pages";

fn cover_kind() -> ControlKind {
    ControlKind::Gallery { list: false, gallery: COVER_PAGES.into(), category: String::new(), unique: true }
}

/// Insert › Cover Page › Remove Current Cover Page: the first Cover Pages control in the body goes
/// with everything in it; the text after it becomes the start of the document.
pub(super) fn remove_cover_page(s: &mut Session, _v: &Value) -> CmdResult {
    let Some(cover) = crate::cmd::controls::gallery_block(s, COVER_PAGES) else {
        return Ok(json!({"removed": false}));
    };
    crate::cmd::controls::delete_block_control(s, &cover)?;
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    s.goal_x = None;
    Ok(json!({"removed": true}))
}

/// Why Insert › Drop Cap is off at the caret, as in Word: in a table cell, in an empty paragraph
/// and in one that starts with a space. A selection must be fit throughout (what Dropped and In
/// margin need), unless a paragraph in it has a drop cap for None to take away.
pub(super) fn drop_cap_off(s: &Session) -> Option<&'static str> {
    let why = drop_cap_selection_off(s)?;
    let story = s.sel.focus.story;
    let has_cap =
        crate::cmd::selected_paths(s).iter().any(|path| s.doc.para(story, path).is_some_and(|p| s.doc.styles.resolve_para(&p.props).drop_cap > 0));
    (!has_cap).then_some(why)
}

fn drop_cap_first_letter(first: Option<char>) -> Option<&'static str> {
    match first {
        None => Some("the paragraph is empty"),
        Some(c) if c.is_whitespace() => Some("the paragraph starts with a space"),
        Some(_) => None,
    }
}

/// The same check for every selected paragraph, as the command formats them all.
fn drop_cap_selection_off(s: &Session) -> Option<&'static str> {
    let story = s.sel.focus.story;
    for path in crate::cmd::selected_paths(s) {
        if path.cell().is_some() {
            return Some("drop caps can't go in a table");
        }
        let first = s.doc.para(story, &path).and_then(|p| p.text.chars().next());
        if let Some(why) = drop_cap_first_letter(first) {
            return Some(why);
        }
    }
    None
}

/// Insert › Drop Cap and Drop Cap Options: none, or the letter dropped into the text or hung in
/// the margin, `lines` tall, `distance` points from the text, in `font` (unset: the text's).
/// None takes all of it away, the letter's font with it.
pub(super) fn drop_cap(s: &mut Session, v: &Value) -> CmdResult {
    let lines = v.get("lines").and_then(Value::as_f64).filter(|l| l.is_finite());
    let none = p::str(v, "position") == Some("none") || lines == Some(0.0);
    let margin = p::str(v, "position") == Some("margin");
    let lines_given = lines.is_some();
    let lines = lines.map_or(3.0, |l| l.round().clamp(1.0, 10.0)) as u8;
    let distance = p::f32(v, "distance").map_or(0.0, |d| d.clamp(0.0, wordcraft_doc::resolve::MAX_DROP_CAP_DISTANCE));
    // A family name, not a paragraph of text.
    let font = p::str(v, "font").map(str::trim).filter(|f| !f.is_empty()).map(|f| f.chars().take(64).collect::<String>());
    if !none && let Some(why) = drop_cap_selection_off(s) {
        return Err(CmdError::Failed(why.into()));
    }
    // `keep` (the menu's Dropped / In margin): a paragraph that has a drop cap keeps its
    // resolved lines, distance and font unless given here.
    let keep = !none && v.get("keep").and_then(Value::as_bool) == Some(true);
    let (distance_given, font_given) = (p::f32(v, "distance").is_some(), v.get("font").is_some());
    let styles = s.doc.styles.clone();
    crate::cmd::para::fmt(s, &|p| {
        let resolved = styles.resolve_para(p);
        // Clearing direct cap fields reveals whether None needs to override an inherited cap.
        let style_cap = styles
            .resolve_para(&wordcraft_doc::props::ParaProps {
                drop_cap: None,
                drop_cap_margin: None,
                drop_cap_distance: None,
                drop_cap_font: None,
                drop_cap_indent_first: None,
                ..p.clone()
            })
            .drop_cap;
        let was_margin = resolved.drop_cap > 0 && resolved.drop_cap_margin;
        // The first-line indent the paragraph's style alone gives it, without its own.
        let style_first =
            styles.resolve_para(&wordcraft_doc::props::ParaProps { indent_first: None, indent_first_chars: None, ..p.clone() }).indent_first;
        if !none && margin && !was_margin {
            // The effective indent moves to the cap, in points, whether set directly (points or
            // character units) or inherited from the style, which an explicit zero then overrides.
            p.drop_cap_indent_first = (resolved.indent_first.is_finite() && resolved.indent_first != 0.0).then_some(resolved.indent_first);
            p.indent_first = (style_first != 0.0).then_some(0.0);
            p.indent_first_chars = None;
        } else if (none || !margin)
            && let Some(indent) = p.drop_cap_indent_first.take()
        {
            // Back to the text paragraph; one the style gives anyway is inherited again.
            p.indent_first = (indent != style_first).then_some(indent);
            p.indent_first_chars = None;
        }
        let kept = keep && resolved.drop_cap > 0;
        p.drop_cap = if none { (style_cap > 0).then_some(0) } else { Some(if kept && !lines_given { resolved.drop_cap } else { lines }) };
        p.drop_cap_margin = (!none && margin).then_some(true);
        let d = if kept && !distance_given { resolved.drop_cap_distance } else { distance };
        p.drop_cap_distance = (!none && d > 0.0).then_some(d);
        p.drop_cap_font = if kept && !font_given { resolved.drop_cap_font } else { font.clone().filter(|_| !none) }.map(String::into_boxed_str);
    })
}

/// Insert › Drop Cap at the caret: the menu's highlight and the Drop Cap dialog's values.
#[derive(Clone, Debug, PartialEq)]
pub struct DropCapState {
    /// `none`, `dropped` or `margin`.
    pub position: &'static str,
    /// Lines to drop (3 when there is no drop cap).
    pub lines: u8,
    /// Distance from the text, points.
    pub distance: f32,
    /// The letter's own font, if it has one.
    pub font: Option<String>,
    /// The font of the paragraph's first character.
    pub text_font: String,
}

pub fn drop_cap_state(s: &Session) -> DropCapState {
    let para = s.doc.para_at(&s.sel.focus);
    let props = para.map(|p| p.props.clone()).unwrap_or_default();
    let rp = s.doc.styles.resolve_para(&props);
    let first = para.map(|p| p.props_at(0).clone()).unwrap_or_default();
    let text_font = s.doc.styles.resolve_char_in(props.style.as_deref(), None, &first).font;
    DropCapState {
        position: match (rp.drop_cap, rp.drop_cap_margin) {
            (0, _) => "none",
            (_, true) => "margin",
            _ => "dropped",
        },
        lines: if rp.drop_cap == 0 { 3 } else { rp.drop_cap },
        distance: if rp.drop_cap == 0 { 0.0 } else { rp.drop_cap_distance },
        font: rp.drop_cap_font.filter(|_| rp.drop_cap > 0),
        text_font,
    }
}

#[cfg(test)]
mod date_time_locale_tests {
    use super::*;
    /// A DATE field without an explicit language initially uses the paragraph's and document's
    /// inherited pt-BR language, just as the subsequent refresh will.
    #[test]
    fn date_field_inherits_document_default_locale_on_first_render() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        std::sync::Arc::make_mut(&mut s.doc.styles).default_chr.lang = Some("pt-BR".into());
        s.run(
            "insert.dateTime",
            &json!({
                "format": "d 'de' MMMM 'de' yyyy", "update": true
            }),
        )
        .unwrap();

        let path = s.doc.para_paths(StoryRef::Body).remove(0);
        let p = s.doc.para(StoryRef::Body, &path).unwrap();
        let InlineObject::Field { result, .. } = &p.objects[0] else { panic!("expected DATE field") };
        let expected = format_date_in("d 'de' MMMM 'de' yyyy", Some("pt-BR"));
        assert_eq!(*result, expected);
        assert!(result.contains(" de "));
        let before = result.clone();
        crate::cmd::references::refresh_date_fields(&mut s.doc);
        let p = s.doc.para(StoryRef::Body, &path).unwrap();
        let InlineObject::Field { result, .. } = &p.objects[0] else { panic!("expected DATE field") };
        assert_eq!(*result, before, "refresh must not switch languages");
    }

    /// Fixed date text uses the selected pt-BR editing language, without dropping the
    /// caret's other character formatting or making the insertion refreshable.
    #[test]
    fn fixed_date_text_keeps_selected_language() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run(
            "insert.dateTime",
            &json!({
                "format": "d 'de' MMMM 'de' yyyy", "language": "pt-BR", "update": false
            }),
        )
        .unwrap();
        let path = s.doc.para_paths(StoryRef::Body).remove(0);
        let p = s.doc.para(StoryRef::Body, &path).unwrap();
        assert_eq!(p.props_of_char(0).lang.as_deref(), Some("pt-BR"));
        assert_eq!(p.plain_text(), format_date_in("d 'de' MMMM 'de' yyyy", Some("pt-BR")));
        assert!(p.objects.iter().all(|o| !matches!(o, InlineObject::Field { .. })));
    }

    /// Word's doubled apostrophe escapes one literal quote both before and inside a quoted run.
    /// The existing three-character abbreviations must preserve accented Portuguese characters.
    #[test]
    fn word_date_picture_doubled_apostrophes_and_accented_abbreviations() {
        let format = |pic, day| format_date_parts_in(pic, Some("pt-BR"), 2026, 10, day, (12, 0, 0), 2);
        assert_eq!(format("d''MM", 20), "20'10");
        assert_eq!(format("d 'd''água' MMMM", 20), "20 d'água outubro");
        assert_eq!(format("ddd", 20), "sáb");
        assert_eq!(format("MMM", 20), "out");
        assert_eq!(format("MMMM", 20), "outubro");
    }

    /// German month and weekday names, and the default picture, are chosen by the language tag
    /// (de-DE, de-AT, de-CH), as in Word (#7146).
    #[test]
    fn german_date_names_render_for_de() {
        assert_eq!(format_date_parts_in("dddd, d. MMMM yyyy", Some("de-DE"), 2026, 11, 21, (12, 0, 0), 2), "Samstag, 21. November 2026");
        assert_eq!(default_date_picture(Some("de-CH")), "dd.MM.yyyy");
    }

    /// Windows NLS short forms: two-letter weekdays (`Mo`, `Di`…) and `Mrz` for March, with no
    /// trailing full stop (#7146).
    #[test]
    fn german_short_names_match_windows_nls() {
        let format = |pic| format_date_parts_in(pic, Some("de-DE"), 2026, 3, 15, (12, 0, 0), 3);
        assert_eq!(format("ddd, d. MMM yyyy"), "So, 15. Mrz 2026");
        assert_eq!(format("dddd"), "Sonntag");
        assert_eq!(format("MMM"), "Mrz");
    }

    /// Austrian Standard German writes January as `Jänner` (`Jän`), while Germany, Switzerland
    /// and bare `de` keep `Januar` (`Jan`); every other name is shared (#7146).
    #[test]
    fn austrian_german_january_is_jaenner() {
        let january = |lang, pic| format_date_parts_in(pic, Some(lang), 2026, 1, 15, (12, 0, 0), 0);
        assert_eq!(january("de-AT", "MMMM"), "Jänner");
        assert_eq!(january("de-AT", "MMM"), "Jän");
        assert_eq!(january("de_at", "MMMM"), "Jänner", "region subtags compare case-insensitively");
        for lang in ["de-DE", "de-CH", "de"] {
            assert_eq!(january(lang, "MMMM"), "Januar", "{lang}");
            assert_eq!(january(lang, "MMM"), "Jan", "{lang}");
        }
        // Only January differs: February and March read the same in Austria and Germany.
        for month in [2, 3] {
            let names = |lang| format_date_parts_in("MMMM MMM", Some(lang), 2026, month, 1, (12, 0, 0), 0);
            assert_eq!(names("de-AT"), names("de-DE"));
        }
    }

    /// Fixed date text inserted for Portugal keeps `pt-PT` on its run, with the Portuguese month
    /// and weekday names; the command used to reject `pt-PT`.
    #[test]
    fn fixed_date_text_keeps_european_portuguese() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.dateTime", &json!({"format": "dddd, d 'de' MMMM 'de' yyyy", "language": "pt-PT"})).unwrap();
        let path = s.doc.para_paths(StoryRef::Body).remove(0);
        let p = s.doc.para(StoryRef::Body, &path).unwrap();
        assert_eq!(p.props_of_char(0).lang.as_deref(), Some("pt-PT"));
        assert_eq!(p.plain_text(), format_date_in("dddd, d 'de' MMMM 'de' yyyy", Some("pt-PT")));
        assert_eq!(
            format_date_parts_in("dddd, d 'de' MMMM 'de' yyyy", Some("pt-PT"), 2026, 11, 12, (9, 0, 0), 20_769),
            "quinta-feira, 12 de novembro de 2026"
        );
        assert_eq!(default_date_picture(Some("pt-PT")), "dd/MM/yyyy");
        assert!(s.run("insert.dateTime", &json!({"language": "pt-AO"})).is_err());
    }

    /// A pt-BR dynamic field keeps its result after DOCX round-trip and refresh.
    #[test]
    fn pt_br_date_time_dialog_inserts_dynamic_field() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.dateTime", &json!({"format": "d 'de' MMMM 'de' yyyy", "language": "pt-BR", "update": true})).unwrap();
        let bytes = wordcraft_docx::write(&s.doc).unwrap();
        let mut doc = wordcraft_docx::read(&bytes).unwrap();
        crate::cmd::references::refresh_date_fields(&mut doc);
        let paths = doc.para_paths(StoryRef::Body);
        let p = doc.para(StoryRef::Body, &paths[0]).unwrap();
        let InlineObject::Field { result, .. } = &p.objects[0] else { panic!("expected field") };
        assert_eq!(result, &format_date_in("d 'de' MMMM 'de' yyyy", Some("pt-BR")));
    }

    /// Hungarian names, abbreviations, `am/pm` text and the default pictures, as Word for Mac
    /// writes them in a hu-HU document (#7652). Monday 23 November 2026 is day 20780.
    #[test]
    fn hungarian_date_names_render_for_hu() {
        let at = |pic: &str, m, d, hh, days| format_date_parts_in(pic, Some("hu-HU"), 2026, m, d, (hh, 5, 0), days);
        assert_eq!(at("yyyy. MMMM d., dddd", 11, 23, 9, 20780), "2026. november 23., hétfő");
        assert_eq!(at("dddd, yyyy. MMMM d.", 11, 23, 9, 20780), "hétfő, 2026. november 23.");
        assert_eq!(at("yyyy. MMM d.", 11, 23, 9, 20780), "2026. nov. 23.");
        assert_eq!(at("ddd, MMM d.", 11, 23, 9, 20780), "H, nov. 23.");
        assert_eq!(at("MMM", 2, 15, 9, 20499), "febr.");
        assert_eq!(at("MMM", 9, 15, 9, 20711), "szept.");
        assert_eq!(at("ddd dddd", 11, 28, 9, 20785), "Szo szombat");
        assert_eq!(at("yyyy'. év' MMMM d'-án'", 11, 23, 9, 20780), "2026. év november 23-án");
        assert_eq!(at("h:mm am/pm", 11, 23, 9, 20780), "9:05 de.");
        assert_eq!(at("h:mm am/pm", 11, 23, 15, 20780), "3:05 du.");
        assert_eq!(at("h:mm AM/PM", 11, 23, 9, 20780), "9:05 DE.");
        assert_eq!(at("h:mm a/p", 11, 23, 15, 20780), "3:05 du.");
        assert_eq!(at("H:mm", 11, 23, 15, 20780), "15:05");
        assert_eq!(default_date_picture(Some("hu-HU")), "yyyy. MM. dd.");
        assert_eq!(at(default_date_picture(Some("hu-HU")), 11, 23, 9, 20780), "2026. 11. 23.");
        assert_eq!(at(default_time_picture(Some("hu-HU")), 11, 23, 15, 20780), "du. 3:05");
        assert_eq!(default_time_picture(Some("en-US")), "h:mm am/pm");
    }

    /// `a/p` is one token, as in Word: it writes `AM`/`PM`, not `PM/p` (#7652).
    #[test]
    fn a_slash_p_is_one_token() {
        assert_eq!(format_date_parts_in("h:mm a/p", Some("en-US"), 2026, 11, 23, (15, 5, 0), 20780), "3:05 PM");
        assert_eq!(format_date_parts_in("h:mm am/pm", None, 2026, 11, 23, (9, 5, 0), 20780), "9:05 AM");
    }
}
