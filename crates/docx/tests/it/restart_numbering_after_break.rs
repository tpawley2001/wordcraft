//! A list set to restart after a section break (`w15:restartNumberingAfterBreak` on
//! `w:abstractNum`, [MS-DOCX] 2.2.10 and 2.5.2.1, Word 2013 and later) keeps the setting on save
//! (#7382). Word restarts such a list in every new section (1. 2. / 1. 2.); without the setting it
//! continues (1. 2. / 3. 4.), measured in Microsoft 365 Word. Synthetic fixtures written for these
//! tests.
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use crate::fixtures;

const NUM_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="w15""#;

fn unzip(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut parts = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut s = String::new();
        if f.read_to_string(&mut s).is_ok() {
            parts.insert(f.name().to_string(), s);
        }
    }
    parts
}

fn item(text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

/// Two items, a next-page section break, two more items of the same list; `attr` goes on the
/// `w:abstractNum` start tag.
fn package(attr: &str) -> Vec<u8> {
    let body = format!("{}{}<w:p><w:pPr><w:sectPr/></w:pPr></w:p>{}{}<w:sectPr/>", item("a"), item("b"), item("c"), item("d"));
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering {NUM_NS}><w:abstractNum w:abstractNumId="0"{attr}><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    fixtures::docx(&body, &[("rId1", "numbering", "numbering.xml")], &[("word/numbering.xml", &numbering)])
}

/// The saved numbering part after reading `attr`'s package and writing it again.
fn saved_numbering(attr: &str) -> String {
    let doc = wordcraft_docx::read(&package(attr)).unwrap();
    assert_eq!(doc.numbering.abstracts.len(), 1, "fixture has one abstract list");
    unzip(&wordcraft_docx::write(&doc).unwrap()).remove("word/numbering.xml").expect("numbering part saved")
}

/// The start tag of the first saved `w:abstractNum`.
fn abstract_tag(xml: &str) -> &str {
    let start = xml.find("<w:abstractNum ").expect("an abstractNum is saved");
    let end = start + xml[start..].find('>').unwrap();
    &xml[start..=end]
}

#[test]
fn restart_after_break_is_kept_on_save() {
    let xml = saved_numbering(r#" w15:restartNumberingAfterBreak="1""#);
    let tag = abstract_tag(&xml);
    assert!(tag.contains(r#"w15:restartNumberingAfterBreak="1""#), "{tag}");
}

#[test]
fn on_off_spellings_of_the_setting_are_read() {
    // ST_OnOff (ECMA-376 Part 1 §22.9.2.7): true/on are on, false/off/0 are off.
    for (value, on) in [("true", true), ("on", true), ("1", true), ("0", false), ("false", false), ("off", false)] {
        let xml = saved_numbering(&format!(r#" w15:restartNumberingAfterBreak="{value}""#));
        let tag = abstract_tag(&xml);
        assert_eq!(tag.contains(r#"w15:restartNumberingAfterBreak="1""#), on, "{value}: {tag}");
        assert!(!tag.contains(r#"restartNumberingAfterBreak="0""#), "off is written as no attribute: {tag}");
    }
}

#[test]
fn a_list_without_the_setting_saves_without_it() {
    let xml = saved_numbering("");
    assert!(!xml.contains("restartNumberingAfterBreak"), "{}", abstract_tag(&xml));
}

#[test]
fn the_saved_part_marks_w15_ignorable() {
    // [MS-DOCX] 2.2.10: the w15 prefix must be listed in mc:Ignorable so ISO 29500 readers skip it.
    let xml = saved_numbering(r#" w15:restartNumberingAfterBreak="1""#);
    let root_end = xml.find("<w:numbering").map(|s| s + xml[s..].find('>').unwrap()).unwrap();
    let root = &xml[..=root_end];
    let ignorable = root.split("mc:Ignorable=\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("");
    assert!(ignorable.split_whitespace().any(|p| p == "w15"), "{root}");
    assert!(root.contains(r#"xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml""#), "{root}");
}
