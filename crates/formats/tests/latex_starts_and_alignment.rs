//! LaTeX: enumerate start numbers (`\setcounter{enumi}`, enumitem `start=`), one list per
//! `enumerate`, and tabular column / `\multicolumn` alignment, on import and export (#7214, #7216).

use wordcraft_doc::Align;
use wordcraft_doc::props::VAlign;
use wordcraft_formats::latex::{export, import, parse};
use wordcraft_formats::model::{FBlock, FTable, ListInfo, Para};

fn doc(body: &str) -> String {
    format!("\\documentclass{{article}}\n\\begin{{document}}\n{body}\n\\end{{document}}\n")
}

/// Top-level paragraphs of `body` that are list items, with their text.
fn items(src: &str) -> Vec<(String, ListInfo)> {
    let flow = parse(src);
    flow.blocks
        .iter()
        .filter_map(|b| match b {
            FBlock::Para(p) => p.list.map(|l| (p.text().trim().to_string(), l)),
            FBlock::Table(_) => None,
        })
        .collect()
}

fn item<'a>(all: &'a [(String, ListInfo)], text: &str) -> &'a ListInfo {
    &all.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no item {text:?} in {all:?}")).1
}

fn first_table(src: &str) -> FTable {
    parse(src)
        .blocks
        .into_iter()
        .find_map(|b| match b {
            FBlock::Table(t) => Some(t),
            FBlock::Para(_) => None,
        })
        .expect("a table")
}

/// The alignment of the first paragraph of cell `c` in row `r`.
fn cell_align(t: &FTable, r: usize, c: usize) -> Option<Align> {
    let cell = &t.rows[r][c];
    let p: &Para = cell
        .blocks
        .iter()
        .find_map(|b| match b {
            FBlock::Para(p) => Some(p),
            FBlock::Table(_) => None,
        })
        .expect("a paragraph in the cell");
    p.align
}

const COUNTER: &str = "\\begin{enumerate}\n\\setcounter{enumi}{3}\n\\item Fourth\n\\item Fifth\n\\end{enumerate}";

#[test]
fn setcounter_before_the_first_item_sets_the_start() {
    let all = items(&doc(COUNTER));
    assert_eq!(all.len(), 2);
    for (_, l) in &all {
        assert!(l.ordered);
        assert_eq!(l.level, 0);
        assert_eq!(l.start, 4);
    }
}

#[test]
fn each_enumerate_is_its_own_list() {
    let all = items(&doc("\\begin{enumerate}\n\\item A\n\\end{enumerate}\n\\begin{enumerate}\n\\item B\n\\end{enumerate}"));
    let (a, b) = (item(&all, "A"), item(&all, "B"));
    assert_ne!(a.list, 0);
    assert_ne!(b.list, 0);
    assert_ne!(a.list, b.list);
    assert_eq!(a.start, 1);
    assert_eq!(b.start, 1);
}

#[test]
fn nested_counter_sets_its_own_level() {
    let all = items(&doc("\\begin{enumerate}\n\\item A\n\\begin{enumerate}\n\\setcounter{enumii}{1}\n\\item B\n\\end{enumerate}\n\\end{enumerate}"));
    let (a, b) = (item(&all, "A"), item(&all, "B"));
    assert_eq!((a.level, a.start), (0, 1));
    assert_eq!((b.level, b.start), (1, 2));
}

#[test]
fn enumitem_start_key_sets_the_start() {
    let all = items(&doc("\\begin{enumerate}[start=7]\n\\item X\n\\end{enumerate}"));
    assert_eq!(item(&all, "X").start, 7);
}

#[test]
fn bad_counter_values_start_at_one() {
    for v in ["-5", "x", "99999999999999999999"] {
        let all = items(&doc(&format!("\\begin{{enumerate}}\n\\setcounter{{enumi}}{{{v}}}\n\\item X\n\\end{{enumerate}}")));
        let s = item(&all, "X").start;
        assert!(s >= 1, "{v}: start {s}");
        if v != "99999999999999999999" {
            assert_eq!(s, 1, "{v}");
        }
    }
}

#[test]
fn setcounter_after_items_starts_a_new_list() {
    let all = items(&doc("\\begin{enumerate}\n\\item A\n\\setcounter{enumi}{9}\n\\item B\n\\end{enumerate}"));
    let (a, b) = (item(&all, "A"), item(&all, "B"));
    assert_ne!(a.list, b.list);
    assert_eq!(a.start, 1);
    assert_eq!(b.start, 10);
}

#[test]
fn export_writes_the_start_and_reimports_it() {
    let tex = export(&import(doc(COUNTER).as_bytes()));
    assert!(tex.contains("\\setcounter{enumi}{3}"), "{tex}");
    let all = items(&tex);
    assert_eq!(item(&all, "Fourth").start, 4);
}

#[test]
fn export_restarts_a_second_list() {
    let tex =
        export(&import(doc("\\begin{enumerate}\n\\item A\n\\item B\n\\end{enumerate}\n\\begin{enumerate}\n\\item C\n\\end{enumerate}").as_bytes()));
    assert_eq!(tex.matches("\\begin{enumerate}").count(), 2, "{tex}");
    let all = items(&tex);
    assert_ne!(item(&all, "B").list, item(&all, "C").list);
    assert_eq!(item(&all, "C").start, 1);
}

