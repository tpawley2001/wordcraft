//! Insert tab: pages, tables, pictures, shapes, links, bookmarks, headers/footers, text, symbols.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::para::{Float, InlineObject, ShapeKind, Wrap};
use wordcraft_doc::props::{Align, Border, Borders, CharProps, Rgb, TabAlign, TabStop, TextColor};
use wordcraft_doc::{Block, Paragraph, PartKind, Path, Pos, StoryRef, Table, para_block};

use super::{delete_selection, sel_result, split_para, type_text, type_text_with_lang};
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

mod date_defaults;
mod header_footer;
mod items;
mod links;
mod objects;
mod time_defaults;

use header_footer::{alignment_tab, create_hf, edit_hf, header_footer, new_empty_headers, strip_headers};
pub(crate) use header_footer::{entry_into_hf, saved_copy};
pub use items::{
    DropCapState, default_date_picture, default_time_picture, drop_cap_state, format_date, format_date_at, format_date_at_in, format_date_field_in,
    format_date_in, format_date_parts, format_date_parts_in,
};
use items::{cover_page, cover_page_entry, date_time, drop_cap, drop_cap_off, field, page_number, remove_cover_page, remove_page_numbers, symbol};
pub use links::{LinkSpan, MAX_SCREEN_TIP, bookmark_name_ok, bookmark_range, bookmark_span, has_link, link_at_selection, selected_link_tip};
use links::{bookmark, delete_bookmark, edit_link, link, link_targets, remove_link};
pub use objects::{MAX_TABLE_ROWS, base64_decode, base64_encode};
pub(crate) use objects::{check_picture_size, image_ext, picture};
use objects::{icon, shape, table, text_box};
pub(crate) use objects::{picture_bytes, picture_natural_size};

/// Insert Style Separator (Word's Ctrl+Alt+Enter): split the paragraph at the caret unless the
/// caret is at its end, then hide the mark of the paragraph the caret was in (`w:vanish` and
/// `w:specVanish`), so it is laid out on one line with the next paragraph. The caret ends at the
/// start of the paragraph after a split. One undo step.
fn style_separator(s: &mut Session, _: &Value) -> CmdResult {
    let at = s.sel.focus.clone();
    let at_end = s.doc.para_at(&at).map(|p| at.off >= p.len()).ok_or_else(|| CmdError::Failed("no paragraph at caret".into()))?;
    let next = if at_end { None } else { Some(split_para(s, &at)?) };
    let p = s.doc.para_mut(at.story, &at.path)?;
    p.mark.hidden = Some(true);
    p.mark.spec_vanish = Some(true);
    p.touch();
    if let Some(next) = next {
        s.sel = Selection::caret(next);
    }
    sel_result(s)
}

/// Insert a page break at the caret. At the end of a paragraph the caret moves on to a new
/// paragraph, which starts the next page (Word); otherwise it would stay after the break, drawn
/// on the page the break ends, and a second press would be needed to reach the new one. A table
/// cell takes no page break (layout leaves it a marker), so there the caret stays in the cell's
/// paragraph rather than gaining an empty one.
pub(super) fn page_break(s: &mut Session) -> CmdResult {
    type_text(s, "\u{000C}")?;
    let at = s.sel.focus.clone();
    if at.path.cell().is_none() && s.doc.para_at(&at).is_some_and(|p| at.off >= p.len()) {
        let at = split_para(s, &at)?;
        s.sel = Selection::caret(at);
    }
    sel_result(s)
}

