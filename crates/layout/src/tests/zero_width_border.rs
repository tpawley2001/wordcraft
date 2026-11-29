//! A width-0 paragraph, character or page border (`w:sz="0"`, or no `w:sz`, as Word reads it) is
//! drawn as Word's thinnest line (1/8 pt) and takes no room beyond its `w:space` (Word for Windows
//! 16.0, PDF export of synthetic files, storytold/wordcraft#5065): the next paragraph's baseline is
//! where it is without the border, `w:space="4"` moves it 4 pt, and a 1/2 pt line 1/2 pt more.
use crate::display::{Draw, page_display};
use crate::*;
use wordcraft_doc::props::{Border, Borders};
use wordcraft_doc::{Run, para_block};

const TOL: f32 = 0.01;

fn props() -> CharProps {
    CharProps { font: Some("Source Serif 4".into()), size: Some(11.0), ..CharProps::default() }
}

fn border(width: f32, space: f32) -> Border {
    Border { space, ..Border::single(width) }
}

fn para(text: &str, run_border: Option<Border>, bottom: Option<Border>) -> Paragraph {
    let mut p = Paragraph::new();
    p.text.push_str(text);
    p.runs.push(Run { len: text.len(), props: CharProps { border: run_border, ..props() } });
    p.props.borders = bottom.map(|b| Borders { bottom: Some(b), ..Borders::default() });
    p
}

fn display(d: &Document) -> Vec<Draw> {
    crate::test_fonts();
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let page = l.pages.first().expect("one page");
    page_display(d, page, &Default::default())
}

/// The display list of "Alpha" (with `run_border` and a bottom border `bottom`) above "Zed".
fn draws(run_border: Option<Border>, bottom: Option<Border>) -> Vec<Draw> {
    let mut d = Document::new();
    d.body = vec![para_block(para("Alpha", run_border, bottom)), para_block(para("Zed", None, None))];
    display(&d)
}

