//! A paragraph whose mark is a tracked deletion joins the next one where the layout hides
//! deletions; the joined text is laid out in the chain's last paragraph, after empty paragraphs
//! standing in for the others. A bordered paragraph just before the chain groups with the joined
//! paragraph as with any neighbour sharing its borders, not with the empty stand-ins.
use crate::*;
use wordcraft_doc::para_block;
use wordcraft_doc::props::{Border, Borders};

fn para(text: &str, bottom: bool) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps::default());
    if bottom {
        p.props.borders = Some(Borders { bottom: Some(Border::single(1.5)), ..Default::default() });
    }
    p
}

/// The y of every horizontal rule on page 1.
fn rules(l: &DocLayout) -> Vec<f32> {
    l.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Placed::Rule { y0, y1, .. } = it { ((y0 - y1).abs() < 0.01).then_some(*y0) } else { None })
        .collect()
}

fn lay(blocks: Vec<Paragraph>) -> DocLayout {
    crate::test_fonts();
    let mut d = Document::new();
    d.body = blocks.into_iter().map(para_block).collect();
    layout(&d, &mut LayoutCache::new(), &LayoutOptions { hide_deleted: true, ..Default::default() })
}

#[test]
fn a_paragraph_before_a_deleted_mark_chain_groups_with_the_joined_paragraph() {
    let mut gone = para("Gone ", true);
    gone.mark.del = Some(0);
    let chained = lay(vec![para("Before.", true), gone, para("Kept.", true), para("After.", false)]);
    let plain = lay(vec![para("Before.", true), para("Gone Kept.", true), para("After.", false)]);
    let want = rules(&plain);
    assert_eq!(want.len(), 1, "one box, its bottom border under the second paragraph ({want:?})");
    assert_eq!(rules(&chained).len(), want.len(), "the paragraph before groups with the joined one: {:?}", rules(&chained));
}
