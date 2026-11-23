//! Page Setup › Multiple pages in `word/settings.xml` (ECMA-376 Part 1 §17.15.1): `w:printTwoOnOne`
//! (2 pages per sheet), `w:bookFoldPrinting` / `w:bookFoldRevPrinting` (Book fold) and
//! `w:bookFoldPrintingSheets` (Sheets per booklet) are read and written back exactly once, in
//! CT_Settings order (`w:bookFoldRevPrinting`, `w:bookFoldPrinting`, `w:bookFoldPrintingSheets` after
//! `w:defaultTabStop`; `w:printTwoOnOne` after them).

use std::io::{Cursor, Read, Write};
use wordcraft_doc::Document;

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

/// A WordCraft-written .docx whose settings get `extra` inserted right after `<w:settings ...>`.
fn docx_with_settings(extra: &str) -> Vec<u8> {
    let bytes = wordcraft_docx::write(&Document::from_text("one")).unwrap();
    let mut zin = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if name == "word/settings.xml" {
            let s = String::from_utf8(data).unwrap();
            let at = s.find("<w:settings").unwrap();
            let end = at + s[at..].find('>').unwrap() + 1;
            data = format!("{}{}{}", &s[..end], extra, &s[end..]).into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn resaved_settings(extra: &str) -> String {
    let d = wordcraft_docx::read(&docx_with_settings(extra)).unwrap();
    part(&wordcraft_docx::write(&d).unwrap(), "word/settings.xml")
}

fn pos(xml: &str, tag: &str) -> usize {
    xml.find(tag).unwrap_or_else(|| panic!("{tag} missing: {xml}"))
}

#[test]
fn two_pages_per_sheet_round_trips_once() {
    let xml = resaved_settings("<w:printTwoOnOne/>");
    assert_eq!(xml.matches("<w:printTwoOnOne").count(), 1, "{xml}");
    assert!(!xml.contains("bookFold"), "{xml}");
}

#[test]
fn book_fold_and_sheets_per_booklet_round_trip_once_in_order() {
    let xml = resaved_settings(r#"<w:bookFoldPrinting/><w:bookFoldPrintingSheets w:val="4"/>"#);
    assert_eq!(xml.matches("<w:bookFoldPrinting/>").count() + xml.matches(r#"<w:bookFoldPrinting w:val="1"/>"#).count(), 1, "{xml}");
    assert_eq!(xml.matches("<w:bookFoldPrintingSheets").count(), 1, "{xml}");
    assert!(xml.contains(r#"<w:bookFoldPrintingSheets w:val="4"/>"#), "{xml}");
    assert!(!xml.contains("printTwoOnOne"), "{xml}");
    assert!(pos(&xml, "<w:bookFoldPrinting") < pos(&xml, "<w:bookFoldPrintingSheets"), "{xml}");
    assert!(pos(&xml, "<w:defaultTabStop") < pos(&xml, "<w:bookFoldPrinting"), "{xml}");
}

#[test]
fn reverse_book_fold_round_trips_once() {
    let xml = resaved_settings("<w:bookFoldRevPrinting/>");
    assert_eq!(xml.matches("<w:bookFoldRevPrinting").count(), 1, "{xml}");
    assert!(pos(&xml, "<w:defaultTabStop") < pos(&xml, "<w:bookFoldRevPrinting"), "{xml}");
}

#[test]
fn turned_off_book_fold_is_not_written() {
    let xml = resaved_settings(r#"<w:bookFoldPrinting w:val="0"/><w:printTwoOnOne w:val="false"/>"#);
    assert!(!xml.contains("<w:bookFoldPrinting/>") && !xml.contains(r#"<w:bookFoldPrinting w:val="1""#), "{xml}");
    assert!(!xml.contains("<w:printTwoOnOne/>") && !xml.contains(r#"<w:printTwoOnOne w:val="1""#), "{xml}");
}

#[test]
fn odd_sheet_counts_open_without_failing() {
    for v in ["0", "-3", "99999", "x"] {
        let bytes = docx_with_settings(&format!(r#"<w:bookFoldPrinting/><w:bookFoldPrintingSheets w:val="{v}"/>"#));
        let d = wordcraft_docx::read(&bytes).unwrap();
        wordcraft_docx::write(&d).unwrap();
    }
}
