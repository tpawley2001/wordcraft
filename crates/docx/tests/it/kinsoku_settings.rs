//! The document's kinsoku settings (`w:strictFirstAndLastChars`, ECMA-376 Part 1 §17.15.1.82;
//! `w:noLineBreaksAfter` and `w:noLineBreaksBefore`, §17.15.1.58/59, each with `w:lang` and the
//! characters in `w:val`) are read into `Settings::kinsoku` and written back once each, in their
//! CT_Settings place, with the languages in the same order. Synthetic fixtures written for these
//! tests.
use std::io::{Cursor, Read, Write};

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const RT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const KINSOKU: &str = r#"<w:strictFirstAndLastChars/><w:noLineBreaksAfter w:lang="ja-JP" w:val="$([「"/><w:noLineBreaksAfter w:lang="zh-CN" w:val="([{"/><w:noLineBreaksBefore w:lang="ja-JP" w:val="!%)、っー"/><w:noLineBreaksBefore w:lang="zh-CN" w:val="!),.。"/>"#;

/// A package whose settings part holds `settings` (with an rsid table the model doesn't own, so
/// the writer merges into the original part).
fn fixture(settings: &str) -> Vec<u8> {
    let root_rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RT}officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let doc_rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RT}settings" Target="settings.xml"/></Relationships>"#
    );
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in [
        ("_rels/.rels", root_rels),
        ("word/document.xml", format!(r#"<w:document {W_NS}><w:body><w:p><w:r><w:t>Body</w:t></w:r></w:p></w:body></w:document>"#)),
        ("word/_rels/document.xml.rels", doc_rels),
        ("word/settings.xml", format!(r#"<w:settings {W_NS}>{settings}<w:rsids><w:rsidRoot w:val="00112233"/></w:rsids></w:settings>"#)),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn settings_xml(d: &wordcraft_doc::Document) -> String {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/settings.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn custom(lang: &str, no_start: &str, no_end: &str) -> wordcraft_doc::KinsokuCustom {
    wordcraft_doc::KinsokuCustom { lang: lang.into(), no_start: Some(no_start.into()), no_end: Some(no_end.into()) }
}

#[test]
fn the_kinsoku_settings_are_read() {
    let d = wordcraft_docx::read(&fixture(&format!(r#"<w:defaultTabStop w:val="720"/>{KINSOKU}"#))).unwrap();
    let k = &d.settings.kinsoku;
    assert!(k.strict);
    assert_eq!(k.custom, [custom("ja-JP", "!%)、っー", "$([「"), custom("zh-CN", "!),.。", "([{")]);
}

#[test]
fn the_kinsoku_settings_round_trip_once_each_in_order() {
    // Merged into the original part, and generated from the model alone.
    let opened = wordcraft_docx::read(&fixture(&format!(r#"<w:defaultTabStop w:val="720"/>{KINSOKU}"#))).unwrap();
    let mut fresh = wordcraft_doc::Document::from_text("x");
    fresh.settings.kinsoku = opened.settings.kinsoku.clone();
    for d in [&opened, &fresh] {
        let xml = settings_xml(d);
        assert_eq!(xml.matches(KINSOKU).count(), 1, "{xml}");
        for e in ["<w:strictFirstAndLastChars", "<w:noLineBreaksAfter w:lang=\"ja-JP\"", "<w:noLineBreaksBefore w:lang=\"zh-CN\""] {
            assert_eq!(xml.matches(e).count(), 1, "{e} once: {xml}");
        }
        // CT_Settings order: after w:characterSpacingControl, before w:compat.
        let at = |e: &str| xml.find(e).unwrap_or_else(|| panic!("{e} missing in {xml}"));
        assert!(at("<w:characterSpacingControl") < at("<w:strictFirstAndLastChars"), "{xml}");
        assert!(at("<w:noLineBreaksBefore") < at("<w:compat"), "{xml}");
        let back = wordcraft_docx::read(&wordcraft_docx::write(d).unwrap()).unwrap();
        assert_eq!(back.settings.kinsoku, opened.settings.kinsoku);
    }
}

#[test]
fn turning_the_settings_off_removes_them() {
    let mut d = wordcraft_docx::read(&fixture(&format!(r#"<w:defaultTabStop w:val="720"/>{KINSOKU}"#))).unwrap();
    d.settings.kinsoku = Default::default();
    let xml = settings_xml(&d);
    for e in ["strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore"] {
        assert!(!xml.contains(e), "{e}: {xml}");
    }
}

#[test]
fn a_file_without_them_writes_none() {
    for d in [wordcraft_doc::Document::from_text("x"), wordcraft_docx::read(&fixture(r#"<w:defaultTabStop w:val="720"/>"#)).unwrap()] {
        assert!(d.settings.kinsoku.is_default());
        let xml = settings_xml(&d);
        for e in ["strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore"] {
            assert!(!xml.contains(e), "{e}: {xml}");
        }
    }
}
