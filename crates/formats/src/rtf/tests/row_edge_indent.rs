//! Where an RTF table sits (RTF 1.9.1, "Table Definitions": `\trleftN`, `\trgaphN`, `\trpaddlN` with
//! `\trpaddfl3`, `\tblindN` with `\tblindtype3`). Word opens RTF in compatibility mode 11 or 12, where a
//! table's indent (the model's `TableProps::indent`, DOCX `w:tblInd`) is where the first cell's TEXT starts,
//! not its left border. In RTF `\trleft` is the left BORDER, so the indent is `\trleft` plus the row's left
//! cell padding (`\trpaddl` when its unit is twips, else `\trgaph`, else 0). Every expected value below is
//! what Microsoft 365 Word did with the same rows: the `w:tblInd` it wrote when saving them as DOCX, and the
//! text position in its PDF (page margin 72 pt: cell text at 77.4 pt for case 1, 72.0 pt for case 2).

use super::*;
use wordcraft_doc::Document;

const BORDERS: &str = r"\clbrdrt\brdrs\brdrw10\clbrdrl\brdrs\brdrw10\clbrdrb\brdrs\brdrw10\clbrdrr\brdrs\brdrw10";

/// One table of one row of two bordered cells (`\cellx3000`, `\cellx6000`): `def` after `\trowd`, `cell_a`
/// before the first cell's borders.
fn open(def: &str, cell_a: &str) -> Document {
    let rtf = format!(
        r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}\paperw12240\margl1440\margr1440 \trowd{def} {cell_a}{BORDERS}\cellx3000 {BORDERS}\cellx6000\pard\intbl A\cell B\cell\row\pard Done\par}}"
    );
    import(rtf.as_bytes()).unwrap()
}

fn table(d: &Document) -> &wordcraft_doc::Table {
    d.body.iter().find_map(|b| b.as_table()).expect("a table")
}

/// The table's indent in twips (0 when it has none).
fn indent_twips(d: &Document) -> i64 {
    (table(d).props.indent.unwrap_or(0.0) * 20.0).round() as i64
}

/// (row words, first cell's words, Word's `w:tblInd` in twips).
const CASES: &[(&str, &str, i64)] = &[
    // Word's own RTF tables: border 108 twips left of the margin, text at the margin.
    (r"\trgaph108\trleft-108", "", 0),
    (r"\trgaph108\trleft0", "", 108),
    (r"\trgaph108\trleft-108\trpaddl200\trpaddfl3", "", 92),
    (r"\trgaph200\trleft500", "", 700),
    // A cell's own `\clpadl` is its TOP padding in Word (the RTF words are swapped), so it doesn't move the table.
    (r"\trgaph108\trleft-108", r"\clpadl400\clpadfl3", 0),
    // `\tblind` in twips is already the text position (Word writes it as `\trleft` + the gap).
    (r"\trgaph108\trleft0\tblind108\tblindtype3", "", 108),
    (r"\trgaph108\trleft-108\tblind0\tblindtype3", "", 0),
];

#[test]
fn the_indent_is_the_left_border_plus_the_left_cell_padding_as_in_word() {
    for (def, cell, want) in CASES {
        let d = open(def, cell);
        assert_eq!(indent_twips(&d), *want, "{def} {cell}");
    }
}

#[test]
fn the_indent_survives_rtf_save_and_reopen() {
    for (def, cell, want) in CASES {
        let d = open(def, cell);
        let back = import(export(&d).as_bytes()).unwrap();
        assert_eq!(indent_twips(&back), *want, "{def} {cell}");
    }
}

#[test]
fn saving_writes_the_left_border_as_trleft() {
    // Word's default row: \trleft-108 with \trgaph108 comes back as \trleft-108, not \trleft0.
    let out = export(&open(r"\trgaph108\trleft-108", ""));
    assert!(out.contains(r"\trleft-108"), "{out}");
    let out = export(&open(r"\trgaph200\trleft500", ""));
    assert!(out.contains(r"\trleft500"), "{out}");
}

#[test]
fn a_word_2013_layout_document_keeps_its_border_at_the_indent_in_rtf() {
    // In compatibility mode 15 the indent is the left BORDER, so the border is written as is (unverified:
    // most likely; Word re-opens the RTF in mode 11/12 with the border in the same place).
    let mut d = open(r"\trgaph108\trleft0", "");
    d.settings.compat_mode = 15;
    for b in d.body.iter_mut() {
        if let wordcraft_doc::Block::Table(t) = std::sync::Arc::make_mut(b) {
            t.props.indent = Some(36.0);
        }
    }
    let out = export(&d);
    assert!(out.contains(r"\trleft720"), "{out}");
}
