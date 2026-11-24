//! Content controls bound (`w:dataBinding`, ECMA-376 Part 1 §17.5.2.6) to a custom XML data part
//! are two-way, as in Word: an edit in the control is written back into the part (only the bound
//! node changes), every control on the same node follows in the same undo step, and date,
//! drop-down and check box controls show the node's value. Synthetic package, invented text only.

use std::io::Write;

use serde_json::{Value, json};
use wordcraft_doc::StoryRef;

use crate::Session;

const STORE: &str = "{C0590000-0000-4000-8000-000000000002}";
const NS: &str = "urn:example:edit";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const MAP: &str = "xmlns:p='urn:example:edit'";

/// Body paragraph 1 + `id`: `before`, a control (tag `t{id}`) whose `w:sdtPr` ends with `kind`
/// and which shows `stale`, then ` (end)`.
fn control(id: u32, before: &str, xpath: &str, kind: &str, stale: &str) -> String {
    format!(
        r#"<w:p><w:r><w:t xml:space="preserve">{before}</w:t></w:r><w:sdt><w:sdtPr><w:alias w:val="C{id}"/><w:tag w:val="t{id}"/><w:id w:val="{id}"/><w:dataBinding w:prefixMappings="{MAP}" w:xpath="{xpath}" w:storeItemID="{STORE}"/>{kind}</w:sdtPr><w:sdtContent><w:r><w:t>{stale}</w:t></w:r></w:sdtContent></w:sdt><w:r><w:t xml:space="preserve"> (end)</w:t></w:r></w:p>"#
    )
}

fn package(body: &str, item: &str) -> Vec<u8> {
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{w}" xmlns:w14="{W14}"><w:body><w:p><w:r><w:t>first</w:t></w:r></w:p>{body}<w:sectPr/></w:body></w:document>"#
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

/// The data part: a comment, a prefixed sibling and whitespace that must all survive an edit.
const ITEM: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- keep me -->\n<root xmlns=\"urn:example:edit\" xmlns:x=\"urn:example:other\">\n  <name code=\"A1\">Old</name>\n  <x:note>untouched</x:note>\n  <when>2024-03-05T00:00:00</when>\n  <size>M</size>\n  <ok>1</ok>\n  <off>false</off>\n  <blank/>\n</root>";

const TEXT: &str = "<w:text/>";
const DATE: &str = r#"<w:date w:fullDate="2000-01-01T00:00:00Z"><w:dateFormat w:val="d MMMM yyyy"/><w:lid w:val="en-GB"/><w:calendar w:val="gregorian"/></w:date>"#;
const DROP: &str = r#"<w:dropDownList><w:listItem w:displayText="Small" w:value="S"/><w:listItem w:displayText="Medium" w:value="M"/><w:listItem w:displayText="Large" w:value="L"/></w:dropDownList>"#;
const CHECK: &str = r#"<w14:checkbox><w14:checked w14:val="0"/><w14:checkedState w14:val="2612" w14:font="MS Gothic"/><w14:uncheckedState w14:val="2610" w14:font="MS Gothic"/></w14:checkbox>"#;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn open(bytes: &[u8]) -> Session {
    Session::new(wordcraft_docx::read(bytes).expect("read"))
}

/// The plain text of every body paragraph after the first.
fn texts(s: &Session) -> Vec<String> {
    let all: Vec<String> =
        s.doc.para_paths(StoryRef::Body).iter().filter_map(|p| s.doc.para(StoryRef::Body, p)).map(|p| p.plain_text()).collect();
    all[1..].to_vec()
}

/// The saved custom XML data part (found by its namespace, whatever the writer names it).
fn saved_item(s: &Session) -> String {
    let saved = wordcraft_docx::write(&s.doc).expect("write");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(saved)).expect("zip");
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        if f.name().starts_with("customXml/") && !f.name().contains("Props") && !f.name().contains("_rels") {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut f, &mut text).unwrap();
            if text.contains(NS) {
                return text;
            }
        }
    }
    panic!("the custom XML part is saved");
}

/// Offset of a control's first content character: the three-character label, then the
/// control's start mark (offsets are UTF-8 byte offsets; the mark is a 3-byte character).
const IN: usize = 6;

/// Replace the `len` (ASCII) characters the control in body paragraph `block` shows after the
/// label with `text`, by selecting them and typing.
fn retype(s: &mut Session, block: usize, len: usize, text: &str) {
    run(s, "select.range", json!({"anchor": {"block": block, "off": IN}, "focus": {"block": block, "off": IN + len}}));
    run(s, "text.insert", json!({"text": text}));
}

#[test]
fn typing_in_a_bound_control_writes_only_that_node() {
    let mut s = open(&package(&control(1, "A: ", "/p:root[1]/p:name[1]", TEXT, "STALE"), ITEM));
    assert_eq!(texts(&s), ["A: Old (end)"]);
    retype(&mut s, 1, 3, "New Co & Sons");
    assert_eq!(texts(&s), ["A: New Co & Sons (end)"]);
    assert_eq!(saved_item(&s), ITEM.replace(">Old</name>", ">New Co &amp; Sons</name>"), "only the bound element's text changes, escaped");
    // Reopening the saved file shows the written value (P1035's reader).
    let saved = wordcraft_docx::write(&s.doc).expect("write");
    assert_eq!(texts(&open(&saved)), ["A: New Co & Sons (end)"]);
}

