//! The tab after a list label with `w:doNotUseIndentAsNumberingTabStop` (ECMA-376 Part 4
//! §14.8.3.16), as Microsoft 365 Word lays it out (synthetic probes, Nov 2026: Letter, 72 pt
//! margins, default tab 36 pt; level indent 18 pt, hanging 18 pt, level tab 18 pt; the paragraph's
//! own left indent 54 pt with an 18 pt hanging first line (Word lays it out the same whether the
//! paragraph repeats the hanging indent or inherits it), so the label starts 36 pt from the margin and the hanging indent's stop
//! is at 54 pt). Below compatibility mode 15 the option makes the label's tab go to the first set
//! tab stop past the label even when it lies beyond the hanging indent; with no set stop the
//! hanging indent's stop is still used. Mode 15 ignores the option. Positions are from the left
//! margin.
use crate::*;
use std::sync::Arc;
use wordcraft_doc::numbering::LevelSuffix;
use wordcraft_doc::props::{Align, NumRef, TabAlign, TabLeader, TabStop};
use wordcraft_doc::{ListKind, para_block};

fn left(pos: f32) -> TabStop {
    TabStop { pos, align: TabAlign::Left, leader: TabLeader::None }
}

/// Where the text starts (from the left margin) in "(1)<tab>Body", with the paragraph's own
/// tabs `tabs`, the option `skip` and compatibility mode `mode`.
fn text_x(tabs: Option<Vec<TabStop>>, skip: bool, mode: u32) -> f32 {
    crate::test_fonts();
    let mut d = Document::new();
    d.settings.default_tab = 36.0;
    d.settings.compat_mode = mode;
    d.settings.dont_use_indent_as_numbering_tab = skip;
    let num = Arc::make_mut(&mut d.numbering).add_list(ListKind::Numbered);
    let numbering = Arc::make_mut(&mut d.numbering);
    let abstract_id = numbering.nums.iter().find(|n| n.id == num).expect("the new list").abstract_id;
    let lvl = numbering.abstracts.iter_mut().find(|a| a.id == abstract_id).and_then(|a| a.levels.first_mut()).expect("its first level");
    lvl.text = "(%1)".into();
    lvl.align = Align::Left;
    lvl.indent = 18.0;
    lvl.hanging = -18.0;
    lvl.suffix = LevelSuffix::Tab;
    lvl.tab = Some(18.0);
    let mut p = Paragraph::with_text("Body", CharProps::default());
    p.props.numbering = Some(NumRef { num, level: 0 });
    p.props.indent_left = Some(54.0);
    p.props.indent_first = Some(-18.0);
    p.props.tabs = tabs;
    d.body = vec![para_block(p)];
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let page = l.pages.first().expect("one page");
    let pl = page
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Lines { para, .. } if para.label.is_some() => Some(para),
            _ => None,
        })
        .expect("the numbered paragraph");
    let line = pl.lines.first().expect("a line");
    (line.c0..line.c1)
        .filter(|&k| pl.clusters.get(k).is_some_and(|c| matches!(c.kind, para::ClKind::Text)))
        .filter_map(|k| line.cl_left(k))
        .fold(f32::MAX, f32::min)
}

fn assert_x(got: f32, word_page_x: f32, what: &str) {
    let word = word_page_x - 72.0;
    assert!((got - word).abs() <= 0.1, "{what}: text at {got} from the margin, Word {word}");
}

/// Probe p: a set stop at 90 pt, beyond the hanging indent, takes the label's tab.
#[test]
fn a_set_stop_past_the_hanging_indent_takes_the_label_tab() {
    assert_x(text_x(Some(vec![left(90.0)]), true, 11), 162.0, "probe p");
}

/// Probe u: the same with the set stop at 63 pt.
#[test]
fn a_nearer_set_stop_past_the_hanging_indent_takes_the_label_tab() {
    assert_x(text_x(Some(vec![left(63.0)]), true, 11), 135.0, "probe u");
}

/// Probe s: no set stop: the hanging indent's stop is still used, not the next default stop.
#[test]
fn without_a_set_stop_the_hanging_indent_is_still_used() {
    assert_x(text_x(None, true, 11), 126.0, "probe s");
}

/// Probe t: compatibility mode 15 ignores the option.
#[test]
fn mode_15_ignores_the_option() {
    assert_x(text_x(Some(vec![left(90.0)]), true, 15), 126.0, "probe t");
}

/// Probe a: without the option the hanging indent's stop comes first.
#[test]
fn without_the_option_the_hanging_indent_comes_first() {
    assert_x(text_x(Some(vec![left(90.0)]), false, 11), 126.0, "probe a");
}