/// Command specifications for the Insert ribbon tab and menu.
pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("insert.pageBreak", "Page Break", "Insert › Pages", |s, _| page_break(s)),
        CommandSpec::new("insert.blankPage", "Blank Page", "Insert › Pages", |s, _| {
            type_text(s, "\u{000C}")?;
            let at = s.sel.focus.clone();
            let at = split_para(s, &at)?;
            s.doc.insert_text(&at, "\u{000C}", &CharProps::default())?;
            s.sel = Selection::caret(at);
            sel_result(s)
        }),
        // Word's Insert Style Separator: the paragraph runs on into the next one when hidden
        // text isn't shown, so a heading can lead into body text on one line.
        CommandSpec::new("insert.styleSeparator", "Style Separator", "Home › Styles", style_separator).key("Mod+Alt+Enter"),
        CommandSpec::new("insert.coverPage", "Cover Page", "Insert › Pages", |s, v| {
            if v.get("entry").is_some() { cover_page_entry(s, v) } else { cover_page(s, v) }
        })
        .params(r#"{"title"?: string, "subtitle"?: string, "author"?: string, "entry"?: "name of a Cover Pages gallery building block"}"#),
        CommandSpec::new("insert.removeCoverPage", "Remove Current Cover Page", "Insert › Pages", remove_cover_page).params("{}"),
        CommandSpec::new("insert.table", "Table", "Insert › Tables", table)
            .params(r#"{"rows": n, "cols": n, "style"?: string, "autofit"?: "fixed"|"contents"|"window" (as table.autofit; omit for equal columns across the text width), "colWidth"?: pt (with "fixed"; 0 = Auto), "remember"?: bool (true: the Insert Table dialog opens with these next time; false forgets them)}"#),
        CommandSpec::new("insert.picture", "Pictures", "Insert › Illustrations", picture).params(r#"{"path"?: string, "data"?: base64, "width"?: pt, "alt"?: string}"#),
        CommandSpec::new("insert.icon", "Icons", "Insert › Illustrations", icon)
            .params(r#"{"id"?: string (omit to list the library), "color"?: "RRGGBB", "size"?: pt, "query"?: string, "category"?: string}"#),
        CommandSpec::new("insert.shape", "Shapes", "Insert › Illustrations", shape)
            .params(r#"{"kind": "rectangle|roundedRectangle|ellipse|triangle|rightTriangle|diamond|line|arrow|star|heart|hexagon|octagon|pentagon|decagon|parallelogram|trapezoid|plus|chevron|straightConnector|elbowConnector|curvedConnector", "width"?: pt, "height"?: pt, "fill"?: "RRGGBB", "stroke"?: "RRGGBB", "arrow"?: "none"|"start"|"end"|"both" (lines and connectors; glue a connector's ends with shape.connect)}"#),
        CommandSpec::new("insert.textBox", "Text Box", "Insert › Text", text_box)
            .params(r#"{"text"?: string, "width"?: pt, "height"?: pt, "preset"?: "simple" (Simple Text Box: 252 × 72 pt, floating, centred in the column, square wrap, its placeholder text selected), "entry"?: "name of a Text Boxes gallery building block (gallery txtBox), inserted with its own behaviour"}"#)
            .when(|s| {
                // As in Word: no text box inside a text box.
                matches!(s.sel.focus.story, StoryRef::Part(id) if s.doc.parts.get(&id).is_some_and(|p| p.kind == PartKind::TextBox))
                    .then_some("text boxes can't go inside a text box")
            }),
        CommandSpec::new("insert.link", "Link", "Insert › Links", link).key("Mod+K").params(
            r#"{"url": string} | {"email": string, "subject"?: string} | {"bookmark": name} | {"heading": block (see link.targets)} | {"top": true}, "text"?: string (Place in This Document: a bookmark, a heading or the top of the document), "screenTip"?: string (shown on hover instead of the address, at most 255 characters; "" clears it; absent keeps the selected link's)"#,
        ),
        CommandSpec::new("insert.editLink", "Edit Hyperlink", "Insert › Links", edit_link).params(
            r#"{"url": string} | {"email": string, "subject"?: string} | {"bookmark": name} | {"heading": block (see link.targets)} | {"top": true}, "text"?: string (empty shows the target; absent or unchanged keeps the link's text), "screenTip"?: string (as insert.link; absent keeps the link's) — changes the whole link at the caret or around the selection"#,
        ),
        CommandSpec::new("link.targets", "Link", "Insert › Links", link_targets).pure(),
        CommandSpec::new("insert.removeLink", "Remove Hyperlink", "Insert › Links", remove_link),
        CommandSpec::new("insert.bookmark", "Bookmark", "Insert › Links", bookmark).params(r#"{"name": string}"#).key("Mod+Shift+F5"),
        CommandSpec::new("insert.deleteBookmark", "Delete Bookmark", "Insert › Links", delete_bookmark).params(r#"{"name": string}"#),
        CommandSpec::new("insert.header", "Header", "Insert › Header & Footer", |s, v| header_footer(s, v, true)).params(r#"{"text"?: string, "preset"?: "blank|blankThree|title", "entry"?: "name of a Headers gallery building block"}"#),
        CommandSpec::new("insert.footer", "Footer", "Insert › Header & Footer", |s, v| header_footer(s, v, false)).params(r#"{"text"?: string, "preset"?: "blank|blankThree|pageNumber", "entry"?: "name of a Footers gallery building block"}"#),
        CommandSpec::new("insert.pageNumber", "Page Number", "Insert › Header & Footer", page_number).params(r#"{"position"?: "top|bottom|margins|current", "align"?: "left|center|right", "format"?: "x of y", "entry"?: "name of a document page-number building block (top: pgNumT, bottom: pgNumB, margins: pgNumMargins, current: pgNum)"}"#),
        CommandSpec::new("insert.removePageNumbers", "Remove Page Numbers", "Insert › Header & Footer", remove_page_numbers).params("{}"),
        // Pure: going into an existing header/footer changes nothing; one the page doesn't have yet
        // is made by the mutating `insert.createHeader`/`insert.createFooter` (undoable, refused in
        // a protected document).
        CommandSpec::new("insert.editHeader", "Edit Header", "Insert › Header & Footer › Header", |s, v| edit_hf(s, v, true))
            .params(r#"{"page"?: number (0-based: the header that page shows, created if it has none)}"#)
            .pure(),
        CommandSpec::new("insert.editFooter", "Edit Footer", "Insert › Header & Footer › Footer", |s, v| edit_hf(s, v, false))
            .params(r#"{"page"?: number (0-based: the footer that page shows, created if it has none)}"#)
            .pure(),
        CommandSpec::new("insert.createHeader", "Header", "Insert › Header & Footer", |s, v| create_hf(s, v, true))
            .params(r#"{"page"?: number (0-based; default: the caret's section)} — the header that page shows, created if it has none, with the caret in it"#),
        CommandSpec::new("insert.createFooter", "Footer", "Insert › Header & Footer", |s, v| create_hf(s, v, false))
            .params(r#"{"page"?: number (0-based; default: the caret's section)} — the footer that page shows, created if it has none, with the caret in it"#),
        CommandSpec::new("insert.closeHeader", "Close Header and Footer", "Header & Footer", |s, _| {
            // Back where the caret was in the body, as Word does, not on page 1.
            let back = s.hf_return.take().filter(|_| s.in_header_footer());
            if !new_empty_headers(s).is_empty() {
                // Its own undo step; a protected document keeps it, and the caret still leaves.
                let _ = s.run("insert.removeEmptyHeaders", &json!({}));
            }
            s.sel = back.unwrap_or_else(|| Selection::caret(s.doc.start_of(StoryRef::Body)));
            sel_result(s)
        })
        .pure(),
        CommandSpec::new("insert.alignmentTab", "Insert Alignment Tab", "Header & Footer › Position", alignment_tab)
            .params(r#"{"align"?: "left|center|right", "relativeTo"?: "margin|indent", "leader"?: "none|dot|hyphen|underscore|middleDot"}"#),
        CommandSpec::new("insert.removeEmptyHeaders", "Close Header and Footer", "Header & Footer", |s, _| {
            let ids = new_empty_headers(s);
            if strip_headers(&mut s.doc, &ids) {
                s.touch();
            }
            sel_result(s)
        }),
        CommandSpec::new("insert.removeHeader", "Remove Header", "Insert › Header & Footer › Header", |s, _| {
            s.doc.last_section.headers = Default::default();
            for path in s.doc.para_paths(StoryRef::Body) {
                if s.doc.para(StoryRef::Body, &path).is_some_and(|p| p.section.is_some())
                    && let Ok(p) = s.doc.para_mut(StoryRef::Body, &path)
                    && let Some(sec) = p.section.as_mut()
                {
                    sec.headers = Default::default();
                }
            }
            sel_result(s)
        }),
        CommandSpec::new("insert.removeFooter", "Remove Footer", "Insert › Header & Footer › Footer", |s, _| {
            s.doc.last_section.footers = Default::default();
            sel_result(s)
        }),
        CommandSpec::new("insert.dateTime", "Date & Time", "Insert › Text", date_time).params(r#"{"format"?: "M/d/yyyy", "update"?: bool, "language"?: "en-US|pt-BR"}"#),
        CommandSpec::new("insert.symbol", "Symbol", "Insert › Symbols", symbol).params(r#"{"char": string, "font"?: family (the symbol's own font)}"#),
        CommandSpec::new("insert.field", "Field", "Insert › Text › Quick Parts", field).key("Mod+F9").params(r#"{"instr": string, "result"?: string}"#),
        CommandSpec::new("insert.listNum", "Insert LISTNUM Field", "Insert › Text › Quick Parts", |s, _| {
            field(s, &json!({"instr": "LISTNUM"}))
        })
        .key(super::mac_or("", "Mod+Alt+L")),
        // Word's Alt+Shift+D / T / P (Control+Shift+… in Word for Mac): DATE, TIME and PAGE fields.
        CommandSpec::new("insert.dateField", "Insert Date Field", "Insert › Text › Quick Parts", |s, _| field(s, &json!({"instr": "DATE"})))
            .key(super::mac_or("Ctrl+Shift+D", "Alt+Shift+D")),
        CommandSpec::new("insert.timeField", "Insert Time Field", "Insert › Text › Quick Parts", |s, _| field(s, &json!({"instr": "TIME"})))
            .key(super::mac_or("Ctrl+Shift+T", "Alt+Shift+T")),
        CommandSpec::new("insert.pageField", "Insert Page Field", "Insert › Text › Quick Parts", |s, _| field(s, &json!({"instr": "PAGE"})))
            .key(super::mac_or("Ctrl+Shift+P", "Alt+Shift+P")),
        CommandSpec::new("insert.dropCap", "Drop Cap", "Insert › Text", drop_cap)
            .params(r#"{"position"?: "none"|"dropped"|"margin" (default dropped), "lines"?: 1..10 (default 3; 0 = none), "distance"?: pt from the text (0..1584, default 0), "font"?: family (omit for the text's font), "keep"?: bool (true: each selected paragraph that has a drop cap keeps its own lines, distance and font unless given here)}"#)
            .when(drop_cap_off),
        CommandSpec::new("insert.horizontalLine", "Horizontal Line", "Home › Paragraph › Borders", |s, _| {
            super::para::fmt(s, &|p| {
                p.borders = Some(wordcraft_doc::props::Borders { bottom: Some(wordcraft_doc::props::Border::single(1.5)), ..Default::default() })
            })
        }),
        CommandSpec::new("insert.textFromFile", "Text from File", "Insert › Text › Object", |s, v| {
            let path = p::req_str(v, "path")?;
            let mut doc = crate::io::open_path(std::path::Path::new(path)).map_err(CmdError::Failed)?;
            // A Range inserts only the text its bookmark marks in that file, as Word does. The
            // bookmark is looked up before the selection goes, so a bad name changes nothing.
            if let Some(range) = p::str(v, "range") {
                let name = range.trim();
                let found = doc.bookmarks().into_iter().find(|(n, _)| !name.is_empty() && n.eq_ignore_ascii_case(name));
                let Some((found, start)) = found else {
                    return Err(CmdError::Params(format!("no bookmark named `{name}` in the file")));
                };
                if p::bool(v, "link").unwrap_or(false) {
                    return insert_include_text(s, path, Some(name));
                }
                let (from, to) = bookmark_span(&doc, &found, &start);
                let piece = doc.copy_range(&from, &to);
                // The rest of the file stays as the source of styles, lists, pictures and notes.
                doc.body = piece.blocks.into_iter().map(Arc::new).collect();
            }
            // Insert as Link: the file goes in as an INCLUDETEXT field that F9 reads again.
            if p::bool(v, "link").unwrap_or(false) {
                return insert_include_text(s, path, None);
            }
            // The file's pictures, lists and styles come along (its own keys and ids mean nothing here).
            let mut frag = s.doc.adopt(doc);
            super::paste::unlink_sections(&mut frag.blocks);
            let at = delete_selection(s)?;
            super::outline::open_for_insert(s, &at, frag.blocks.len());
            let end = s.doc.insert_fragment(&at, &frag)?;
            s.sel = Selection::caret(end);
            sel_result(s)
        })
        .params(r#"{"path": string, "range"?: bookmark name (insert only that bookmark's text), "link"?: bool (default false; true: Insert as Link, an INCLUDETEXT field showing the file's text that F9 updates)}"#),
    ]
}

/// Text from File › Insert as Link: replace the selection with an `INCLUDETEXT "<path>" [<range>]
/// \* MERGEFORMAT` field whose result is what F9 gives it. The file has already been opened and
/// the range found, so this does not fail on them.
fn insert_include_text(s: &mut Session, path: &str, range: Option<&str>) -> CmdResult {
    // Field-code escaping: a backslash in a quoted argument is written twice.
    let mut instr = format!("INCLUDETEXT \"{}\"", path.replace('\\', "\\\\"));
    if let Some(name) = range {
        instr.push(' ');
        instr.push_str(name);
    }
    instr.push_str(" \\* MERGEFORMAT");
    let result = crate::cmd::references::include_text(s, &instr);
    let props = s.typing_props();
    let at = delete_selection(s)?;
    let end = s.doc.insert_object(
        &at,
        InlineObject::Field { instr, result, locked: false, dirty: false, code: false, form: String::new(), code_paras: None },
        &props,
    )?;
    s.sel = Selection::caret(end);
    sel_result(s)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cover_docprops;
#[cfg(test)]
mod tests_cover_page;
#[cfg(test)]
mod tests_page_margins;
#[cfg(test)]
mod tests_page_margins_layout;
#[cfg(test)]
mod tests_remove_page_numbers;
