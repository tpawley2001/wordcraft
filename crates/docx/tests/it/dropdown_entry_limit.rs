//! Word refuses to open a `.docx` whose drop-down form field (`w:ddList`, ECMA-376 §17.16.9) lists
//! more than 25 entries ("Word experienced an error trying to open the file"), although it reads
//! such fields from RTF and writes them to `.docx` itself (measured in Microsoft 365 Word,
//! 2026-11-29/30). So a saved drop-down keeps at most 25 entries, and the entry it shows stays the
//! one it shows. All markup here is synthetic.

use std::io::Write;

use wordcraft_docx::{read, write};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const ROOT_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

fn package(body: &str) -> Vec<u8> {
    let doc = format!(r#"<w:document {NS}><w:body>{body}</w:body></w:document>"#);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", ROOT_RELS.as_bytes()), ("word/document.xml", doc.as_bytes())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn document_xml(docx: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/document.xml").unwrap(), &mut s).unwrap();
    s
}

fn resaved(body: &str) -> String {
    document_xml(&write(&read(&package(body)).unwrap()).unwrap())
}

/// A paragraph with one drop-down of `n` entries `E00`, `E01`, ..., an optional `w:result` and
/// `w:default`, showing `shown`.
fn dropdown(n: usize, result: Option<usize>, default: Option<usize>, shown: &str) -> String {
    let res = result.map(|r| format!(r#"<w:result w:val="{r}"/>"#)).unwrap_or_default();
    let def = default.map(|d| format!(r#"<w:default w:val="{d}"/>"#)).unwrap_or_default();
    let entries: String = (0..n).map(|i| format!(r#"<w:listEntry w:val="E{i:02}"/>"#)).collect();
    format!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="List1"/><w:enabled/><w:calcOnExit w:val="0"/><w:ddList>{res}{def}{entries}</w:ddList></w:ffData></w:fldChar></w:r><w:r><w:instrText xml:space="preserve"> FORMDROPDOWN </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>{shown}</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#
    )
}

/// The saved `w:ddList` element (exactly one is expected).
fn dd_list(xml: &str) -> &str {
    assert_eq!(xml.matches("<w:ddList>").count(), 1, "{xml}");
    let at = xml.find("<w:ddList>").unwrap();
    let end = xml[at..].find("</w:ddList>").unwrap();
    &xml[at..at + end + "</w:ddList>".len()]
}

fn entries(dd: &str) -> Vec<String> {
    dd.match_indices(r#"<w:listEntry w:val=""#)
        .map(|(at, m)| {
            let rest = &dd[at + m.len()..];
            rest[..rest.find('"').unwrap()].to_string()
        })
        .collect()
}

fn attr_val(dd: &str, tag: &str) -> Option<usize> {
    let key = format!(r#"<w:{tag} w:val=""#);
    let at = dd.find(&key)? + key.len();
    dd[at..].split('"').next()?.parse().ok()
}

fn names(range: std::ops::Range<usize>) -> Vec<String> {
    range.map(|i| format!("E{i:02}")).collect()
}

#[test]
fn up_to_25_entries_are_saved_as_they_are() {
    for (n, result) in [(3, Some(1)), (25, Some(24)), (25, None)] {
        let xml = resaved(&dropdown(n, result, None, "E01"));
        let dd = dd_list(&xml);
        assert_eq!(entries(dd), names(0..n), "n={n}: {dd}");
        assert_eq!(attr_val(dd, "result"), result, "n={n}: {dd}");
    }
}

#[test]
fn more_than_25_entries_keep_the_first_25_when_the_shown_one_is_among_them() {
    // | entries | result | saved entries | saved result |
    for (n, result) in [(26, None), (30, Some(2)), (30, Some(24)), (600, Some(0))] {
        let xml = resaved(&dropdown(n, result, None, "E02"));
        let dd = dd_list(&xml);
        assert_eq!(entries(dd), names(0..25), "n={n} result={result:?}: {dd}");
        assert_eq!(attr_val(dd, "result"), result, "n={n}: {dd}");
    }
}

#[test]
fn more_than_25_entries_keep_the_shown_entry_as_the_25th() {
    // 30 entries showing E27 (result 27): saved E00..E23, E27 with result 24, so Word still shows E27.
    for (n, result) in [(30usize, 27usize), (30, 25), (30, 29), (100, 60)] {
        let xml = resaved(&dropdown(n, Some(result), None, &format!("E{result:02}")));
        let dd = dd_list(&xml);
        let mut want = names(0..24);
        want.push(format!("E{result:02}"));
        assert_eq!(entries(dd), want, "n={n} result={result}: {dd}");
        assert_eq!(attr_val(dd, "result"), Some(24), "n={n} result={result}: {dd}");
    }
}

#[test]
fn trimming_keeps_the_rest_of_the_form_field() {
    let xml = resaved(&dropdown(30, Some(3), Some(5), "E03"));
    let dd = dd_list(&xml);
    assert_eq!(attr_val(dd, "default"), Some(5), "{dd}");
    assert!(xml.contains(r#"<w:name w:val="List1"/>"#), "{xml}");
    assert!(xml.contains("FORMDROPDOWN"), "{xml}");
    assert!(xml.contains("E03</w:t>"), "the shown result text stays: {xml}");
    // The ffData children keep Word's order: name, enabled, calcOnExit, then the ddList.
    let ff = &xml[xml.find("<w:ffData>").unwrap()..xml.find("</w:ffData>").unwrap()];
    let order: Vec<usize> = ["<w:name ", "<w:enabled", "<w:calcOnExit", "<w:ddList>"].iter().map(|t| ff.find(t).unwrap()).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{ff}");
}
