//! File › Options › Advanced › Print, the rest of Word's section: Use draft quality, Print in
//! background, Allow fields containing tracked changes to update before printing (the before-print
//! field update skips fields holding tracked changes when it is off) and, for the document, Print
//! PostScript over text (`w:printPostScriptOverText`, ECMA-376 Part 1 §17.15.1.63; Word keeps it but
//! does not act on it when printing).

use std::io::Read;

use serde_json::{Value, json};
use wordcraft_doc::StoryRef;

use crate::Session;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn flat_opc(body: &str, settings: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<pkg:package xmlns:pkg="http://schemas.microsoft.com/office/2006/xmlPackage">
  <pkg:part pkg:name="/_rels/.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml">
    <pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/_rels/document.xml.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml">
    <pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/document.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml">
    <pkg:xmlData><w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/settings.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml">
    <pkg:xmlData><w:settings xmlns:w="{W}">{settings}</w:settings></pkg:xmlData>
  </pkg:part>
</pkg:package>"#
    )
}

fn open(body: &str, settings: &str) -> Session {
    Session::new(wordcraft_docx::read_xml(flat_opc(body, settings).as_bytes()).expect("flat OPC reads"))
}

fn run(s: &mut Session, cmd: &str, v: Value) -> Value {
    s.run(cmd, &v).unwrap_or_else(|e| panic!("{cmd} {v}: {e}"))
}

/// `Value: ` + `{ = 2+3 }` whose stored result is `9`; with `tracked` the whole field (code and
/// result) is a tracked insertion.
fn formula(tracked: bool) -> Session {
    let field = r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> = 2+3 </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>9</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#;
    let field = if tracked { format!(r#"<w:ins w:id="1" w:author="A" w:date="2026-01-01T00:00:00Z">{field}</w:ins>"#) } else { field.to_string() };
    open(&format!(r#"<w:p><w:r><w:t xml:space="preserve">Value: </w:t></w:r>{field}</w:p>"#), "")
}

fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

/// The settings `file.options` returns, read through a change that leaves them as they were.
fn options(s: &mut Session) -> Value {
    run(s, "file.options", json!({"overtype": false}))
}

#[test]
fn an_untracked_field_updates_with_skip_tracked() {
    let mut s = formula(false);
    run(&mut s, "references.updateFields", json!({"all": true, "keepPrompts": true, "skipTracked": true}));
    let text = body(&s);
    assert!(text.contains("Value: 5") && !text.contains('9'), "{text:?}");
}

#[test]
fn a_field_with_a_tracked_change_keeps_its_result_with_skip_tracked() {
    let mut s = formula(true);
    run(&mut s, "references.updateFields", json!({"all": true, "keepPrompts": true, "skipTracked": true}));
    let text = body(&s);
    assert!(text.contains("Value: 9") && !text.contains('5'), "{text:?}");
}

#[test]
fn a_field_with_a_tracked_change_updates_without_skip_tracked() {
    let mut s = formula(true);
    run(&mut s, "references.updateFields", json!({"all": true, "keepPrompts": true}));
    let text = body(&s);
    assert!(text.contains('5') && !text.contains('9'), "{text:?}");
}

#[test]
fn tracked_fields_option_defaults_on_and_is_kept() {
    let mut s = formula(false);
    assert_eq!(options(&mut s)["printTrackedFields"], json!(true));
    assert_eq!(run(&mut s, "file.options", json!({"printTrackedFields": false}))["printTrackedFields"], json!(false));
    assert_eq!(options(&mut s)["printTrackedFields"], json!(false));
    assert!(!s.prefs.print_tracked_fields);
}

#[test]
fn draft_quality_and_print_in_background_are_word_defaults_and_independent() {
    let mut s = formula(false);
    let o = options(&mut s);
    assert_eq!(o["printDraft"], json!(false));
    assert_eq!(o["printInBackground"], json!(true));
    let background = o["printBackground"].clone();
    let o = run(&mut s, "file.options", json!({"printDraft": true, "printInBackground": false}));
    assert_eq!(o["printDraft"], json!(true));
    assert_eq!(o["printInBackground"], json!(false));
    assert_eq!(o["printBackground"], background, "Print background colors and images is a different option");
    assert!(s.prefs.print_draft);
    assert!(!s.prefs.print_in_background);
}

#[test]
fn postscript_over_text_is_read_from_settings() {
    let p = "<w:p><w:r><w:t>x</w:t></w:r></w:p>";
    assert!(open(p, "<w:printPostScriptOverText/>").doc.settings.print_postscript_over_text);
    assert!(!open(p, r#"<w:printPostScriptOverText w:val="0"/>"#).doc.settings.print_postscript_over_text);
    assert!(!open(p, "").doc.settings.print_postscript_over_text);
}

fn settings_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/settings.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

#[test]
fn postscript_over_text_round_trips_in_schema_order() {
    let mut s = open("<w:p><w:r><w:t>x</w:t></w:r></w:p>", "");
    s.doc.settings.print_postscript_over_text = true;
    s.doc.settings.print_forms_data = true;
    let bytes = wordcraft_docx::write(&s.doc).unwrap();
    let xml = settings_xml(&bytes);
    let ps = xml.find("w:printPostScriptOverText").unwrap_or_else(|| panic!("not written: {xml}"));
    let forms = xml.find("w:printFormsData").unwrap_or_else(|| panic!("forms data not written: {xml}"));
    assert!(ps < forms, "CT_Settings order: printPostScriptOverText before printFormsData: {xml}");
    let back = wordcraft_docx::read(&bytes).unwrap();
    assert!(back.settings.print_postscript_over_text);

    let mut off = open("<w:p><w:r><w:t>x</w:t></w:r></w:p>", "");
    off.doc.settings.print_postscript_over_text = false;
    let xml = settings_xml(&wordcraft_docx::write(&off.doc).unwrap());
    assert!(!xml.contains("w:printPostScriptOverText"), "written only when on: {xml}");
}

#[test]
fn postscript_over_text_option_sets_the_document_and_dirties_it() {
    let mut s = open("<w:p><w:r><w:t>x</w:t></w:r></w:p>", "");
    assert_eq!(options(&mut s)["printPostScriptOverText"], json!(false));
    s.dirty = false;
    let o = run(&mut s, "file.options", json!({"printPostScriptOverText": true}));
    assert_eq!(o["printPostScriptOverText"], json!(true));
    assert!(s.doc.settings.print_postscript_over_text);
    assert!(s.dirty, "a document setting changed");
}
