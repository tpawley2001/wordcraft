//! File › Options › Display › Optional hyphens (or Show/Hide ¶): an optional hyphen (U+00AD)
//! is shown as ¬, taking that mark's width; at a line-end break the ¬ stands where the `-` would.
//! Print and PDF lay out without it.

use crate::display::{DisplayOptions, Draw, FormattingMarks, page_display};
use crate::para::{ClKind, ParaLayout};
use crate::{DocLayout, LayoutCache, LayoutOptions, Placed, layout};
use wordcraft_doc::{Document, Pos};

fn lay(d: &Document, show: bool) -> DocLayout {
    crate::test_fonts();
    layout(d, &mut LayoutCache::new(), &LayoutOptions { show_optional_hyphens: show, ..Default::default() })
}

fn para(l: &DocLayout) -> &ParaLayout {
    let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!("no lines") };
    para
}

fn soft_hyphen(pl: &ParaLayout) -> usize {
    pl.clusters.iter().position(|c| c.start == 3 && c.end == 5).expect("the soft hyphen's cluster")
}

fn marks(d: &Document, l: &DocLayout, opts: &DisplayOptions) -> Vec<f32> {
    page_display(d, &l.pages[0], opts)
        .into_iter()
        .filter_map(|draw| match draw {
            Draw::Mark { ch: '¬', x, .. } => Some(x),
            _ => None,
        })
        .collect()
}

#[test]
fn shown_optional_hyphen_takes_the_marks_width_mid_line() {
    let d = Document::from_text("abc\u{ad}def");
    let (off, on) = (lay(&d, false), lay(&d, true));
    let (p_off, p_on) = (para(&off), para(&on));
    let (k_off, k_on) = (soft_hyphen(p_off), soft_hyphen(p_on));
    assert_eq!(p_off.clusters[k_off].kind, ClKind::Marker);
    assert!(p_off.clusters[k_off].adv == 0.0, "invisible when not shown");
    let w = p_on.clusters[k_on].adv;
    assert!(w > 0.0, "the shown hyphen takes room");
    let end = |pl: &ParaLayout| pl.lines[0].end_x();
    assert!((end(p_on) - end(p_off) - w).abs() < 0.01, "the line is wider by the ¬'s advance");
    let opts = DisplayOptions { always: FormattingMarks { optional_hyphens: true, ..Default::default() }, ..Default::default() };
    let drawn = marks(&d, &on, &opts);
    assert_eq!(drawn.len(), 1, "one ¬ drawn");
    let line = &p_on.lines[0];
    let (left, right) = (line.cl_left(k_on).unwrap_or_default(), line.cl_right(k_on).unwrap_or_default());
    // The mark is drawn at the cluster (the page's x adds the paragraph's left edge).
    assert!(drawn[0] >= left && right > left, "{drawn:?} vs {left}..{right}");
    assert!(marks(&d, &off, &DisplayOptions::default()).is_empty(), "nothing drawn when not shown");
}

#[test]
fn shown_optional_hyphen_stands_for_the_hyphen_at_a_line_end() {
    let mut d = Document::from_text("abc\u{ad}defghijk");
    // A column just wide enough for "abc" and a mark, not the whole word.
    d.format_paragraphs(&Pos::body(0, 0), &Pos::body(0, 0), &|p| p.indent_right = Some(468.0 - 30.0)).unwrap();
    let (off, on) = (lay(&d, false), lay(&d, true));
    let (p_off, p_on) = (para(&off), para(&on));
    assert!(p_off.lines.len() > 1 && p_off.lines[0].hyphen.is_some(), "not shown: breaks with a `-`");
    assert!(p_on.lines.len() > 1, "shown: still breaks there");
    let first = &p_on.lines[0];
    assert!(first.hyphen.is_none(), "no `-` beside the shown ¬");
    assert_eq!(first.c1, soft_hyphen(p_on) + 1, "the line ends with the ¬");
    let opts = DisplayOptions { marks: true, ..Default::default() };
    assert_eq!(marks(&d, &on, &opts).len(), 1, "Show/Hide ¶ draws it");
}
