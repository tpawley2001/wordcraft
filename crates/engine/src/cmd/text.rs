//! Typing and deleting.

use serde_json::Value;
use wordcraft_doc::para::{COLUMN_BREAK, NB_HYPHEN, NBSP, OBJ, PAGE_BREAK, SOFT_HYPHEN};
use wordcraft_doc::props::{Border, BorderStyle, NumRef};
use wordcraft_doc::{Block, ListKind, Path, Pos, StoryRef, Table};

use super::{delete_selection, delete_selection_effect, non_mac, sel_result, split_para, type_text, type_text_effect};
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

mod accent;
mod autoformat;
mod autoformat_now;
mod delete;
mod enter_tab;
mod unicode;

pub use accent::{Accent, accent_for_shortcut};
use autoformat::insert;
pub(crate) use autoformat::smart_quote;
use autoformat_now::autoformat_now;
use delete::{backspace, delete, delete_sentence_back, delete_word_back, delete_word_fwd};
pub use enter_tab::MAX_TYPED_PARAGRAPHS;
pub(crate) use enter_tab::append_paragraphs;
use enter_tab::{back_tab, new_paragraph, tab};
pub use unicode::{alt_code_char, oem_code_page, system_code_pages, system_oem_code_page, windows_code_pages};
use unicode::{ins_char, insert_code, toggle_unicode};

