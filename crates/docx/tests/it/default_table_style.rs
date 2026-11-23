//! The document's default table style (`w:defaultTableStyle`, ECMA-376 Part 1 §17.15.1.24: the
//! style id Insert Table gives new tables) is read into the settings and written back, once, after
//! `w:clickAndTypeStyle` and before `w:evenAndOddHeaders` (CT_Settings order, §17.15.1.78).
//! The field is reached through the settings' serde form (`defaultTableStyle`).

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::{Document, Style, StyleKind};

fn settings_xml(d: &Document) -> String {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/settings.xml").unwrap(), &mut xml).unwrap();
    xml
}

fn get(d: &Document) -> Value {
    serde_json::to_value(&d.settings).unwrap().get("defaultTableStyle").cloned().unwrap_or(Value::Null)
}

fn set(d: &mut Document, v: Value) {
    let mut s = serde_json::to_value(&d.settings).unwrap();
    s["defaultTableStyle"] = v;
    d.settings = serde_json::from_value(s).unwrap();
}

fn with_style() -> Document {
    let mut d = Document::from_text("one");
    Arc::make_mut(&mut d.styles).upsert(Style { id: "MyStyle".into(), name: "My Style".into(), kind: StyleKind::Table, ..Default::default() });
    d
}

/// The same package with `word/settings.xml` replaced.
fn with_settings(d: &Document, xml: &str) -> Vec<u8> {
    let src = wordcraft_docx::write(d).unwrap();
    let mut zin = zip::ZipArchive::new(std::io::Cursor::new(src)).unwrap();
    let mut bytes = Vec::new();
    {
        let mut zout = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        for i in 0..zin.len() {
            let mut f = zin.by_index(i).unwrap();
            let name = f.name().to_string();
            let mut data = Vec::new();
            std::io::Read::read_to_end(&mut f, &mut data).unwrap();
            zout.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
            let data = if name == "word/settings.xml" { xml.as_bytes().to_vec() } else { data };
            std::io::Write::write_all(&mut zout, &data).unwrap();
        }
        zout.finish().unwrap();
    }
    bytes
}

#[test]
fn the_default_table_style_round_trips() {
    let mut d = with_style();
    assert_eq!(get(&d), Value::Null, "a new document has none");
    assert!(!settings_xml(&d).contains("defaultTableStyle"));
    set(&mut d, json!("MyStyle"));
    let xml = settings_xml(&d);
    assert_eq!(xml.matches("<w:defaultTableStyle").count(), 1, "{xml}");
    assert!(xml.contains(r#"<w:defaultTableStyle w:val="MyStyle"/>"#), "{xml}");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(get(&back), json!("MyStyle"));
}

#[test]
fn it_is_written_in_ct_settings_order() {
    let mut d = with_style();
    set(&mut d, json!("MyStyle"));
    d.settings.even_odd_headers = true;
    let xml = settings_xml(&d);
    let at = |e: &str| xml.find(e).unwrap_or_else(|| panic!("{e} missing in {xml}"));
    assert!(at("<w:defaultTableStyle") < at("<w:evenAndOddHeaders"));
    assert!(at("<w:defaultTabStop") < at("<w:defaultTableStyle"));
}

#[test]
fn a_file_s_default_is_read_and_an_empty_one_ignored() {
    let mut d = with_style();
    set(&mut d, json!("MyStyle"));
    let xml = settings_xml(&d);
    assert_eq!(get(&wordcraft_docx::read(&with_settings(&d, &xml)).unwrap()), json!("MyStyle"));
    let empty = xml.replace(r#"<w:defaultTableStyle w:val="MyStyle"/>"#, r#"<w:defaultTableStyle w:val=""/>"#);
    assert_ne!(empty, xml);
    assert_eq!(get(&wordcraft_docx::read(&with_settings(&d, &empty)).unwrap()), Value::Null);
}

/// Clearing the default removes the element a file brought (the model owns it, not the passthrough).
#[test]
fn clearing_the_default_removes_the_file_s_element() {
    let mut d = with_style();
    set(&mut d, json!("MyStyle"));
    let opened = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    let mut cleared = opened.clone();
    set(&mut cleared, Value::Null);
    assert!(!settings_xml(&cleared).contains("defaultTableStyle"));
    assert!(settings_xml(&opened).contains(r#"<w:defaultTableStyle w:val="MyStyle"/>"#));
}
