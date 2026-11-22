//! Track formatting is the document's setting: `w:doNotTrackFormatting` (ECMA-376 Part 1 §17.15.1,
//! the CT_Settings child after `w:doNotTrackMoves`). Hand-written fixtures, no files produced by Word.
//! Read through serde JSON (`Settings::track_formatting` is `trackFormatting`).

use std::collections::BTreeMap;
use std::io::{Read, Write};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        assert!(out.insert(f.name().to_string(), b).is_none(), "duplicate part {}", f.name());
    }
    out
}

fn text(files: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8(files.get(name).unwrap_or_else(|| panic!("no {name} in {:?}", files.keys())).clone()).unwrap()
}

#[allow(dead_code)]
fn rels(list: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut s =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (id, ty, target) in list {
        s.push_str(&format!(r#"<Relationship Id="{id}" Type="{ty}" Target="{target}"/>"#));
    }
    s.push_str("</Relationships>");
    s.into_bytes()
}

/// A package: `body`, document relationships, root relationships after the main document's,
/// and extra parts.
fn package(body: &str, doc_rels: &[(&str, &str, &str)], root_rels: &[(&str, &str, &str)], extra: &[(&str, &str)]) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}" xmlns:r="{R_NS}" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:body>{body}</w:body></w:document>"#
    );
    let mut root = vec![("rIdMain", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument", "word/document.xml")];
    root.extend_from_slice(root_rels);
    let mut entries: Vec<(&str, Vec<u8>)> =
        vec![("_rels/.rels", rels(&root)), ("word/document.xml", doc.into_bytes()), ("word/_rels/document.xml.rels", rels(doc_rels))];
    for (p, c) in extra {
        entries.push((p, c.as_bytes().to_vec()));
    }
    zip(&entries)
}

fn save(doc: &wordcraft_doc::Document) -> BTreeMap<String, Vec<u8>> {
    unzip(&wordcraft_docx::write(doc).expect("write"))
}

const SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" mc:Ignorable="w14 w15"><w:zoom w:percent="120"/><w:removePersonalInformation/><w:removeDateAndTime/><w:proofState w:spelling="clean" w:grammar="clean"/><w:mailMerge><w:mainDocumentType w:val="formLetters"/><w:dataSource r:id="rId9"/></w:mailMerge><w:trackRevisions/><w:defaultTabStop w:val="708"/><w:hyphenationZone w:val="425"/><w:characterSpacingControl w:val="doNotCompress"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/><w:compatSetting w:name="overrideTableStyleFontSizeAndJustification" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/><w:compatSetting w:name="enableOpenTypeFeatures" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/></w:compat><w:docVars><w:docVar w:name="ClauseSet" w:val="B"/></w:docVars><w:rsids><w:rsidRoot w:val="00A1B2C3"/><w:rsid w:val="00A1B2C3"/></w:rsids><m:mathPr><m:mathFont m:val="Cambria Math"/><m:smallFrac m:val="0"/></m:mathPr><w:themeFontLang w:val="pl-PL"/><w:decimalSymbol w:val=","/><w:listSeparator w:val=";"/><w14:docId w14:val="1A2B3C4D"/></w:settings>"#;

fn with_settings(settings: &str) -> Vec<u8> {
    package("<w:p><w:r><w:t>Text</w:t></w:r></w:p>", &[("rId1", &format!("{REL}/settings"), "settings.xml")], &[], &[("word/settings.xml", settings)])
}

fn pos(s: &str, needle: &str) -> usize {
    s.find(needle).unwrap_or_else(|| panic!("{needle} missing from {s}"))
}

fn track_formatting(doc: &wordcraft_doc::Document) -> serde_json::Value {
    serde_json::to_value(&doc.settings).unwrap()["trackFormatting"].clone()
}

fn set_track_formatting(doc: &mut wordcraft_doc::Document, on: bool) {
    let mut v = serde_json::to_value(&doc.settings).unwrap();
    v["trackFormatting"] = serde_json::Value::Bool(on);
    doc.settings = serde_json::from_value(v).unwrap();
}

#[test]
fn do_not_track_formatting_is_read_written_once_in_place_and_dropped_when_back_on() {
    let original = SETTINGS.replace("<w:trackRevisions/>", "<w:trackRevisions/><w:doNotTrackMoves/><w:doNotTrackFormatting/>");
    let mut doc = wordcraft_docx::read(&with_settings(&original)).unwrap();
    assert_eq!(track_formatting(&doc), serde_json::json!(false));
    let s = text(&save(&doc), "word/settings.xml");
    assert_eq!(s.matches("<w:doNotTrackFormatting/>").count(), 1, "{s}");
    assert!(pos(&s, "<w:doNotTrackMoves/>") < pos(&s, "<w:doNotTrackFormatting/>"), "{s}");
    assert!(pos(&s, "<w:doNotTrackFormatting/>") < pos(&s, "<w:defaultTabStop"), "{s}");
    assert!(s.contains("ClauseSet"), "a merged part: {s}");
    set_track_formatting(&mut doc, true);
    let s = text(&save(&doc), "word/settings.xml");
    assert!(!s.contains("doNotTrackFormatting"), "{s}");
}

#[test]
fn do_not_track_formatting_false_keeps_tracking_on() {
    let off = SETTINGS.replace("<w:trackRevisions/>", r#"<w:trackRevisions/><w:doNotTrackFormatting w:val="false"/>"#);
    assert_eq!(track_formatting(&wordcraft_docx::read(&with_settings(&off)).unwrap()), serde_json::json!(true));
    let zero = SETTINGS.replace("<w:trackRevisions/>", r#"<w:trackRevisions/><w:doNotTrackFormatting w:val="0"/>"#);
    assert_eq!(track_formatting(&wordcraft_docx::read(&with_settings(&zero)).unwrap()), serde_json::json!(true));
}

#[test]
fn a_new_document_tracks_formatting_and_writes_the_element_only_when_off() {
    let mut doc = wordcraft_doc::Document::new();
    assert_eq!(track_formatting(&doc), serde_json::json!(true));
    assert!(!text(&save(&doc), "word/settings.xml").contains("doNotTrackFormatting"));
    set_track_formatting(&mut doc, false);
    let s = text(&save(&doc), "word/settings.xml");
    assert_eq!(s.matches("<w:doNotTrackFormatting/>").count(), 1, "{s}");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
    assert_eq!(track_formatting(&back), serde_json::json!(false));
    // A serde document saved before the setting existed keeps tracking formatting.
    let old: wordcraft_doc::Settings = serde_json::from_value(serde_json::json!({"trackChanges": true})).unwrap();
    assert_eq!(serde_json::to_value(&old).unwrap()["trackFormatting"], serde_json::json!(true));
}
