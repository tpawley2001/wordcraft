//! Where a list's count starts when a DOCX gives `w:start`, `w:startOverride` and a level
//! override (`w:lvlOverride/w:lvl`) in different combinations (ECMA-376 Part 1 §17.9.25,
//! §17.9.27). Expected labels were measured in Microsoft 365 Word: a level override's own start
//! does not restart the count unless a startOverride is present (then the override level's start
//! wins over the startOverride value), and a level without `w:start` starts at 0.

use super::fixtures::zip;
use wordcraft_doc::Document;
use wordcraft_doc::numbering::Counters;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const ROOT_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOC_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/></Relationships>"#;

fn lvl(start: Option<u32>, text: &str) -> String {
    let start = start.map(|s| format!(r#"<w:start w:val="{s}"/>"#)).unwrap_or_default();
    format!(
        r#"<w:lvl w:ilvl="0">{start}<w:numFmt w:val="decimal"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#
    )
}

/// Abstract list 1 (level 0 `A%1.`, start `abs_start`); num 1 plain, num 2 with `override_xml`
/// inside its `w:num`; five paragraphs on nums 1, 1, 2, 2, 1.
fn package(abs_start: Option<u32>, override_xml: &str) -> Vec<u8> {
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering {W_NS}><w:abstractNum w:abstractNumId="1">{}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/>{override_xml}</w:num></w:numbering>"#,
        lvl(abs_start, "A%1.")
    );
    let p = |n: u32, t: &str| {
        format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="{n}"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#)
    };
    let body = [p(1, "one"), p(1, "two"), p(2, "three"), p(2, "four"), p(1, "five")].concat();
    let document =
        format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W_NS}><w:body>{body}<w:sectPr/></w:body></w:document>"#);
    zip(&[
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
    ])
}

fn labels(doc: &Document) -> Vec<String> {
    let mut counters = Counters::default();
    doc.body
        .iter()
        .filter_map(|b| b.as_para())
        .filter_map(|p| p.props.numbering)
        .map(|n| counters.next_label(&doc.numbering, n.num, n.level).map(|(label, _)| label).unwrap_or_default())
        .collect()
}

fn check(abs_start: Option<u32>, override_xml: &str, word: [&str; 5], round_trip: bool) {
    let doc = wordcraft_docx::read(&package(abs_start, override_xml)).expect("reads");
    assert_eq!(labels(&doc), word, "labels as Word shows them");
    if round_trip {
        let back = wordcraft_docx::read(&wordcraft_docx::write(&doc).expect("writes")).expect("reads back");
        assert_eq!(labels(&back), word, "labels after a save and reopen");
    }
}

fn ovr(inner: &str) -> String {
    format!(r#"<w:lvlOverride w:ilvl="0">{inner}</w:lvlOverride>"#)
}

/// Row a: the override level's start 10 is ignored; the count goes on from the shared list.
#[test]
fn override_level_start_without_start_override_continues_the_count() {
    check(Some(5), &ovr(&lvl(Some(10), "B%1.")), ["A5.", "A6.", "B7.", "B8.", "A9."], true);
}

/// Row b: an override level without a start continues the count too (already right).
#[test]
fn override_level_without_start_continues_the_count() {
    check(Some(5), &ovr(&lvl(None, "C%1.")), ["A5.", "A6.", "C7.", "C8.", "A9."], false);
}

/// Row c: with a startOverride, the override level's own start (10) wins over the startOverride (20).
#[test]
fn start_override_with_override_level_start_restarts_at_the_level_start() {
    check(Some(5), &ovr(&format!(r#"<w:startOverride w:val="20"/>{}"#, lvl(Some(10), "D%1."))), ["A5.", "A6.", "D10.", "D11.", "A12."], true);
}

/// Row d: a level with no w:start begins at 0.
#[test]
fn level_without_start_begins_at_zero() {
    check(None, &ovr(&lvl(Some(10), "E%1.")), ["A0.", "A1.", "E2.", "E3.", "A4."], true);
}

/// Row e: abstract start 0, override level start 10 ignored.
#[test]
fn zero_start_list_with_override_level_start_continues() {
    check(Some(0), &ovr(&lvl(Some(10), "F%1.")), ["A0.", "A1.", "F2.", "F3.", "A4."], false);
}

/// Row f: startOverride with an override level that has no start restarts at the startOverride.
#[test]
fn start_override_with_startless_override_level_uses_the_start_override() {
    check(Some(5), &ovr(&format!(r#"<w:startOverride w:val="20"/>{}"#, lvl(None, "G%1."))), ["A5.", "A6.", "G20.", "G21.", "A22."], true);
}

/// Row g: a plain startOverride restarts there (already right).
#[test]
fn plain_start_override_restarts() {
    check(Some(5), &ovr(r#"<w:startOverride w:val="20"/>"#), ["A5.", "A6.", "A20.", "A21.", "A22."], true);
}

/// Row h: startOverride 20 with an override level start 3 restarts at 3, and num 1 goes on from there.
#[test]
fn override_level_start_below_the_count_wins_over_start_override() {
    check(Some(5), &ovr(&format!(r#"<w:startOverride w:val="20"/>{}"#, lvl(Some(3), "H%1."))), ["A5.", "A6.", "H3.", "H4.", "A5."], true);
}