#[test]
fn an_attribute_binding_replaces_just_the_attribute_value() {
    let mut s = open(&package(&control(2, "B: ", "/p:root[1]/p:name[1]/@code", TEXT, "STALE"), ITEM));
    assert_eq!(texts(&s), ["B: A1 (end)"]);
    retype(&mut s, 1, 2, "Q \"7\" & 8");
    let item = saved_item(&s);
    let start = ITEM.find("code=\"").unwrap() + "code=\"".len();
    assert!(item.starts_with(&ITEM[..start]), "everything before the value is unchanged: {item}");
    assert!(item.ends_with(&ITEM[start + 2..]), "everything after the value is unchanged: {item}");
    let saved = wordcraft_docx::write(&s.doc).expect("write");
    assert_eq!(texts(&open(&saved)), ["B: Q \"7\" & 8 (end)"], "the escaped value reads back");
}

#[test]
fn controls_on_the_same_node_follow_and_one_undo_restores_all() {
    let body = [control(3, "C: ", "/p:root[1]/p:name[1]", TEXT, "S1"), control(4, "D: ", "/p:root[1]/p:name[1]", TEXT, "S2")].concat();
    let mut s = open(&package(&body, ITEM));
    retype(&mut s, 1, 3, "Fresh");
    assert_eq!(texts(&s), ["C: Fresh (end)", "D: Fresh (end)"], "the other control follows at once");
    assert!(saved_item(&s).contains(">Fresh</name>"));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(texts(&s), ["C: Old (end)", "D: Old (end)"], "one undo takes back the edit in both controls");
    assert_eq!(saved_item(&s), ITEM, "and in the part");
}

#[test]
fn emptying_a_bound_control_empties_the_node() {
    let mut s = open(&package(&control(5, "E: ", "/p:root[1]/p:name[1]", TEXT, "STALE"), ITEM));
    run(&mut s, "select.range", json!({"anchor": {"block": 1, "off": IN}, "focus": {"block": 1, "off": IN + 3}}));
    run(&mut s, "text.delete", json!({}));
    let item = saved_item(&s);
    assert!(item.contains("<name code=\"A1\"></name>") || item.contains("<name code=\"A1\"/>"), "the node is empty: {item}");
    assert!(item.contains("<x:note>untouched</x:note>") && item.contains("<!-- keep me -->"), "{item}");
}

#[test]
fn a_binding_that_selects_nothing_leaves_the_part_byte_identical() {
    let mut s = open(&package(&control(6, "F: ", "/p:root[1]/p:name[2]", TEXT, "KEEP"), ITEM));
    assert_eq!(texts(&s), ["F: KEEP (end)"]);
    retype(&mut s, 1, 4, "Typed");
    assert_eq!(texts(&s), ["F: Typed (end)"]);
    assert_eq!(saved_item(&s), ITEM);
}

#[test]
fn a_bound_date_picker_shows_and_writes_the_node() {
    let mut s = open(&package(&control(7, "G: ", "/p:root[1]/p:when[1]", DATE, "1 January 2000"), ITEM));
    assert_eq!(texts(&s), ["G: 5 March 2024 (end)"]);
    run(&mut s, "developer.setDate", json!({"control": "t7", "date": "2024-12-25"}));
    assert_eq!(texts(&s), ["G: 25 December 2024 (end)"]);
    assert_eq!(saved_item(&s), ITEM.replace("2024-03-05T00:00:00", "2024-12-25T00:00:00"));
}

#[test]
fn a_bound_drop_down_shows_the_matching_item_and_writes_its_value() {
    let mut s = open(&package(&control(8, "H: ", "/p:root[1]/p:size[1]", DROP, "Small"), ITEM));
    assert_eq!(texts(&s), ["H: Medium (end)"], "node M = the item whose value is M");
    run(&mut s, "developer.chooseItem", json!({"control": "t8", "value": "L"}));
    assert_eq!(texts(&s), ["H: Large (end)"]);
    assert_eq!(saved_item(&s), ITEM.replace("<size>M</size>", "<size>L</size>"));
}

#[test]
fn a_bound_check_box_reads_one_and_false_and_writes_true_or_false() {
    let body = [control(9, "I: ", "/p:root[1]/p:ok[1]", CHECK, "\u{2610}"), control(10, "J: ", "/p:root[1]/p:off[1]", CHECK, "\u{2612}")].concat();
    let mut s = open(&package(&body, ITEM));
    assert_eq!(texts(&s), ["I: \u{2612} (end)", "J: \u{2610} (end)"], "1 = checked, false = unchecked");
    run(&mut s, "developer.toggleCheckBox", json!({"control": "t9"}));
    run(&mut s, "developer.toggleCheckBox", json!({"control": "t10"}));
    let item = saved_item(&s);
    assert!(item.contains("<ok>false</ok>") && item.contains("<off>true</off>"), "{item}");
}
