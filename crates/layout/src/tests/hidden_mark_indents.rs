//! A paragraph whose mark is hidden (Word's style separator) runs on into the next paragraph when
//! hidden text isn't shown. In compatibility mode 15 the joined paragraph takes the first
//! paragraph's indents; in mode 14 and earlier Word keeps each paragraph's own left indent: the
//! shared first line starts at the first paragraph's indent and the lines after it (the second
//! paragraph's text) at the second paragraph's indent.
//! Measured in Microsoft 365 Word 16.0.20625 (Letter, 1 in margins, 12 pt text): "AAAA first part."
//! indented A with a hidden mark, "BBBB second part " and 40 x "word " indented B, then
//! "Plain after."; x of the joined paragraph's first three lines from Word's PDF (points).
use crate::*;
use wordcraft_doc::para_block;
use wordcraft_doc::props::LineSpacing;

const MARGIN: f32 = 72.0;

fn chr() -> CharProps {
    CharProps { font: Some("Arial".into()), size: Some(12.0), ..Default::default() }
}

fn para(text: &str, left: f32) -> Paragraph {
    let mut p = Paragraph::with_text(text, chr());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    p.props.indent_left = Some(left);
    p.props.indent_first = Some(0.0);
    p.mark = chr();
    p
}

/// The measured document: first paragraph indented `a`, second `b` (points), compatibility `mode`.
fn doc(mode: u32, a: f32, b: f32) -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = mode;
    let s = &mut d.last_section;
    (s.page_w, s.page_h) = (612.0, 792.0);
    (s.margin_top, s.margin_right, s.margin_bottom, s.margin_left) = (MARGIN, MARGIN, MARGIN, MARGIN);
    let mut first = para("AAAA first part.", a);
    first.mark.hidden = Some(true);
    let second = format!("BBBB second part {}", "word ".repeat(40));
    d.body = vec![para_block(first), para_block(para(second.trim_end(), b)), para_block(para("Plain after.", 0.0))];
    d
}

fn lay(d: &Document, show_hidden: bool) -> DocLayout {
    crate::test_fonts();
    layout(d, &mut LayoutCache::new(), &LayoutOptions { show_hidden, ..Default::default() })
}

/// The page x where each line of body block `block` starts (its left edge), in order.
fn line_xs(l: &DocLayout, block: usize) -> Vec<f32> {
    l.pages[0]
        .items
        .iter()
        .filter_map(|item| match item {
            Placed::Lines { story: StoryRef::Body, path, para, l0, l1, x, .. } if *path == Path::top(block) => {
                Some(para.lines[*l0..*l1].iter().map(|ln| x + ln.left).collect::<Vec<_>>())
            }
            _ => None,
        })
        .flatten()
        .collect()
}

/// The start x of each line of the joined paragraph: the first paragraph's line(s), then the
/// second paragraph's lines after the one it shares with the first (its first line continues
/// the first paragraph's last line).
fn joined_xs(l: &DocLayout) -> Vec<f32> {
    let mut xs = line_xs(l, 0);
    xs.extend(line_xs(l, 1).into_iter().skip(1));
    xs
}

fn check(mode: u32, a_twips: f32, b_twips: f32, want: [f32; 3]) {
    let l = lay(&doc(mode, a_twips / 20.0, b_twips / 20.0), false);
    let got = joined_xs(&l);
    assert!(got.len() >= 3, "mode {mode}, A {a_twips}, B {b_twips}: the joined paragraph has 3+ lines: {got:?}");
    for (i, w) in want.iter().enumerate() {
        assert!(
            (got[i] - w).abs() < 0.5,
            "mode {mode}, A {a_twips}, B {b_twips}: line {} starts at {} (Word: {w}); all lines {got:?}",
            i + 1,
            got[i]
        );
    }
}

#[test]
fn mode_12_first_indented_following_lines_take_the_second_paragraphs_indent() {
    check(12, 1440.0, 0.0, [144.0, 72.0, 72.0]);
}

#[test]
fn mode_12_second_indented_following_lines_take_the_second_paragraphs_indent() {
    check(12, 0.0, 1440.0, [72.0, 144.0, 144.0]);
}

#[test]
fn mode_14_first_indented_following_lines_take_the_second_paragraphs_indent() {
    check(14, 1440.0, 0.0, [144.0, 72.0, 72.0]);
}

#[test]
fn mode_14_second_indented_following_lines_take_the_second_paragraphs_indent() {
    check(14, 0.0, 1440.0, [72.0, 144.0, 144.0]);
}

#[test]
fn mode_15_first_paragraphs_indent_throughout() {
    check(15, 1440.0, 0.0, [144.0, 144.0, 144.0]);
}

#[test]
fn mode_15_second_paragraphs_indent_is_ignored() {
    check(15, 0.0, 1440.0, [72.0, 72.0, 72.0]);
}

#[test]
fn shown_hidden_text_keeps_both_paragraphs_on_their_own_indents() {
    for mode in [12, 14, 15] {
        let l = lay(&doc(mode, 72.0, 36.0), true);
        let first = line_xs(&l, 0);
        let second = line_xs(&l, 1);
        assert!(!first.is_empty() && second.len() >= 2, "mode {mode}: {first:?} / {second:?}");
        assert!(first.iter().all(|x| (x - 144.0).abs() < 0.5), "mode {mode}: first paragraph at 144: {first:?}");
        assert!(second.iter().all(|x| (x - 108.0).abs() < 0.5), "mode {mode}: second paragraph at 108: {second:?}");
    }
}
