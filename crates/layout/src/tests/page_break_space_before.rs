//! A paragraph whose first line holds only a page break, with space before: in a .docx Word puts
//! its text at the very top of the new page with no space before (every compatibility mode,
//! whatever `w:suppressSpBfAfterPgBrk` says); in an RTF without `\sprsspbf` it keeps the space
//! there. Measured in Microsoft 365 Word.
use crate::*;
use wordcraft_doc::Pos;
use wordcraft_doc::para_block;
use wordcraft_doc::props::{LineSpacing, ParaProps};

fn props(before: f32) -> ParaProps {
    ParaProps { line_spacing: Some(LineSpacing::Exactly(14.0)), space_before: Some(before), space_after: Some(0.0), ..Default::default() }
}

fn para(text: &str, before: f32) -> std::sync::Arc<Block> {
    let mut p = Paragraph::with_text(text, Default::default());
    p.props = props(before);
    para_block(p)
}

/// "a" / page break + "text" (24 pt before) / "next"; `keep` = the RTF behaviour.
fn lay(keep: bool) -> DocLayout {
    crate::test_fonts();
    let mut d = Document::from_text("");
    d.settings.space_before_after_page_break = keep;
    d.body = vec![para("a", 0.0), para("\u{000C}text", 24.0), para("next", 0.0)];
    layout(&d, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// (page, top) of the caret at `off` in body paragraph `i`.
fn at(l: &DocLayout, i: usize, off: usize) -> (usize, f32) {
    let c = l.caret(&Pos::body(i, off)).expect("placed");
    (c.page, c.top)
}

#[test]
fn docx_drops_space_before_after_opening_page_break() {
    let l = lay(false);
    let (p0, first) = at(&l, 0, 0);
    let (p1, text) = at(&l, 1, 1);
    assert!(p1 > p0, "the text after the break is on a new page");
    assert!((text - first).abs() < 0.5, "starts at the page top like a first paragraph: {text} vs {first}");
}

#[test]
fn rtf_keeps_space_before_after_opening_page_break() {
    let l = lay(true);
    let (_, first) = at(&l, 0, 0);
    let (_, text) = at(&l, 1, 1);
    assert!((text - first - 24.0).abs() < 0.5, "keeps its 24 pt before: {text} vs {first}");
}

#[test]
fn following_paragraph_moves_with_it() {
    let (drop, keep) = (lay(false), lay(true));
    let (pd, yd) = at(&drop, 2, 0);
    let (pk, yk) = at(&keep, 2, 0);
    assert_eq!(pd, pk);
    assert!((yk - yd - 24.0).abs() < 0.5, "{yd} vs {yk}");
}
