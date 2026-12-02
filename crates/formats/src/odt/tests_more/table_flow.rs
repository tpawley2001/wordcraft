//! ODT table flow and fit (ODF 1.3 Part 3, `style:table-properties` and
//! `style:table-cell-properties`): `style:may-break-between-rows`, a table's `fo:keep-with-next`
//! and a cell's `style:shrink-to-fit`, mapped onto the settings Word has for them (rows that
//! can't break, Keep with next on the rows' paragraphs, and cell Fit text) and written back.

use crate::odt::import;
use crate::odt::tests::{NS_T, export_model, package};
use wordcraft_doc::{Block, Document, Table};

/// A three-row, one-column table styled `T` (table) whose first cell is styled `C` (cell); each
/// cell holds two paragraphs; a paragraph follows the table.
fn doc(table_props: &str, cell_props: &str) -> Document {
    let row = |i: usize, style: &str| {
        format!(r#"<table:table-row><table:table-cell{style}><text:p>r{i}a</text:p><text:p>r{i}b</text:p></table:table-cell></table:table-row>"#)
    };
    let rows = format!("{}{}{}", row(0, r#" table:style-name="C""#), row(1, ""), row(2, ""));
    let content = format!(
        r#"<office:document-content {NS_T}><office:automatic-styles><style:style style:name="T" style:family="table"><style:table-properties style:width="10cm" table:align="left"{table_props}/></style:style><style:style style:name="C" style:family="table-cell"><style:table-cell-properties{cell_props}/></style:style></office:automatic-styles><office:body><office:text><table:table table:style-name="T"><table:table-column/>{rows}</table:table><text:p>after</text:p></office:text></office:body></office:document-content>"#
    );
    import(&package(&content, None)).unwrap()
}

fn table(d: &Document) -> &Table {
    d.body.iter().find_map(|b| b.as_table()).expect("a table")
}

/// Each row's "can't split" flag.
fn cant_split(d: &Document) -> Vec<bool> {
    table(d).rows.iter().map(|r| r.props.cant_split).collect()
}

/// For each row, whether every paragraph in its cells is Keep with next (`keep_next == Some(true)`
/// on the paragraph's own properties), and whether any is.
fn row_keeps(d: &Document) -> Vec<(bool, bool)> {
    table(d)
        .rows
        .iter()
        .map(|r| {
            let keeps: Vec<bool> = r
                .cells
                .iter()
                .flat_map(|c| c.blocks.iter())
                .filter_map(|b| if let Block::Para(p) = &**b { Some(p.props.keep_next == Some(true)) } else { None })
                .collect();
            (!keeps.is_empty() && keeps.iter().all(|k| *k), keeps.iter().any(|k| *k))
        })
        .collect()
}

fn fit(d: &Document) -> Vec<bool> {
    table(d).rows.iter().flat_map(|r| r.cells.iter().map(|c| c.props.fit_text)).collect()
}

fn content_xml(bytes: &[u8]) -> String {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name("content.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

const NO_SPLIT: &str = r#" style:may-break-between-rows="false""#;
const KEEP_NEXT: &str = r#" fo:keep-with-next="always""#;

#[test]
fn a_table_that_may_not_break_between_rows_is_kept_on_one_page_as_word_does_it() {
    let d = doc(NO_SPLIT, "");
    assert_eq!(cant_split(&d), [true, true, true]);
    // Every row but the last is kept with the next row; the last isn't kept with what follows.
    assert_eq!(row_keeps(&d), [(true, true), (true, true), (false, false)]);
}

#[test]
fn a_table_that_may_break_between_rows_is_unchanged() {
    for props in ["", r#" style:may-break-between-rows="true""#] {
        let d = doc(props, "");
        assert_eq!(cant_split(&d), [false, false, false], "{props:?}");
        assert_eq!(row_keeps(&d), [(false, false); 3], "{props:?}");
    }
}

#[test]
fn a_table_kept_with_the_next_paragraph_keeps_its_last_row_with_it() {
    let d = doc(KEEP_NEXT, "");
    assert_eq!(cant_split(&d), [false, false, false]);
    assert_eq!(row_keeps(&d), [(false, false), (false, false), (true, true)]);
    let d = doc(r#" fo:keep-with-next="auto""#, "");
    assert_eq!(row_keeps(&d), [(false, false); 3]);
}

#[test]
fn both_together_keep_every_row() {
    let d = doc(&format!("{NO_SPLIT}{KEEP_NEXT}"), "");
    assert_eq!(cant_split(&d), [true, true, true]);
    assert_eq!(row_keeps(&d), [(true, true); 3]);
}

#[test]
fn table_flow_is_saved_and_reads_back() {
    for (props, may_break, keep) in [(NO_SPLIT, true, false), (KEEP_NEXT, false, true), ("", false, false)] {
        let d = doc(props, "");
        let bytes = export_model(&d).unwrap();
        let xml = content_xml(&bytes);
        assert_eq!(xml.contains(r#"style:may-break-between-rows="false""#), may_break, "{props:?}: {xml}");
        assert_eq!(table_props(&xml).contains(r#"fo:keep-with-next="always""#), keep, "{props:?}: {}", table_props(&xml));
        let back = import(&bytes).unwrap();
        assert_eq!(cant_split(&back), cant_split(&d), "{props:?}");
        assert_eq!(row_keeps(&back), row_keeps(&d), "{props:?}");
    }
}

/// The first `style:table-properties` element of `xml` (the table's style).
fn table_props(xml: &str) -> &str {
    let start = xml.find("<style:table-properties").expect("a table style");
    let end = start + xml[start..].find('>').unwrap_or(0);
    &xml[start..=end]
}

#[test]
fn both_settings_are_saved_on_the_table_style() {
    let xml = content_xml(&export_model(&doc(&format!("{NO_SPLIT}{KEEP_NEXT}"), "")).unwrap());
    let t = table_props(&xml);
    assert!(t.contains(r#"style:may-break-between-rows="false""#) && t.contains(r#"fo:keep-with-next="always""#), "{t}");
}

#[test]
fn rows_that_only_partly_match_write_no_table_setting() {
    // Rows that can't break but whose paragraphs aren't kept with the next row: the table as a
    // whole may still break between rows.
    let mut d = doc("", "");
    if let Some(Block::Table(t)) = d.body.iter_mut().find(|b| b.as_table().is_some()).map(std::sync::Arc::make_mut) {
        for r in &mut t.rows {
            r.props.cant_split = true;
        }
    }
    let xml = content_xml(&export_model(&d).unwrap());
    assert!(!xml.contains("may-break-between-rows"), "{xml}");
    let back = import(&export_model(&d).unwrap()).unwrap();
    assert_eq!(cant_split(&back), [true, true, true]);
    assert_eq!(row_keeps(&back), [(false, false); 3]);
}

#[test]
fn a_shrink_to_fit_cell_is_fit_text() {
    let d = doc("", r#" style:shrink-to-fit="true""#);
    assert_eq!(fit(&d), [true, false, false]);
    let bytes = export_model(&d).unwrap();
    assert!(content_xml(&bytes).contains(r#"style:shrink-to-fit="true""#));
    assert_eq!(fit(&import(&bytes).unwrap()), [true, false, false]);
    for props in ["", r#" style:shrink-to-fit="false""#] {
        let d = doc("", props);
        assert_eq!(fit(&d), [false, false, false], "{props:?}");
        assert!(!content_xml(&export_model(&d).unwrap()).contains(r#"style:shrink-to-fit="true""#));
    }
}
