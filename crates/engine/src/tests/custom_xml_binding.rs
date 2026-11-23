//! Plain-text content controls bound (`w:dataBinding`, ECMA-376 Part 1 §17.5.2.6) to an ordinary
//! custom XML data part show the part's value when the document is opened, as in Word: without
//! `w:multiLine` a newline in the value is dropped, with `w:multiLine="1"` it is a line break
//! (measured in Microsoft 365 Word). Synthetic package, invented text only.

use std::io::Write;

use wordcraft_doc::StoryRef;

use crate::Session;

const STORE: &str = "{C0590000-0000-4000-8000-000000000001}";
const NS: &str = "urn:example:binding";

/// A control bound to `xpath` in `store` with prefix mappings `prefixes`, `w:text` attributes
/// `text_attrs`, cached text `stale`, between `before` and ` (end)`.
fn control(id: u32, before: &str, prefixes: &str, xpath: &str, store: &str, text_attrs: &str, stale: &str) -> String {
    format!(
        r#"<w:p><w:r><w:t xml:space="preserve">{before}</w:t></w:r><w:sdt><w:sdtPr><w:alias w:val="C{id}"/><w:id w:val="{id}"/><w:dataBinding w:prefixMappings="{prefixes}" w:xpath="{xpath}" w:storeItemID="{store}"/><w:text{text_attrs}/></w:sdtPr><w:sdtContent><w:r><w:t>{stale}</w:t></w:r></w:sdtContent></w:sdt><w:r><w:t xml:space="preserve"> (end)</w:t></w:r></w:p>"#
    )
}

fn package(body: &str, item: &str) -> Vec<u8> {
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{w}"><w:body><w:p><w:r><w:t>a</w:t><w:br/><w:t>b</w:t></w:r></w:p>{body}<w:sectPr/></w:body></w:document>"#
    );
    let files: Vec<(&str, String)> = vec![
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/customXml/itemProps1.xml" ContentType="application/vnd.openxmlformats-officedocument.customXmlProperties+xml"/></Types>"#.to_string(),
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string(),
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/></Relationships>"#.to_string(),
        ),
        ("word/document.xml", doc),
        ("customXml/item1.xml", item.to_string()),
        (
            "customXml/itemProps1.xml",
            format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><ds:datastoreItem ds:itemID="{STORE}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml"><ds:schemaRefs/></ds:datastoreItem>"#),
        ),
        (
            "customXml/_rels/item1.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps" Target="itemProps1.xml"/></Relationships>"#.to_string(),
        ),
    ];
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in files {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(body.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

const ITEM: &str = "<root xmlns=\"urn:example:binding\"><v name=\"Attr value\">LINE_ONE\nLINE_TWO</v></root>";

fn p_map(prefix: &str) -> String {
    format!("xmlns:{prefix}='{NS}'")
}

/// Every body paragraph's plain text, the first one (`a`, break, `b`) giving the line break's spelling.
fn open(bytes: &[u8]) -> (Session, Vec<String>, String) {
    let s = Session::new(wordcraft_docx::read(bytes).expect("read"));
    let texts: Vec<String> =
        s.doc.para_paths(StoryRef::Body).iter().filter_map(|p| s.doc.para(StoryRef::Body, p)).map(|p| p.plain_text()).collect();
    let br = texts[0].trim_start_matches('a').trim_end_matches('b').to_string();
    assert!(!br.is_empty(), "the reference paragraph has a line break: {:?}", texts[0]);
    (s, texts[1..].to_vec(), br)
}

fn three_controls() -> String {
    let m = p_map("p");
    [
        control(11, "A: ", &m, "/p:root[1]/p:v[1]", STORE, "", "A_STALE"),
        control(12, "B: ", &m, "/p:root[1]/p:v[1]", STORE, r#" w:multiLine="1""#, "B_STALE"),
        control(13, "C: ", &m, "/p:root[1]/p:v[1]", STORE, r#" w:multiLine="0""#, "C_STALE"),
    ]
    .concat()
}

#[test]
fn bound_plain_text_controls_show_the_store_value_on_open() {
    let (_, texts, br) = open(&package(&three_controls(), ITEM));
    assert_eq!(texts[0], "A: LINE_ONELINE_TWO (end)", "no multiLine: the newline is dropped, as in Word");
    assert_eq!(texts[1], format!("B: LINE_ONE{br}LINE_TWO (end)"), "multiLine=1: the newline is a line break, as in Word");
    assert_eq!(texts[2], "C: LINE_ONELINE_TWO (end)", "multiLine=0: the newline is dropped, as in Word");
}

#[test]
fn a_path_or_store_that_matches_nothing_keeps_the_cached_text() {
    let m = p_map("p");
    let body = [
        control(21, "A: ", &m, "/p:root[1]/p:v[2]", STORE, "", "KEEP_ONE"),
        control(22, "B: ", &m, "/p:root[1]/p:v[1]", "{00000000-0000-4000-8000-0000000000FF}", "", "KEEP_TWO"),
        control(23, "C: ", &m, "not an xpath ((", STORE, "", "KEEP_THREE"),
    ]
    .concat();
    let (_, texts, _) = open(&package(&body, ITEM));
    assert_eq!(texts, ["A: KEEP_ONE (end)", "B: KEEP_TWO (end)", "C: KEEP_THREE (end)"]);
}

#[test]
fn an_attribute_path_and_another_prefix_spelling_bind_too() {
    let body = [
        control(31, "A: ", &p_map("p"), "/p:root[1]/p:v[1]/@name", STORE, "", "STALE"),
        control(32, "B: ", &p_map("q"), "/q:root[1]/q:v[1]", STORE, "", "STALE"),
    ]
    .concat();
    let (_, texts, _) = open(&package(&body, ITEM));
    assert_eq!(texts, ["A: Attr value (end)", "B: LINE_ONELINE_TWO (end)"]);
}

#[test]
fn save_keeps_the_custom_xml_part_and_the_shown_value() {
    let (s, _, _) = open(&package(&three_controls(), ITEM));
    let saved = wordcraft_docx::write(&s.doc).expect("write");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(saved.clone())).expect("zip");
    let mut found = false;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        if f.name().starts_with("customXml/item") && !f.name().contains("Props") && !f.name().contains("_rels") {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut f, &mut text).unwrap();
            if text.contains(NS) {
                assert_eq!(text, ITEM, "the custom XML part is saved unchanged");
                found = true;
            }
        }
    }
    assert!(found, "the custom XML part is saved");
    let (_, texts, _) = open(&saved);
    assert_eq!(texts[0], "A: LINE_ONELINE_TWO (end)");
}
