//! A table cell holding a field is measured word by word for AutoFit, and a field's begin and end
//! are no line-break opportunities, as in Word. Measured in Microsoft 365 Word (compatibility
//! modes 14 and 15) on synthetic files: A4 page, 1325-twip side margins, Times New Roman 11 pt,
//! a 100 % autofit table with a 90 % / 10 % row. Column 2 holding `§` and a REF field whose result
//! is `Error! Reference source not found.` keeps its 10 % (its text starts within 2 pt of a
//! column holding `short`), and its lines are `§Error!` / `Reference` / `source` / `not` /
//! `found.`; a column holding the plain word `§Supercalifragilistic` widens to fit it.
use super::*;
use wordcraft_doc::{Run, para_block};

/// The text column: (11906 - 2 * 1325) twips.
const TEXT_W: f32 = (11906.0 - 2.0 * 1325.0) / 20.0;
const REF_RESULT: &str = "Error! Reference source not found.";

fn chr() -> CharProps {
    CharProps { font: Some("Times New Roman".into()), size: Some(11.0), ..CharProps::default() }
}

fn bold() -> CharProps {
    CharProps { bold: Some(true), ..chr() }
}

fn field(instr: &str, result: &str) -> InlineObject {
    InlineObject::Field {
        instr: instr.into(),
        result: result.into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    }
}

/// A paragraph of `text`, then `fld` (in bold) when given, then `tail`.
fn para(text: &str, fld: Option<InlineObject>, tail: &str) -> Paragraph {
    para_in(text, fld, tail, &bold())
}

/// [`para`] with the field's run formatted `fprops`.
fn para_in(text: &str, fld: Option<InlineObject>, tail: &str, fprops: &CharProps) -> Paragraph {
    let mut p = Paragraph::new();
    p.text.push_str(text);
    p.text.push_str(tail);
    p.runs.push(Run { len: p.text.len(), props: chr() });
    if let Some(f) = fld {
        p.insert_object(text.len(), f, fprops).expect("field inserted");
    }
    p.mark = chr();
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p
}

fn a4(compat: u32) -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = compat;
    d.last_section.page_w = 11906.0 / 20.0;
    d.last_section.page_h = 16838.0 / 20.0;
    d.last_section.margin_left = 1325.0 / 20.0;
    d.last_section.margin_right = 1325.0 / 20.0;
    let styles = Arc::make_mut(&mut d.styles);
    styles.default_chr.font = Some("Times New Roman".into());
    styles.default_chr.size = Some(11.0);
    d
}

/// The reference table: 100 % wide, autofit, single borders, cells 90 % and 10 %, column 2
/// holding `cell2`.
fn ref_doc(compat: u32, cell2: Paragraph) -> Document {
    let mut d = a4(compat);
    let mut t = Table::new(1, 2, TEXT_W);
    t.props.style = None;
    t.props.width_pct = Some(100.0);
    let line = Some(Border::single(0.5));
    t.props.borders = Some(Borders { top: line, left: line, bottom: line, right: line, between: line, inside_v: line });
    t.grid = vec![8101.0 / 20.0, 1155.0 / 20.0];
    for (cell, (pct, p)) in t.rows[0].cells.iter_mut().zip([(90.0, para("p (Paragraph)", None, "")), (10.0, cell2)]) {
        cell.props.width = None;
        cell.props.width_pct = Some(pct);
        cell.blocks = vec![para_block(p)];
    }
    d.body = vec![Arc::new(Block::Table(t)), para_block(para("after", None, ""))];
    d
}

fn ref_field(result: &str) -> Paragraph {
    para("§", Some(field("REF bk1 \\r \\h", result)), "")
}

/// The laid-out cells of the first table row, left to right.
fn cells(d: &Document) -> Vec<Rect> {
    crate::test_fonts();
    let l = lay(d);
    (0..).map_while(|c| cell_rect(&l, 0, 0, c)).collect()
}

/// The text of each line of the paragraph placed in the table's column `col` (the field result's
/// pieces as shown).
fn cell_lines(d: &Document, col: usize) -> Vec<String> {
    crate::test_fonts();
    let l = lay(d);
    let cell = cell_rect(&l, 0, 0, col).expect("cell");
    let src = |path: &Path| match d.body.first().map(|b| &**b) {
        Some(Block::Table(t)) => {
            path.0.get(2).and_then(|&c| t.rows[0].cells.get(c as usize)).and_then(|c| c.blocks.first()).and_then(|b| match &**b {
                Block::Para(p) => Some(p.text.clone()),
                _ => None,
            })
        }
        _ => None,
    };
    let (para, text) = l.pages[0]
        .items
        .iter()
        .find_map(|i| match i {
            Placed::Lines { para, x, path, .. } if *x >= cell.x - 0.01 && *x < cell.right() && path.0.len() > 2 => Some((para.clone(), src(path)?)),
            _ => None,
        })
        .expect("cell lines");
    lines_of_para(&para, &text)
}

fn lines_of_para(para: &ParaLayout, text: &str) -> Vec<String> {
    para.lines
        .iter()
        .map(|line| {
            let mut s = String::new();
            for k in line.c0..line.c1 {
                let Some(c) = para.clusters.get(k) else { continue };
                if let Some((_, piece, _)) = para.shown.iter().find(|(i, _, _)| *i == k) {
                    s.push_str(piece);
                } else if matches!(c.kind, para::ClKind::Text | para::ClKind::Space) {
                    s.push_str(text.get(c.start..c.end).unwrap_or(""));
                }
            }
            s.trim().to_string()
        })
        .collect()
}

