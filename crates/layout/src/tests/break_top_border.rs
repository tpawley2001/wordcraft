//! A paragraph with a top border whose text goes on after a page break character: Word draws the
//! top border at the top of the next page, above the continuation, and leaves its room there
//! (width + space); the page before shows no top border for it. Measured in Microsoft 365 Word
//! (.docx modes 11 and 15, RTF): a 3 pt border with 1 pt space puts the continuation 3.96 pt lower
//! than without the border. Expected positions come from control documents where "Page break
//! before" replaces the break character, so nothing depends on font metrics.
use crate::*;
use wordcraft_doc::Pos;
use wordcraft_doc::para_block;
use wordcraft_doc::props::{Border, BorderStyle, Borders, LineSpacing, ParaProps};

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

fn exactly(h: f32) -> ParaProps {
    ParaProps { line_spacing: Some(LineSpacing::Exactly(h)), space_before: Some(0.0), space_after: Some(0.0), ..Default::default() }
}

fn para(text: &str, props: ParaProps) -> std::sync::Arc<Block> {
    let mut p = Paragraph::with_text(text, Default::default());
    p.props = props;
    para_block(p)
}

/// The top border of the measured files: single, 3 pt, 1 pt from the text.
const TOP: Border = Border { style: BorderStyle::Single, width: 3.0, color: None, space: 1.0 };

/// "Before" / [the middle paragraph] / "NEXT". The middle paragraph reads `\f` + `rest` (or just
/// `rest` with Page break before when `control`), with the top border when `bordered`.
fn build(bordered: bool, control: bool, rest: &str, mode: u32) -> Document {
    crate::test_fonts();
    let mut d = Document::from_text("");
    d.settings.compat_mode = mode;
    let mut mid = exactly(14.0);
    if bordered {
        mid.borders = Some(Borders { top: Some(TOP), ..Default::default() });
    }
    if control {
        mid.page_break_before = Some(true);
    }
    let text = if control { rest.to_string() } else { format!("\u{000C}{rest}") };
    d.body = vec![para("Before", exactly(14.0)), para(&text, mid), para("NEXT", exactly(14.0))];
    d
}

/// (page, top) of the caret at `off` in body paragraph `i`.
fn at(l: &DocLayout, i: usize, off: usize) -> (usize, f32) {
    let c = l.caret(&Pos::body(i, off)).expect("placed");
    (c.page, c.top)
}

/// Horizontal rules (paragraph borders) on page `pg`: their y.
fn rules(l: &DocLayout, pg: usize) -> Vec<f32> {
    l.pages[pg]
        .items
        .iter()
        .filter_map(|it| if let Placed::Rule { y0, y1, .. } = it { ((y0 - y1).abs() < 0.01).then_some(*y0) } else { None })
        .collect()
}

#[test]
fn the_continuation_starts_below_the_border_on_the_next_page() {
    for mode in [15, 11] {
        let probe = build(true, false, "REST", mode);
        let control = build(true, true, "REST", mode);
        let plain = build(false, false, "REST", mode);
        let (lp, lc, ln) = (lay(&probe), lay(&control), lay(&plain));
        let (got, want, bare) = (at(&lp, 1, 1), at(&lc, 1, 0), at(&ln, 1, 1));
        assert_eq!((got.0, want.0, bare.0), (1, 1, 1), "mode {mode}: REST on page 2");
        assert!((got.1 - want.1).abs() < 0.01, "mode {mode}: REST top {got:?}, like a bordered paragraph starting page 2 {want:?}");
        assert!((got.1 - bare.1 - 4.0).abs() < 0.1, "mode {mode}: 3 pt border + 1 pt space above REST: {got:?} vs no border {bare:?}");
        let next = (at(&lp, 2, 0), at(&lc, 2, 0));
        assert!((next.0.1 - next.1.1).abs() < 0.01, "mode {mode}: NEXT {:?}, control {:?}", next.0, next.1);
    }
}

#[test]
fn the_border_is_drawn_on_the_next_page_only() {
    for mode in [15, 11] {
        let probe = build(true, false, "REST", mode);
        let l = lay(&probe);
        assert_eq!(l.pages.len(), 2);
        assert!(rules(&l, 0).is_empty(), "mode {mode}: no top border on page 1: {:?}", rules(&l, 0));
        let rest = at(&l, 1, 1);
        let on2 = rules(&l, 1);
        assert_eq!(on2.len(), 1, "mode {mode}: one top border on page 2: {on2:?}");
        assert!(on2[0] < rest.1, "mode {mode}: the border {on2:?} is above REST {rest:?}");
    }
}

#[test]
fn without_a_border_nothing_changes() {
    for mode in [15, 11] {
        let probe = build(false, false, "REST", mode);
        let control = build(false, true, "REST", mode);
        let (lp, lc) = (lay(&probe), lay(&control));
        let (got, want) = (at(&lp, 1, 1), at(&lc, 1, 0));
        assert_eq!(got.0, 1);
        assert!((got.1 - want.1).abs() < 0.01, "mode {mode}: {got:?} vs {want:?}");
    }
}

#[test]
fn a_bordered_break_only_paragraph_leaves_the_next_page_alone() {
    // .docx, mode 15: Word draws nothing of the paragraph on page 2; NEXT starts page 2 as it
    // does without the border.
    let probe = build(true, false, "", 15);
    let plain = build(false, false, "", 15);
    let (lp, ln) = (lay(&probe), lay(&plain));
    let (got, want) = (at(&lp, 2, 0), at(&ln, 2, 0));
    assert_eq!((got.0, want.0), (1, 1), "NEXT on page 2");
    assert!((got.1 - want.1).abs() < 0.01, "NEXT {got:?} vs no border {want:?}");
    assert!(rules(&lp, 1).is_empty(), "no border on page 2: {:?}", rules(&lp, 1));
}
