//! Below compatibility mode 15, paragraphs joined at a hidden paragraph mark (Word's style
//! separator) keep their own borders: the shared first line takes the first paragraph's, the lines
//! after it the second paragraph's, whose bottom border goes under the last line; the first
//! paragraph's bottom border isn't drawn (Microsoft 365 Word 16.0.20625, files in compatibility
//! mode 12, Letter, 1 in margins: "Heading." with a hidden mark, then body text wrapping to three
//! lines, then an unbordered paragraph).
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

fn doc(mode: u32, first_bottom: bool, second_bottom: bool) -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = mode;
    let mut first = para("Heading.", first_bottom);
    first.mark.hidden = Some(true);
    d.body = vec![para_block(first), para_block(para(BODY, second_bottom)), para_block(para("Next paragraph.", false))];
    d
}

fn lay(d: &Document) -> DocLayout {
    crate::test_fonts();
    layout(d, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// The y of every horizontal rule on page 1.
fn rules(l: &DocLayout) -> Vec<f32> {
    l.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Placed::Rule { y0, y1, .. } = it { ((y0 - y1).abs() < 0.01).then_some(*y0) } else { None })
        .collect()
}

/// Where Word draws a rule under the third (last) line of the joined text: mode 15's rule when only
/// the first paragraph has a bottom border (already Word's there).
fn under_last_line() -> f32 {
    let r = rules(&lay(&doc(15, true, false)));
    assert_eq!(r.len(), 1, "mode 15 reference rule: {r:?}");
    r[0]
}

#[test]
fn mode14_second_paragraphs_bottom_border_goes_under_the_last_line() {
    let got = rules(&lay(&doc(14, false, true)));
    assert_eq!(got.len(), 1, "the second paragraph's bottom border is drawn: {got:?}");
    assert!((got[0] - under_last_line()).abs() < 0.01, "under line 3: {} vs {}", got[0], under_last_line());
}

#[test]
fn mode14_shared_bottom_border_is_drawn_once_under_the_last_line() {
    let got = rules(&lay(&doc(14, true, true)));
    assert_eq!(got.len(), 1, "one rule: {got:?}");
    assert!((got[0] - under_last_line()).abs() < 0.01, "under line 3: {} vs {}", got[0], under_last_line());
}

#[test]
fn mode14_first_paragraphs_bottom_border_is_not_drawn() {
    let got = rules(&lay(&doc(14, true, false)));
    assert!(got.is_empty(), "Word draws no bottom rule for the first paragraph below mode 15: {got:?}");
}

#[test]
fn mode12_behaves_as_mode14() {
    assert!(rules(&lay(&doc(12, true, false))).is_empty());
    assert_eq!(rules(&lay(&doc(12, false, true))).len(), 1);
}
