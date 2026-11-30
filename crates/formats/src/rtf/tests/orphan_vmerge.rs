//! A cell marked `\clvmrg` (continue a vertical merge, RTF 1.9.1 table cell properties) whose cell
//! above is not part of a vertical merge starts a new merge when the file is opened, as Word shows it
//! (measured in Microsoft 365 Word: the orphan cell's text stays visible). Hand-written fixtures.

use super::*;
use wordcraft_doc::props::VMerge::{self, Continue as C, None as N, Restart as R};

/// A two-column table; `col_a` gives column A's merge word per row: 'c' `\clvmrg`, 'r' `\clvmgf`,
/// '-' none. Column B never merges.
fn col_a_merges(col_a: &str) -> Vec<VMerge> {
    let mut body = String::new();
    for (i, m) in col_a.chars().enumerate() {
        let w = match m {
            'c' => r"\clvmrg",
            'r' => r"\clvmgf",
            _ => "",
        };
        let n = i + 1;
        body.push_str(&format!(r"\trowd\trgaph108{w}\cellx2000\cellx4000\pard\intbl a{n}\cell b{n}\cell\row "));
    }
    body.push_str(r"\pard end\par");
    let d = import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap();
    let t = d.body.iter().find_map(|b| b.as_table()).expect("a table");
    assert!(t.rows.iter().all(|r| r.cells[1].props.vmerge == N), "column B never merges");
    t.rows.iter().map(|r| r.cells[0].props.vmerge).collect()
}

#[test]
fn rtf_continue_in_first_row_starts_the_merge() {
    assert_eq!(col_a_merges("cc-"), vec![R, C, N]);
}

#[test]
fn rtf_continue_below_a_plain_cell_starts_a_new_merge() {
    assert_eq!(col_a_merges("-cc"), vec![N, R, C]);
}

#[test]
fn rtf_proper_merge_is_unchanged() {
    assert_eq!(col_a_merges("rc-"), vec![R, C, N]);
    assert_eq!(col_a_merges("---"), vec![N, N, N]);
}