/// The text-entry commands: typing, Enter, breaks, Tab, deleting and typed symbols.
pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("text.insert", "Type Text", "Editing", insert).params(r#"{"text": string, "raw"?: bool, "paragraphs"?: bool} (paragraphs: each line a paragraph, one undo step, at most 10000 lines)"#),
        CommandSpec::new("text.newParagraph", "New Paragraph", "Editing", new_paragraph).key("Enter"),
        CommandSpec::new("text.lineBreak", "Line Break", "Editing", |s, _| insert_break(s, '\n')).key("Shift+Enter"),
        CommandSpec::new("text.pageBreak", "Page Break", "Insert › Pages", |s, _| insert_break(s, PAGE_BREAK)).key("Mod+Enter"),
        CommandSpec::new("text.columnBreak", "Column Break", "Layout › Breaks", column_break).key("Mod+Shift+Enter"),
        CommandSpec::new("text.tab", "Tab", "Editing", tab).key("Tab"),
        CommandSpec::new("text.backTab", "Shift+Tab", "Editing", back_tab).key("Shift+Tab"),
        // A tab character even in a table cell, where Tab moves to the next cell (#3137); ⌥Tab on macOS.
        CommandSpec::new("text.insertTab", "Tab Character", "Editing", |s, _| ins_char(s, '\t'))
            .key(if cfg!(target_os = "macos") { "Alt+Tab" } else { "Mod+Tab" }),
        CommandSpec::new("text.backspace", "Backspace", "Editing", backspace).key("Backspace"),
        CommandSpec::new("text.delete", "Delete", "Editing", delete).key("Delete"),
        CommandSpec::new("text.deleteWordBack", "Delete Previous Word", "Editing", delete_word_back).key("Mod+Backspace / Alt+Backspace"),
        CommandSpec::new("text.deleteSentenceBack", "Delete Previous Sentence", "Editing", delete_sentence_back).key("Mod+Shift+Backspace"),
        CommandSpec::new("text.deleteWordForward", "Delete Next Word", "Editing", delete_word_fwd).key("Mod+Delete / Alt+Delete"),
        CommandSpec::new("text.nbsp", "Nonbreaking Space", "Insert › Symbols", |s, _| ins_char(s, NBSP)).key("Mod+Shift+Space"),
        CommandSpec::new("text.nbHyphen", "Nonbreaking Hyphen", "Insert › Symbols", |s, _| ins_char(s, NB_HYPHEN)).key("Mod+Shift+-"),
        CommandSpec::new("text.optionalHyphen", "Optional Hyphen", "Insert › Symbols", |s, _| ins_char(s, SOFT_HYPHEN)).key("Mod+-"),
        // Alt+X on Windows and Linux; macOS has no default (Option+X types a character there).
        CommandSpec::new("text.toggleUnicode", "Toggle Unicode Character", "Editing", toggle_unicode).key(if cfg!(target_os = "macos") {
            ""
        } else {
            "Alt+X"
        }),
        // Alt+numpad codes: the shell collects the keypad digits while Alt is held (#961).
        CommandSpec::new("text.typeCode", "Type Character Code", "Editing", insert_code)
            .params(r#"{"code": string (decimal digits as typed on the keypad, e.g. "0233"), "ansi"?: 874 | 1250–1258 (the leading-0 code page, default 1252), "oem"?: 437 | 737 | 850 | 852 | 857 | 866 (default from the locale)}"#),
        // Format › AutoFormat › AutoFormat now: Alt+Ctrl+K in Word for Windows; none on macOS.
        CommandSpec::new("format.autoFormatNow", "AutoFormat Now", "Format", autoformat_now).key(non_mac("Ctrl+Alt+K")),
        CommandSpec::new("text.emDash", "Em Dash", "Insert › Symbols", |s, _| ins_char(s, '—')).key("Mod+Alt+-"),
        // On macOS Option+G / R / 2 / ; type these directly, so Word for Mac has no Cmd shortcut.
        CommandSpec::new("text.copyright", "Copyright Sign", "Insert › Symbols", |s, _| ins_char(s, '©')).key(non_mac("Mod+Alt+C")),
        CommandSpec::new("text.registered", "Registered Sign", "Insert › Symbols", |s, _| ins_char(s, '®')).key(non_mac("Mod+Alt+R")),
        CommandSpec::new("text.trademark", "Trademark Sign", "Insert › Symbols", |s, _| ins_char(s, '™')).key(non_mac("Mod+Alt+T")),
        CommandSpec::new("text.ellipsis", "Ellipsis", "Insert › Symbols", |s, _| ins_char(s, '…')).key(non_mac("Mod+Alt+.")),
        // Word's dead-key accents: the shortcut inserts nothing and the next typed letter comes
        // out composed. On macOS Option+key types the accent itself, so Word for Mac has no key.
        CommandSpec::new("text.composeAccent", "Compose Accent", "Editing › Keyboard", accent::compose_accent)
            .params(r#"{"accent": "acute|grave|circumflex|tilde|diaeresis|ring|ligature|cedilla|stroke"}"#)
            .key(non_mac("Mod+' / Mod+` / Mod+Shift+6 / Mod+Shift+` / Mod+Shift+; / Mod+Shift+2 / Mod+Shift+7 / Mod+, / Mod+/"))
            .pure(),
        CommandSpec::new("text.invertedQuestion", "Inverted Question Mark", "Insert › Symbols", |s, _| ins_char(s, '¿'))
            .key(non_mac("Mod+Alt+Shift+/")),
        CommandSpec::new("text.invertedExclamation", "Inverted Exclamation Mark", "Insert › Symbols", |s, _| ins_char(s, '¡'))
            .key(non_mac("Mod+Alt+Shift+1")),
    ]
}

/// Ctrl+Shift+Enter: a column break, but in a table cell Word splits the table there (in its
/// first row it adds an empty paragraph above the table), as Table Layout › Split Table does.
fn column_break(s: &mut Session, v: &Value) -> CmdResult {
    if s.sel.focus.path.cell().is_some() {
        return crate::cmd::table::split_table(s, v);
    }
    insert_break(s, COLUMN_BREAK)
}

/// Breaks precede a selected drawing instead of replacing it, and keep it selected (#4126).
fn insert_break(s: &mut Session, c: char) -> CmdResult {
    // A page break at a paragraph's end also moves the caret to the new page (`insert::page_break`).
    let ins = |s: &mut Session| if c == PAGE_BREAK { super::insert::page_break(s) } else { ins_char(s, c) };
    let Some(at) = super::objects::object_selection(s).map(|(p, _)| p) else { return ins(s) };
    // What follows the picture is never split, so its distance from its paragraph's end stays.
    let Some(tail) = s.doc.para_at(&at).map(|p| p.len().saturating_sub(at.off)) else { return ins(s) };
    s.sel = Selection::caret(at);
    ins(s)?;
    // The caret ends in the picture's paragraph (a page break gives it a paragraph of its own,
    // so the picture starts the next one). Content controls can move insertion before their start
    // marker; counting from the end follows the picture, so it, not that marker, stays selected.
    let at = s.sel.focus.clone();
    let Some(off) = s.doc.para_at(&at).and_then(|p| p.len().checked_sub(tail)) else { return sel_result(s) };
    let at = Pos { off, ..at };
    if s.doc.para_at(&at).and_then(|p| p.object_at(at.off)).is_some_and(|o| o.is_drawing()) {
        s.sel = Selection { anchor: at.clone(), focus: Pos { off: at.off.saturating_add(OBJ.len_utf8()), ..at } };
    }
    sel_result(s)
}
