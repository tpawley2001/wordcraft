//! The Click and Type style (`w:clickAndTypeStyle`, ECMA-376 Part 1 §17.15.1.18: the paragraph
//! style Click and Type gives the paragraphs it adds) is read into the settings and written back
//! once, in CT_Settings order: after `w:summaryLength`/`w:defaultTabStop`, before
//! `w:defaultTableStyle` and `w:evenAndOddHeaders`. The field is reached through the settings'
//! serde form (`clickAndTypeStyle`).

use serde_json::{Value, json};
use wordcraft_doc::Document;

fn settings_xml(d: &Document) -> String {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/settings.xml").unwrap(), &mut xml).unwrap();
    xml
}

fn get(d: &Document) -> Value {
    serde_json::to_value(&d.settings).unwrap().get("clickAndTypeStyle").cloned().unwrap_or(Value::Null)
}

fn set(d: &mut Document, v: Value) {
    let mut s = serde_json::to_value(&d.settings).unwrap();
    s["clickAndTypeStyle"] = v;
    d.settings = serde_json::from_value(s).unwrap();
}

#[test]
fn the_click_and_type_style_round_trips() {
    let mut d = Document::from_text("one");
    assert_eq!(get(&d), Value::Null);
    assert!(!settings_xml(&d).contains("clickAndTypeStyle"));
    set(&mut d, json!("BodyText"));
    let xml = settings_xml(&d);
    assert_eq!(xml.matches("<w:clickAndTypeStyle").count(), 1, "{xml}");
    assert!(xml.contains(r#"<w:clickAndTypeStyle w:val="BodyText"/>"#), "{xml}");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(get(&back), json!("BodyText"));
}

#[test]
fn it_is_written_in_ct_settings_order() {
    let mut d = Document::from_text("one");
    set(&mut d, json!("BodyText"));
    d.settings.even_odd_headers = true;
    let xml = settings_xml(&d);
    let at = |e: &str| xml.find(e).unwrap_or_else(|| panic!("{e} missing in {xml}"));
    assert!(at("<w:defaultTabStop") < at("<w:clickAndTypeStyle"));
    assert!(at("<w:clickAndTypeStyle") < at("<w:evenAndOddHeaders"));
}

#[test]
fn clearing_it_removes_the_element_an_opened_file_had() {
    let mut d = Document::from_text("one");
    set(&mut d, json!("BodyText"));
    let mut opened = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    set(&mut opened, Value::Null);
    assert!(!settings_xml(&opened).contains("clickAndTypeStyle"));
}