fn near(got: f32, want: f32, tol: f32, what: &str) {
    assert!((got - want).abs() <= tol, "{what}: got {got}, want {want} (within {tol})");
}

fn short_column(compat: u32) -> Rect {
    cells(&ref_doc(compat, para("short", None, "")))[1]
}

#[test]
fn a_field_result_does_not_widen_its_column_mode_14() {
    let (a, b) = (cells(&ref_doc(14, ref_field(REF_RESULT)))[1], short_column(14));
    near(b.w, TEXT_W * 0.1, 2.0, "a short word keeps column 2 at 10 %");
    near(a.x, b.x, 2.0, "column 2 holding the field starts where the short one does");
    near(a.w, b.w, 2.0, "column 2 holding the field is as wide as the short one");
}

#[test]
fn a_field_result_does_not_widen_its_column_mode_15() {
    let (a, b) = (cells(&ref_doc(15, ref_field(REF_RESULT)))[1], short_column(15));
    near(a.x, b.x, 2.0, "column 2 holding the field starts where the short one does");
    near(a.w, b.w, 2.0, "column 2 holding the field is as wide as the short one");
}

#[test]
fn no_break_at_a_field_edge_but_at_the_spaces_in_its_result() {
    let lines = cell_lines(&ref_doc(14, ref_field(REF_RESULT)), 1);
    assert_eq!(lines.first().map(String::as_str), Some("§Error!"), "{lines:?}");
    // Each later word of the result starts a line of its own. One wider than the cell (the test
    // font's bold `Reference`) goes on breaking inside itself, as any word too long for its cell.
    for word in ["Reference", "source", "not", "found."] {
        assert!(lines.iter().any(|l| !l.is_empty() && (l == word || word.starts_with(l.as_str()))), "{word} starts a line: {lines:?}");
    }
    assert!(lines.iter().all(|l| !l.contains(' ')), "no line holds two words: {lines:?}");
}

#[test]
fn a_long_plain_word_still_widens_its_column() {
    let d = ref_doc(14, para("§Supercalifragilistic", None, ""));
    let c = cells(&d)[1];
    let b = short_column(14);
    assert!(c.w > b.w + 20.0, "column 2 widens for the word: {c:?} vs {b:?}");
    assert_eq!(cell_lines(&d, 1).len(), 1, "the word fits on one line");
}

#[test]
fn a_short_field_result_keeps_the_column() {
    let mut f = field("REF bk1 \\r \\h", "ab cd");
    if let InlineObject::Field { locked, .. } = &mut f {
        *locked = true;
    }
    let a = cells(&ref_doc(14, para("§", Some(f), "")))[1];
    let b = short_column(14);
    near(a.w, b.w, 2.0, "column 2 holding `ab cd` is as wide as the short one");
}

#[test]
fn a_body_paragraph_wraps_only_at_the_spaces_around_a_field() {
    crate::test_fonts();
    let mut d = a4(14);
    // A column about as wide as `§bbb` and its space.
    d.last_section.margin_left = 250.0;
    d.last_section.margin_right = d.last_section.page_w - 250.0 - 30.0;
    d.body = vec![para_block(para("aaa §", Some(field("QUOTE \"bbb ccc\"", "bbb ccc")), ""))];
    let l = lay(&d);
    let pl = l.pages[0]
        .items
        .iter()
        .find_map(|i| match i {
            Placed::Lines { para, .. } => Some(para.clone()),
            _ => None,
        })
        .expect("lines");
    let text = match d.body.first().map(|b| &**b) {
        Some(Block::Para(p)) => p.text.clone(),
        _ => String::new(),
    };
    assert_eq!(lines_of_para(&pl, &text), ["aaa", "§bbb", "ccc"]);
}

/// A 3-column autofit table of a fixed width (dxa) whose column 2 holds `cell2` in each row.
fn simple_field_doc(cell2: impl Fn() -> Paragraph) -> Document {
    let mut d = a4(15);
    let mut t = Table::new(2, 3, 441.35);
    t.props.style = None;
    t.props.width = Some(441.35);
    t.props.cell_margins = Some([0.0, 5.4, 0.0, 5.4]);
    t.grid = vec![110.2, 70.35, 260.8];
    let first = ["Field name", "CharactersWithSpace"];
    for (row, name) in t.rows.iter_mut().zip(first) {
        let texts = [para(name, None, ""), cell2(), para("This document is about document properties", None, "")];
        for (cell, p) in row.cells.iter_mut().zip(texts) {
            cell.props.width = None;
            cell.blocks = vec![para_block(p)];
        }
    }
    d.body = vec![Arc::new(Block::Table(t)), para_block(para("after", None, ""))];
    d
}

#[test]
fn a_simple_field_is_measured_like_its_text() {
    for result in ["jharrop"] {
        let mut f = field(" DOCPROPERTY Author ", result);
        if let InlineObject::Field { locked, .. } = &mut f {
            *locked = true;
        }
        let with = cells(&simple_field_doc(|| para_in("", Some(f.clone()), "", &chr())));
        let plain = cells(&simple_field_doc(|| para(result, None, "")));
        assert_eq!(with.len(), plain.len());
        for (a, b) in with.iter().zip(&plain) {
            near(a.w, b.w, 1.0, &format!("{result}: a column holding the field is as wide as with the plain text"));
        }
    }
}
