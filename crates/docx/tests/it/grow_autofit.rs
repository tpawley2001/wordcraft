//! `w:growAutofit` ("allow tables to extend into margins", a legacy `w:compat` option) is read
//! into `Settings::grow_autofit` and written back once, also when the rest of the file's
//! `w:compat` is kept as it was.

use std::io::{Read, Write};
use wordcraft_doc::Document;

fn settings_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/settings.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

/// `d` written, with its settings part replaced by one whose `w:compat` holds `compat`.
fn with_compat(d: &Document, compat: &str) -> Vec<u8> {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if name == "word/settings.xml" {
            data = format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:compat>{compat}<w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="11"/></w:compat></w:settings>"#
            )
            .into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn grow_autofit_round_trips() {
    let mut d = Document::new();
    assert!(!settings_xml(&wordcraft_docx::write(&d).unwrap()).contains("growAutofit"));
    d.settings.grow_autofit = true;
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert!(back.settings.grow_autofit);
    assert_eq!(settings_xml(&wordcraft_docx::write(&back).unwrap()).matches("<w:growAutofit").count(), 1);
}

#[test]
fn on_off_values_are_honoured() {
    let d = Document::new();
    for (el, on) in [("<w:growAutofit/>", true), (r#"<w:growAutofit w:val="1"/>"#, true), (r#"<w:growAutofit w:val="false"/>"#, false), ("", false)] {
        let doc = wordcraft_docx::read(&with_compat(&d, el)).unwrap();
        assert_eq!(doc.settings.grow_autofit, on, "{el}");
    }
}

#[test]
fn a_kept_compat_block_holds_the_element_once() {
    // `w:doNotSnapToGridInCell` isn't in the model, so the original `w:compat` is kept and merged.
    let file = with_compat(&Document::new(), "<w:doNotSnapToGridInCell/><w:growAutofit/>");
    let mut doc = wordcraft_docx::read(&file).unwrap();
    assert!(doc.settings.grow_autofit);
    let xml = settings_xml(&wordcraft_docx::write(&doc).unwrap());
    assert_eq!(xml.matches("<w:growAutofit").count(), 1, "{xml}");
    assert!(xml.contains("<w:doNotSnapToGridInCell/>"), "{xml}");
    doc.settings.grow_autofit = false;
    let xml = settings_xml(&wordcraft_docx::write(&doc).unwrap());
    assert!(!xml.contains("growAutofit"), "turned off in the model: {xml}");
}