/// The baseline of the glyph showing the first letter of `word`.
fn baseline(draws: &[Draw], word: &str) -> f32 {
    draws
        .iter()
        .find_map(|d| match d {
            Draw::Glyphs { glyphs, text, ranges, .. } => {
                let start = text.find(word)?;
                let i = ranges.iter().position(|r| r.start == start)?;
                glyphs.get(i).map(|g| g.2)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{word} is drawn"))
}

/// The widths of the horizontal lines drawn.
fn rules(draws: &[Draw]) -> Vec<f32> {
    draws
        .iter()
        .filter_map(|d| match d {
            Draw::Line { x0, y0, x1, y1, width, .. } if (y0 - y1).abs() < 1e-3 && (x1 - x0).abs() > 1.0 => Some(*width),
            _ => None,
        })
        .collect()
}

#[test]
fn a_width_0_bottom_border_takes_only_its_space() {
    let plain = baseline(&draws(None, None), "Zed");
    let zero = baseline(&draws(None, Some(border(0.0, 0.0))), "Zed");
    assert!((zero - plain).abs() < TOL, "a width-0 border takes no room: {zero} vs {plain}");
    let spaced = baseline(&draws(None, Some(border(0.0, 4.0))), "Zed");
    assert!((spaced - plain - 4.0).abs() < TOL, "only its 4 pt space: {spaced} vs {plain}");
    let half = baseline(&draws(None, Some(border(0.5, 4.0))), "Zed");
    assert!((half - spaced - 0.5).abs() < TOL, "a 1/2 pt line takes 1/2 pt more: {half} vs {spaced}");
}

#[test]
fn a_width_0_bottom_border_is_drawn_at_the_thinnest_line() {
    for space in [0.0, 4.0] {
        let got = rules(&draws(None, Some(border(0.0, space))));
        assert_eq!(got, vec![Border::THINNEST], "space {space}");
    }
    let none = Border { style: wordcraft_doc::props::BorderStyle::None, ..border(0.0, 0.0) };
    assert!(rules(&draws(None, Some(none))).is_empty(), "a border of style none draws nothing");
}

/// A blank paragraph whose only feature is a width-0 bottom border (a rule) is drawn and the text
/// after it stays where it is without the border.
#[test]
fn a_width_0_rule_paragraph_is_drawn_and_takes_no_room() {
    let doc = |b: Option<Border>| {
        let mut d = Document::new();
        let mut rule = Paragraph::new();
        rule.props.borders = b.map(|b| Borders { bottom: Some(b), ..Borders::default() });
        d.body = vec![para_block(rule), para_block(para("Zed", None, None))];
        display(&d)
    };
    let (plain, ruled) = (doc(None), doc(Some(border(0.0, 1.0))));
    assert!((baseline(&ruled, "Zed") - baseline(&plain, "Zed") - 1.0).abs() < TOL);
    assert_eq!(rules(&ruled), vec![Border::THINNEST]);
}

#[test]
fn a_width_0_run_border_is_drawn_and_takes_no_room() {
    let plain = draws(None, None);
    let boxed = draws(Some(border(0.0, 0.0)), None);
    assert!((baseline(&boxed, "Alpha") - baseline(&plain, "Alpha")).abs() < TOL, "the bordered line keeps its height");
    assert!((baseline(&boxed, "Zed") - baseline(&plain, "Zed")).abs() < TOL, "the next line stays");
    let got = rules(&boxed);
    assert!(!got.is_empty() && got.iter().all(|w| *w == Border::THINNEST), "the box's lines: {got:?}");
}

#[test]
fn a_width_0_page_border_is_drawn_and_moves_no_text() {
    let doc = |b: Option<Border>| {
        let mut d = Document::new();
        d.body = vec![para_block(para("Zed", None, None))];
        d.last_section.page_borders = b.map(Borders::all);
        display(&d)
    };
    let (plain, framed) = (doc(None), doc(Some(border(0.0, 24.0))));
    assert!((baseline(&framed, "Zed") - baseline(&plain, "Zed")).abs() < TOL);
    let got = rules(&framed);
    assert_eq!(got, vec![Border::THINNEST; 2], "top and bottom page border lines");
}

/// storytold/wordcraft#5764: a width-0 cell border (`w:sz="0"`, or a table border without `w:sz`)
/// is drawn at Word's thinnest line but takes no room: the row below a pandoc header rule sits
/// where it would without it (Word for Windows 16.0: 107.66 pt either way, 107.78 pt at `w:sz="1"`).
#[test]
fn a_width_0_cell_border_is_drawn_and_takes_no_room() {
    let doc = |bottom: Option<Border>| {
        let mut d = Document::new();
        let mut t = wordcraft_doc::Table::new(2, 1, 200.0);
        t.props.style = None;
        for (r, row) in t.rows.iter_mut().enumerate() {
            row.cells[0].blocks = vec![para_block(para(if r == 0 { "Alpha" } else { "Zed" }, None, None))];
        }
        t.rows[0].cells[0].props.borders = Some(Borders { bottom, ..Borders::default() });
        d.body = vec![std::sync::Arc::new(wordcraft_doc::Block::Table(t)), para_block(Paragraph::new())];
        display(&d)
    };
    let (plain, zero, half) = (doc(None), doc(Some(border(0.0, 0.0))), doc(Some(border(0.5, 0.0))));
    assert!(rules(&plain).is_empty(), "{:?}", rules(&plain));
    assert_eq!(rules(&zero), vec![Border::THINNEST], "the width-0 border is drawn");
    let (plain_y, zero_y, half_y) = (baseline(&plain, "Zed"), baseline(&zero, "Zed"), baseline(&half, "Zed"));
    assert!((zero_y - plain_y).abs() < TOL, "no room: {zero_y} vs {plain_y}");
    assert!(half_y > plain_y + TOL, "a 1/2 pt border takes room: {half_y} vs {plain_y}");
    let none = Border { style: wordcraft_doc::props::BorderStyle::None, ..border(0.0, 0.0) };
    assert!(rules(&doc(Some(none))).is_empty(), "a border of style none draws nothing");
}
