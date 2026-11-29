//! A cell's Fit text (`\clFitText`, RTF 1.9.1 cell definitions) is read into the cell and
//! written back once for each cell that has it.

use super::*;
use wordcraft_doc::{Document, Table};

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Arial;}}}}{body}}}").as_bytes()).unwrap()
}

fn first_table(d: &Document) -> &Table {
    d.body.iter().find_map(|b| b.as_table()).unwrap()
}

const TWO_CELLS: &str = r"\trowd\clFitText\cellx3000\cellx6000\pard\intbl a\cell b\cell\row\pard after\par";

#[test]
fn fit_text_is_read_for_its_cell_only() {
    let d = open(TWO_CELLS);
    let cells = &first_table(&d).rows[0].cells;
    assert!(cells[0].props.fit_text);
    assert!(!cells[1].props.fit_text);
}

#[test]
fn fit_text_is_kept_rtf_to_rtf_once_per_cell() {
    let rtf = export(&open(TWO_CELLS));
    let row = rtf.split("\\row").next().unwrap_or_default();
    assert_eq!(row.matches("\\clFitText").count(), 1, "{rtf}");
    let again = import(rtf.as_bytes()).unwrap();
    let cells = &first_table(&again).rows[0].cells;
    assert!(cells[0].props.fit_text && !cells[1].props.fit_text, "{rtf}");
}
