//! A cell marked `w:vMerge` continue (ECMA-376 Part 1 §17.4.85, §17.18.57) whose cell above is not
//! part of a vertical merge starts a new merge when the file is opened, as Word shows it (measured in
//! Microsoft 365 Word: the orphan cell's text stays visible). Fixtures are hand-written from the spec.

use std::io::{Read, Write};
use wordcraft_doc::props::VMerge;
use wordcraft_doc::{Block, Document, Table};

fn docx(body: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A two-column table. `col_a` gives column A's vMerge per row: 'c' continue, 'r' restart, '-' none.
/// Column B cells never merge. Cell text is "a<row>" / "b<row>", rows counted from 1.
fn table(col_a: &str) -> String {
    let mut s = String::from(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
    );
    for (i, m) in col_a.chars().enumerate() {
        let vm = match m {
            'c' => "<w:vMerge/>",
            'r' => r#"<w:vMerge w:val="restart"/>"#,
            _ => "",
        };
        let n = i + 1;
        s.push_str(&format!(
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>{vm}</w:tcPr><w:p><w:r><w:t>a{n}</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>b{n}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    s.push_str("</w:tbl><w:p/>");
    s
}

fn first_table(doc: &Document) -> &Table {
    doc.body
        .iter()
        .find_map(|b| match b.as_ref() {
            Block::Table(t) => Some(t),
            _ => None,
        })
        .expect("table")
}

/// Column A's and column B's vMerge per row after opening.
fn merges(col_a: &str) -> (Vec<VMerge>, Vec<VMerge>) {
    let doc = wordcraft_docx::read(&docx(&table(col_a))).expect("read");
    let t = first_table(&doc);
    (t.rows.iter().map(|r| r.cells[0].props.vmerge).collect(), t.rows.iter().map(|r| r.cells[1].props.vmerge).collect())
}

use VMerge::{Continue as C, None as N, Restart as R};

#[test]
fn continue_in_first_row_starts_the_merge() {
    // Word: a1 shown in one cell over rows 1-2, a3 below.
    assert_eq!(merges("cc-"), (vec![R, C, N], vec![N, N, N]));
}

#[test]
fn continue_below_a_plain_cell_starts_a_new_merge() {
    // Word: a1, then a2 in one cell over rows 2-3 (not joined to a1).
    assert_eq!(merges("-cc"), (vec![N, R, C], vec![N, N, N]));
}

#[test]
fn proper_merge_is_unchanged() {
    assert_eq!(merges("rc-"), (vec![R, C, N], vec![N, N, N]));
    assert_eq!(merges("rcc"), (vec![R, C, C], vec![N, N, N]));
}

#[test]
fn table_without_merges_is_unchanged() {
    assert_eq!(merges("---"), (vec![N, N, N], vec![N, N, N]));
}

#[test]
fn continue_after_an_ended_merge_starts_a_new_one() {
    assert_eq!(merges("rc-cc"), (vec![R, C, N, R, C], vec![N, N, N, N, N]));
}

#[test]
fn saved_file_writes_the_restart() {
    let doc = wordcraft_docx::read(&docx(&table("cc-"))).expect("read");
    let bytes = wordcraft_docx::write(&doc).expect("write");
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let first_cell = xml.split("<w:tc>").nth(1).expect("first cell");
    let first_cell = &first_cell[..first_cell.find("</w:tc>").expect("cell end")];
    assert!(first_cell.contains(r#"<w:vMerge w:val="restart"/>"#), "first cell: {first_cell}");
    let again = wordcraft_docx::read(&xml_doc(&xml)).expect("re-read");
    let t = first_table(&again);
    assert_eq!(t.rows.iter().map(|r| r.cells[0].props.vmerge).collect::<Vec<_>>(), vec![R, C, N]);
}

fn xml_doc(document_xml: &str) -> Vec<u8> {
    let body_start = document_xml.find("<w:body>").expect("body") + "<w:body>".len();
    let body_end = document_xml.rfind("</w:body>").expect("body end");
    docx(&document_xml[body_start..body_end])
}
