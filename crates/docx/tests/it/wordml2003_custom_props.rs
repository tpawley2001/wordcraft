//! Word 2003 XML custom document properties (`o:CustomDocumentProperties`, Office 2003 XML
//! Reference Schemas): read into `Document::custom_props` and written back (#7361).

use wordcraft_doc::{CustomProp, Document};
use wordcraft_docx::{read_xml, write_wordml2003};

const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<w:wordDocument xmlns:w="http://schemas.microsoft.com/office/word/2003/wordml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:dt="uuid:C2F41010-65B3-11d1-A29F-00AA00C14882">
<o:DocumentProperties><o:Title>Plan</o:Title></o:DocumentProperties>
<o:CustomDocumentProperties>
<o:Client dt:dt="string">Ann</o:Client>
<o:Pages_x0020_left dt:dt="float">3.5</o:Pages_x0020_left>
<o:Count dt:dt="float">12</o:Count>
<o:Approved dt:dt="boolean">1</o:Approved>
<o:Draft dt:dt="boolean">0</o:Draft>
<o:Due dt:dt="dateTime.tz">2026-01-02T03:04:05Z</o:Due>
<o:Note>plain</o:Note>
</o:CustomDocumentProperties>
<w:body><w:p><w:r><w:t>Hello</w:t></w:r></w:p></w:body></w:wordDocument>"#;

fn props(doc: &Document) -> Vec<(String, String, String)> {
    doc.custom_props.iter().map(|p| (p.name.clone(), p.kind.clone(), p.value.clone())).collect()
}

fn t(name: &str, kind: &str, value: &str) -> (String, String, String) {
    (name.into(), kind.into(), value.into())
}

fn expected() -> Vec<(String, String, String)> {
    vec![
        t("Client", "lpwstr", "Ann"),
        t("Pages left", "r8", "3.5"),
        t("Count", "i4", "12"),
        t("Approved", "bool", "true"),
        t("Draft", "bool", "false"),
        t("Due", "filetime", "2026-01-02T03:04:05Z"),
        t("Note", "lpwstr", "plain"),
    ]
}

#[test]
fn custom_properties_are_read_with_their_types() {
    let doc = read_xml(SAMPLE.as_bytes()).expect("read");
    assert_eq!(props(&doc), expected());
    // The core properties still come through.
    assert_eq!(doc.core.title, "Plan");
}

#[test]
fn custom_properties_are_written_with_2003_types() {
    let doc = read_xml(SAMPLE.as_bytes()).expect("read");
    let xml = String::from_utf8(write_wordml2003(&doc).expect("write")).unwrap();
    let at = xml.find("<o:CustomDocumentProperties").expect("a custom properties element");
    let end = xml[at..].find("</o:CustomDocumentProperties>").expect("closed") + at;
    let block = &xml[at..end];
    for needle in [
        r#"<o:Client dt:dt="string">Ann</o:Client>"#,
        r#"<o:Pages_x0020_left dt:dt="float">3.5</o:Pages_x0020_left>"#,
        r#"<o:Count dt:dt="float">12</o:Count>"#,
        r#"<o:Approved dt:dt="boolean">1</o:Approved>"#,
        r#"<o:Draft dt:dt="boolean">0</o:Draft>"#,
        r#"<o:Due dt:dt="dateTime.tz">2026-01-02T03:04:05Z</o:Due>"#,
    ] {
        assert!(block.contains(needle), "missing {needle} in {block}");
    }
    assert!(xml.contains(r#"xmlns:dt="uuid:C2F41010-65B3-11d1-A29F-00AA00C14882""#), "dt namespace not declared");
}

#[test]
fn custom_properties_round_trip_through_2003_xml() {
    let mut d = Document::from_text("x");
    d.custom_props = vec![
        CustomProp { name: "Client name".into(), kind: "lpwstr".into(), value: "A & B <co>".into(), ..Default::default() },
        CustomProp { name: "Ratio".into(), kind: "r8".into(), value: "0.25".into(), ..Default::default() },
        CustomProp { name: "Count".into(), kind: "i4".into(), value: "-7".into(), ..Default::default() },
        CustomProp { name: "Done".into(), kind: "bool".into(), value: "true".into(), ..Default::default() },
        CustomProp { name: "Due".into(), kind: "filetime".into(), value: "2026-11-24T10:00:00Z".into(), ..Default::default() },
    ];
    let back = read_xml(&write_wordml2003(&d).expect("write")).expect("read back");
    assert_eq!(
        props(&back),
        vec![
            t("Client name", "lpwstr", "A & B <co>"),
            t("Ratio", "r8", "0.25"),
            t("Count", "i4", "-7"),
            t("Done", "bool", "true"),
            t("Due", "filetime", "2026-11-24T10:00:00Z"),
        ]
    );
}

#[test]
fn a_document_without_custom_properties_writes_no_element() {
    let xml = String::from_utf8(write_wordml2003(&Document::from_text("x")).expect("write")).unwrap();
    assert!(!xml.contains("CustomDocumentProperties"), "{xml}");
}