const LCR: &str = "\\begin{tabular}{lcr}\nLeft & Center & Right \\\\\nalpha & beta & gamma \\\\\n\\end{tabular}";

#[test]
fn tabular_lcr_aligns_its_columns() {
    let t = first_table(&doc(LCR));
    for r in 0..2 {
        assert_eq!(cell_align(&t, r, 0), None);
        assert_eq!(cell_align(&t, r, 1), Some(Align::Center));
        assert_eq!(cell_align(&t, r, 2), Some(Align::Right));
    }
}

#[test]
fn array_prefixes_align_paragraph_columns() {
    let t = first_table(&doc(
        "\\begin{tabular}{>{\\centering\\arraybackslash}p{2cm}|>{\\raggedleft}p{2cm}|>{\\raggedright}p{2cm}|p{2cm}}\na & b & c & d \\\\\n\\end{tabular}",
    ));
    assert_eq!(cell_align(&t, 0, 0), Some(Align::Center));
    assert_eq!(cell_align(&t, 0, 1), Some(Align::Right));
    assert_eq!(cell_align(&t, 0, 2), None);
    assert_eq!(cell_align(&t, 0, 3), None);
    // Widths stay measured from the spec as before (2cm at 28.45 pt/cm + 2 * 6pt tabcolsep each).
    assert_eq!(t.widths.len(), 4);
    for w in &t.widths {
        assert!((w - (2.0 * 28.45 + 12.0)).abs() < 0.01, "{w}");
    }
}

#[test]
fn multicolumn_alignment_overrides_the_column() {
    let t = first_table(&doc("\\begin{tabular}{|p{2cm}|p{2cm}|}\n\\multicolumn{2}{|c|}{Joined} \\\\\nx & y \\\\\n\\end{tabular}"));
    assert_eq!(t.rows[0][0].colspan, 2);
    assert_eq!(cell_align(&t, 0, 0), Some(Align::Center));
    assert_eq!(cell_align(&t, 1, 0), None);
    let t = first_table(&doc("\\begin{tabular}{cc}\n\\multicolumn{1}{r}{R} & \\multicolumn{1}{l}{L} \\\\\n\\end{tabular}"));
    assert_eq!(cell_align(&t, 0, 0), Some(Align::Right));
    assert_eq!(cell_align(&t, 0, 1), None);
}

#[test]
fn a_cells_own_alignment_wins() {
    let t = first_table(&doc("\\begin{tabular}{c}\n\\raggedleft R \\\\\n\\end{tabular}"));
    assert_eq!(cell_align(&t, 0, 0), Some(Align::Right));
}

#[test]
fn m_and_b_columns_align_vertically() {
    let t = first_table(&doc("\\begin{tabular}{p{1cm}m{1cm}b{1cm}}\na & b & c \\\\\n\\end{tabular}"));
    assert_eq!(t.rows[0][0].valign, None);
    assert_eq!(t.rows[0][1].valign, Some(VAlign::Center));
    assert_eq!(t.rows[0][2].valign, Some(VAlign::Bottom));
}

#[test]
fn export_keeps_cell_alignment_in_the_spec() {
    let tex = export(&import(doc(LCR).as_bytes()));
    assert!(!tex.contains("\\begin{center}"), "{tex}");
    assert!(!tex.contains("\\begin{flushright}"), "{tex}");
    assert!(tex.contains("\\centering\\arraybackslash"), "{tex}");
    assert!(tex.contains("\\raggedleft\\arraybackslash"), "{tex}");
    assert!(tex.contains("\\usepackage{array}"), "{tex}");
    let t = first_table(&tex);
    for r in 0..2 {
        assert_eq!(cell_align(&t, r, 0), None, "{tex}");
        assert_eq!(cell_align(&t, r, 1), Some(Align::Center), "{tex}");
        assert_eq!(cell_align(&t, r, 2), Some(Align::Right), "{tex}");
    }
    assert_eq!(tex.matches('{').count(), tex.matches('}').count(), "{tex}");
}

#[test]
fn export_writes_a_lone_differing_cell_as_a_multicolumn() {
    let tex = export(&import(doc("\\begin{tabular}{ll}\na & \\multicolumn{1}{c}{b} \\\\\nc & d \\\\\n\\end{tabular}").as_bytes()));
    assert!(tex.contains("\\multicolumn{1}{"), "{tex}");
    let t = first_table(&tex);
    assert_eq!(cell_align(&t, 0, 1), Some(Align::Center), "{tex}");
    assert_eq!(cell_align(&t, 1, 1), None, "{tex}");
    assert_eq!(cell_align(&t, 0, 0), None, "{tex}");
}

#[test]
fn hostile_specs_do_not_panic() {
    for spec in ["{>{\\centering", "{*{999999}{c}}", "{>{>{>{}}}c}", "{m}", "{c@{}r!{x}<{y}}"] {
        let _ = parse(&doc(&format!("\\begin{{tabular}}{spec}\na & b \\\\\n\\end{{tabular}}")));
    }
}
