//! A paragraph whose mark is hidden (Word's style separator) runs on into the next paragraph when
//! hidden text isn't shown. When both carry the same bottom border, Word still draws that border
//! once, under the last line of the joined text, exactly where it draws it when only the first
//! paragraph has it (Microsoft 365 Word 16.0.20625, compatibility mode 15, Letter, 1 in margins:
//! "Heading." with a hidden mark, then three lines of body text, then an unbordered paragraph).
use crate::*;
use wordcraft_doc::para_block;
use wordcraft_doc::props::{Border, Borders, LineSpacing};

const BODY: &str = " Body text that runs on after the heading on the same line and is long enough to wrap \
onto a second and a third line so that we can see where the bottom border of the heading paragraph goes.";

fn chr() -> CharProps {
    CharProps { font: Some("Arial".into()), size: Some(12.0), ..Default::default() }
}

fn para(text: &str, bottom: bool) -> Paragraph {
    let mut p = Paragraph::with_text(text, chr());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    if bottom {
        p.props.borders = Some(Borders { bottom: Some(Border::single(1.5)), ..Default::default() });
    }
    p.mark = chr();
    p
}

/// "Heading." (mark hidden), the body paragraph, then "Next paragraph." without borders.
fn doc(first_bottom: bool, second_bottom: bool) -> Document {
    let mut d = Document::new();
    let mut first = para("Heading.", first_bottom);
    first.mark.hidden = Some(true);
    d.body = vec![para_block(first), para_block(para(BODY, second_bottom)), para_block(para("Next paragraph.", false))];
    d
}

fn lay(d: &Document, show_hidden: bool) -> DocLayout {
    crate::test_fonts();
    layout(d, &mut LayoutCache::new(), &LayoutOptions { show_hidden, ..Default::default() })
}

/// The y of every horizontal rule on page 1.
fn rules(l: &DocLayout) -> Vec<f32> {
    l.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Placed::Rule { y0, y1, .. } = it { ((y0 - y1).abs() < 0.01).then_some(*y0) } else { None })
        .collect()
}

/// Top of the first line placed for body block `block`.
fn top(l: &DocLayout, block: usize) -> f32 {
    l.pages[0]
        .items
        .iter()
        .find_map(|item| match item {
            Placed::Lines { path, y, .. } if *path == Path::top(block) => Some(*y),
            _ => None,
        })
        .expect("block placed on page 1")
}

#[test]
fn shared_bottom_border_is_drawn_under_the_joined_line() {
    let first_only = lay(&doc(true, false), false);
    let both = lay(&doc(true, true), false);
    let want = rules(&first_only);
    assert_eq!(want.len(), 1, "the first paragraph's bottom border: one rule ({want:?})");
    let got = rules(&both);
    assert_eq!(got.len(), 1, "Word draws the shared bottom border once ({got:?})");
    assert!((got[0] - want[0]).abs() < 0.01, "the rule goes under the joined text: {} vs {}", got[0], want[0]);
    assert!(got[0] < top(&both, 2), "above the next paragraph");
    assert!((top(&both, 2) - top(&first_only, 2)).abs() < 0.01, "the next paragraph doesn't move");
}

#[test]
fn bottom_border_on_the_next_paragraph_only_draws_nothing() {
    let l = lay(&doc(false, true), false);
    assert!(rules(&l).is_empty(), "the joined paragraph takes the first paragraph's borders: {:?}", rules(&l));
}

#[test]
fn visible_marks_still_group() {
    // Hidden text shown: the mark shows, the paragraphs keep their own lines and form one border
    // group, so one rule under the second paragraph.
    let l = lay(&doc(true, true), true);
    let got = rules(&l);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0] > top(&l, 1) && got[0] < top(&l, 2), "under the body paragraph: {got:?}");
}
