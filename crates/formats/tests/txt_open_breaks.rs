//! Plain-text control characters on open, as Microsoft 365 Word reads them (measured 2026-12-05):
//! VT (0x0B) is a manual line break, FF (0x0C) a page break, 0x0E a column break; CR, LF and CRLF
//! end a paragraph.

use wordcraft_doc::para::{COLUMN_BREAK, LINE_BREAK, PAGE_BREAK};
use wordcraft_doc::{Block, Document, SectionProps};
use wordcraft_formats::txt::{TxtEncoding, import, import_with};

fn raw(d: &Document) -> Vec<String> {
    d.body.iter().filter_map(|b| if let Block::Para(p) = &**b { Some(p.text.clone()) } else { None }).collect()
}

#[test]
fn a_vertical_tab_opens_as_a_manual_line_break() {
    let d = import(b"one\x0btwo\r\nthree");
    assert_eq!(raw(&d), vec![format!("one{LINE_BREAK}two"), "three".to_string()]);
    let d = import(b"alpha\x0bbeta\x0bgamma");
    assert_eq!(raw(&d), vec![format!("alpha{LINE_BREAK}beta{LINE_BREAK}gamma")]);
    assert!(raw(&d).iter().all(|p| !p.contains('\u{000B}')), "no raw VT in the paragraph text");
}

#[test]
fn a_vertical_tab_in_a_chosen_encoding_is_a_manual_line_break_too() {
    let d = import_with(b"one\x0btwo", &TxtEncoding::Utf8, &SectionProps::default());
    assert_eq!(raw(&d), vec![format!("one{LINE_BREAK}two")]);
}

#[test]
fn form_feed_and_0x0e_stay_page_and_column_breaks() {
    assert_eq!(raw(&import(b"a\x0cb\r\nc")), vec![format!("a{PAGE_BREAK}b"), "c".to_string()]);
    assert_eq!(raw(&import(b"x\x0ey")), vec![format!("x{COLUMN_BREAK}y")]);
}
