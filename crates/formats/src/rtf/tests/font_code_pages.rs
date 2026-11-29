//! RTF 8-bit text (`\'hh`) takes the code page of the font it is set in, as Word reads it: a
//! `\fcharset0` entry names Windows-1252 even under another `\ansicpg`; a font chosen with `\f`
//! that names no charset uses the document's code page, not the default font's; `\plain` makes
//! the default font (and its code page) current again; `\cpg` wins over the charset. Expected
//! text measured in Microsoft 365 Word.

use super::*;

/// The plain text of the body's first paragraph.
fn text(rtf: &str) -> String {
    let d = import(rtf.as_bytes()).unwrap();
    d.body[0].as_para().unwrap().text.clone()
}

#[test]
fn ansi_charset_entry_reads_windows_1252_under_a_cyrillic_ansicpg() {
    assert_eq!(text(r"{\rtf1\ansi\ansicpg1251\deff0{\fonttbl{\f0\fcharset0 Arial;}}\'e8\par}"), "è");
}

#[test]
fn a_font_without_a_charset_uses_the_document_page_not_the_default_fonts() {
    let rtf = r"{\rtf1\ansi\ansicpg1252\deff1{\fonttbl{\f0 Arial;}{\f1\fcharset204 Arial CYR;}}\f0 caf\'e9 \plain \'c4\'e0 {\f0 x\plain\'e9}\'e9\par}";
    assert_eq!(text(rtf), "café Да xйй");
}

#[test]
fn plain_returns_to_the_default_fonts_page() {
    let rtf = r"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fcharset204 Arial CYR;}}\f1 \'c4\'e0 \plain caf\'e9\par}";
    assert_eq!(text(rtf), "Да café");
}

#[test]
fn fonts_without_a_charset_keep_the_ansicpg() {
    // Word uses its own computer's ANSI page for the middle run; `\ansicpg` stands in for it.
    let rtf = r"{\rtf1\ansi\ansicpg1251\deff0{\fonttbl{\f0\fcharset204 Arial;}{\f1 Arial;}}\'e8 \f1 \'e8 \plain \'e8\par}";
    assert_eq!(text(rtf), "и и и");
}

#[test]
fn an_explicit_cyrillic_charset_still_wins() {
    let rtf = r"{\rtf1\ansi\ansicpg1251\deff0{\fonttbl{\f0\fcharset0 Arial;}{\f1\fcharset204 Arial;}}\f1 \'e8\par}";
    assert_eq!(text(rtf), "и");
}

#[test]
fn cpg_wins_over_the_ansi_charset() {
    assert_eq!(text(r"{\rtf1\ansi\ansicpg1251\deff0{\fonttbl{\f0\fcharset0\cpg1251 Arial;}}\'e8\par}"), "и");
}
