//! Word 2003 XML save keeps legacy form fields' settings: the `w:ffData` of a field's begin
//! `w:fldChar` (ECMA-376 §17.16.17; the same element names in the WordML 2003 schema) (#7362).

use wordcraft_doc::Document;
use wordcraft_docx::{read_xml, write_wordml2003};

const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<w:wordDocument xmlns:w="http://schemas.microsoft.com/office/word/2003/wordml"><w:body><w:p>
<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="Text1"/><w:enabled/><w:calcOnExit w:val="off"/><w:helpText w:type="text" w:val="Help me"/><w:statusText w:type="text" w:val="Status"/><w:textInput><w:type w:val="number"/><w:default w:val="5"/><w:maxLength w:val="10"/><w:format w:val="0.00"/></w:textInput></w:ffData></w:fldChar></w:r>
<w:r><w:instrText> FORMTEXT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>5</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>
<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="Check1"/><w:enabled/><w:calcOnExit w:val="off"/><w:checkBox><w:size w:val="24"/><w:default w:val="on"/></w:checkBox></w:ffData></w:fldChar></w:r>
<w:r><w:instrText> FORMCHECKBOX </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>
<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="Drop1"/><w:enabled/><w:calcOnExit w:val="off"/><w:ddList><w:result w:val="1"/><w:listEntry w:val="A"/><w:listEntry w:val="B"/><w:listEntry w:val="C"/></w:ddList></w:ffData></w:fldChar></w:r>
<w:r><w:instrText> FORMDROPDOWN </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>B</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>
</w:p></w:body></w:wordDocument>"#;

fn written(doc: &Document) -> String {
    String::from_utf8(write_wordml2003(doc).expect("write")).expect("utf-8")
}

/// Every `<w:ffData>…</w:ffData>` block in `xml`, in order.
fn ff_blocks(xml: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(a) = rest.find("<w:ffData>") {
        let Some(len) = rest[a..].find("</w:ffData>") else { break };
        out.push(&rest[a..a + len + "</w:ffData>".len()]);
        rest = &rest[a + len..];
    }
    out
}

#[test]
fn text_field_settings_are_written() {
    let xml = written(&read_xml(SAMPLE.as_bytes()).expect("read"));
    let blocks = ff_blocks(&xml);
    let text = blocks.iter().find(|b| b.contains(r#"<w:name w:val="Text1"/>"#)).unwrap_or_else(|| panic!("no Text1 ffData in {xml}"));
    for needle in [
        "<w:enabled/>",
        r#"<w:calcOnExit w:val="off"/>"#,
        r#"<w:helpText w:type="text" w:val="Help me"/>"#,
        r#"<w:statusText w:type="text" w:val="Status"/>"#,
        r#"<w:type w:val="number"/>"#,
        r#"<w:default w:val="5"/>"#,
        r#"<w:maxLength w:val="10"/>"#,
        r#"<w:format w:val="0.00"/>"#,
    ] {
        assert!(text.contains(needle), "missing {needle} in {text}");
    }
    // It sits in the begin field character.
    let at = xml.find(r#"<w:name w:val="Text1"/>"#).unwrap();
    let begin = xml[..at].rfind("<w:fldChar").unwrap();
    assert!(xml[begin..at].contains(r#"w:fldCharType="begin""#), "{}", &xml[begin..at]);
}

#[test]
fn check_box_and_drop_down_settings_are_written() {
    let xml = written(&read_xml(SAMPLE.as_bytes()).expect("read"));
    let blocks = ff_blocks(&xml);
    let check = blocks.iter().find(|b| b.contains(r#"<w:name w:val="Check1"/>"#)).unwrap_or_else(|| panic!("no Check1 ffData in {xml}"));
    assert!(check.contains(r#"<w:size w:val="24"/>"#), "{check}");
    assert!(check.contains(r#"<w:default w:val="on"/>"#), "{check}");
    let drop = blocks.iter().find(|b| b.contains(r#"<w:name w:val="Drop1"/>"#)).unwrap_or_else(|| panic!("no Drop1 ffData in {xml}"));
    assert_eq!(drop.matches("<w:listEntry ").count(), 3, "{drop}");
    for v in ["A", "B", "C"] {
        assert!(drop.contains(&format!(r#"<w:listEntry w:val="{v}"/>"#)), "{drop}");
    }
    assert!(drop.contains(r#"<w:result w:val="1"/>"#), "{drop}");
}

#[test]
fn form_field_settings_survive_a_second_round_trip() {
    let first = written(&read_xml(SAMPLE.as_bytes()).expect("read"));
    let second = written(&read_xml(first.as_bytes()).expect("read back"));
    assert_eq!(ff_blocks(&first).len(), 3, "{first}");
    assert_eq!(ff_blocks(&first), ff_blocks(&second));
}

#[test]
fn a_document_without_form_fields_writes_no_ffdata() {
    assert!(!written(&Document::from_text("x")).contains("ffData"));
}
